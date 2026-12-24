//! Channel playback (research.md R2–R5, R8): the single playback session, its resource
//! table, and cancellation. The `stream` URI scheme handler in `lib.rs` is the only
//! Tauri-facing part; this module has no Tauri types (constitution Principle V).

pub mod audio;
pub mod detect;
pub mod gateway;
pub mod live;
pub mod rewrite;
pub mod segmenter;
pub mod ts;

/// 010 T002: the transport-stream builder shared with the integration tests, which reach it
/// as `common::ts`. It lives under `tests/` so the library carries no test code.
#[cfg(test)]
#[path = "../../tests/common/ts.rs"]
pub(crate) mod tsgen;

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::models::playback::{PlaybackFailure, PlaybackKind};
use crate::net::Net;
use crate::net::fetch::{self, FetchError, FetchResponse, LiveError, LiveOptions, LiveReader};
use crate::validation::MANIFEST_CAP;
use live::LiveSession;
use rewrite::ResourceKind;
use segmenter::{Segmenter, TsProgram};

/// Origin of the `stream` scheme as the webview sees it: Windows (WebView2) serves custom
/// schemes as `http://<scheme>.localhost`, other platforms as `<scheme>://localhost`.
pub const STREAM_ORIGIN: &str = if cfg!(windows) {
    "http://stream.localhost"
} else {
    "stream://localhost"
};

/// Most upstream addresses one session remembers (research.md R5). Live playlists keep
/// adding segments, so the oldest are dropped; resource 0 (the channel address) is kept.
pub const MAX_RESOURCES: usize = 20_000;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// data-model.md `PlaybackSession.resources`: numbered upstream addresses. Never sent to
/// the webview; the player only sees the numbers.
#[derive(Debug, Default)]
struct Resources {
    by_index: HashMap<u64, (Url, ResourceKind)>,
    by_url: HashMap<String, u64>,
    order: VecDeque<u64>,
    next: u64,
}

impl Resources {
    fn add(&mut self, url: Url, kind: ResourceKind) -> u64 {
        if let Some(&n) = self.by_url.get(url.as_str()) {
            return n;
        }
        let n = self.next;
        self.next += 1;
        self.by_url.insert(url.as_str().to_owned(), n);
        self.by_index.insert(n, (url, kind));
        if n != 0 {
            self.order.push_back(n);
        }
        while self.by_index.len() > MAX_RESOURCES {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some((url, _)) = self.by_index.remove(&old) {
                self.by_url.remove(url.as_str());
            }
        }
        n
    }
}

/// Upstream requests in a row that reached no server before a session's failure reads as
/// `offline` (research.md R8): the player's reconnect reloads the playlist, and `hls.js`
/// retries it, so a working network answers at least one of them.
pub const OFFLINE_AFTER: u32 = 2;

/// data-model.md `PlaybackSession.lastFailure`, plus the run of unreachable requests that
/// tells `offline` from one host being down.
#[derive(Debug, Default)]
struct Failures {
    last: Option<PlaybackFailure>,
    unreachable_in_a_row: u32,
}

/// What a new session is created from.
#[derive(Debug, Clone)]
pub struct NewSession {
    pub channel_id: String,
    pub stream_key: String,
    /// For a playlist entry no turned-on source lists (specs/006 research.md R12): its saved
    /// name, which names the history entry since there is no channel row. `None` for channels.
    pub saved_name: Option<String>,
    pub kind: PlaybackKind,
    /// The channel address after redirects; becomes resource 0.
    pub address: Url,
    /// Content type of resource 0's answers.
    pub media_type: &'static str,
    /// Length of a progressive file.
    pub total_len: Option<u64>,
    /// 010: the live session of a `live_ts` or `live_audio` start.
    pub live: Option<Arc<LiveSession>>,
    /// 010 research.md R6: the sound format's name when the picture plays without sound.
    pub sound_note: Option<String>,
}

/// data-model.md `PlaybackSession`: at most one exists (FR-005).
#[derive(Debug)]
pub struct Session {
    /// data-model.md `PlaybackSession.id`: 32 hex characters, new for every start.
    pub id: String,
    pub channel_id: String,
    pub stream_key: String,
    /// For a playlist entry no turned-on source lists (specs/006 research.md R12): its saved
    /// name, which names the history entry since there is no channel row. `None` for channels.
    pub saved_name: Option<String>,
    pub kind: PlaybackKind,
    /// Host of the channel address, for log lines (never the full address).
    pub host: String,
    /// Content type of resource 0's answers (a playlist type, or `video/mp4`/`video/webm`).
    pub media_type: &'static str,
    /// Length of a progressive file.
    pub total_len: Option<u64>,
    pub cancel: CancellationToken,
    pub started_at: Instant,
    resources: Mutex<Resources>,
    first_body: Mutex<Option<Vec<u8>>>,
    failures: Mutex<Failures>,
    /// 010: the live playlist and segments of a `live_ts` or `live_audio` session.
    live: Option<Arc<LiveSession>>,
    /// 010 research.md R6: the sound format's name when the picture plays without sound.
    pub sound_note: Option<String>,
}

impl Session {
    /// The live session, for kinds `live_ts` and `live_audio`.
    pub fn live(&self) -> Option<&Arc<LiveSession>> {
        self.live.as_ref()
    }

    /// The number for `url`, adding it if new. The same address keeps its number.
    pub fn add_resource(&self, url: Url, kind: ResourceKind) -> u64 {
        lock(&self.resources).add(url, kind)
    }

    pub fn resource(&self, n: u64) -> Option<(Url, ResourceKind)> {
        lock(&self.resources).by_index.get(&n).cloned()
    }

    /// `<STREAM_ORIGIN>/<id>`: the base of every URL the player is given.
    pub fn prefix(&self) -> String {
        format!("{STREAM_ORIGIN}/{}", self.id)
    }

    pub fn set_first_body(&self, body: Vec<u8>) {
        *lock(&self.first_body) = Some(body);
    }

    pub fn resource_count(&self) -> usize {
        lock(&self.resources).by_index.len()
    }

    /// The first playlist body, once; later requests for resource 0 fetch it again
    /// (live playlists change).
    pub fn take_first_body(&self) -> Option<Vec<u8>> {
        lock(&self.first_body).take()
    }

    /// Record an upstream failure (research.md R8). `unreachable` means the request
    /// reached no server (DNS or connection failure).
    pub fn record_failure(&self, failure: PlaybackFailure, unreachable: bool) {
        let mut f = lock(&self.failures);
        f.last = Some(failure);
        f.unreachable_in_a_row = if unreachable {
            f.unreachable_in_a_row + 1
        } else {
            0
        };
    }

    /// Record an upstream answer that was served.
    pub fn record_success(&self) {
        lock(&self.failures).unreachable_in_a_row = 0;
    }

    /// The reason to show for this session (contracts/commands.md `playback_failure`):
    /// `offline` when the latest requests all reached no server, else the last failure.
    pub fn failure(&self) -> Option<PlaybackFailure> {
        let f = lock(&self.failures);
        if f.unreachable_in_a_row >= OFFLINE_AFTER {
            Some(PlaybackFailure::Offline)
        } else {
            f.last
        }
    }
}

/// A start in progress: its number and the token its fetch runs under.
#[derive(Debug, Clone)]
pub struct StartTicket {
    number: u64,
    /// The ID the session gets if the start succeeds.
    pub id: String,
    pub token: CancellationToken,
}

#[derive(Debug, Default)]
struct Inner {
    current: Option<Arc<Session>>,
    /// The start in progress, so a new start or a stop can abort its fetch.
    starting: Option<StartTicket>,
    starts: u64,
}

/// Holds the single current session (research.md R5).
#[derive(Debug, Default)]
pub struct PlaybackService {
    inner: Mutex<Inner>,
}

impl PlaybackService {
    pub fn new() -> Self {
        Self::default()
    }

    /// Begin a start: stops the current session and any other start in progress, and
    /// returns the ticket whose token the start's fetch runs under (FR-005).
    pub fn prepare(&self) -> (StartTicket, Option<Arc<Session>>) {
        let mut inner = lock(&self.inner);
        if let Some(old) = inner.starting.take() {
            old.token.cancel();
        }
        let stopped = inner.current.take();
        if let Some(s) = &stopped {
            s.cancel.cancel();
        }
        inner.starts += 1;
        let ticket = StartTicket {
            number: inner.starts,
            id: uuid::Uuid::new_v4().simple().to_string(),
            token: CancellationToken::new(),
        };
        inner.starting = Some(ticket.clone());
        (ticket, stopped)
    }

    /// Create the session for `ticket`. Returns `None` when the start was cancelled or
    /// replaced meanwhile.
    pub fn begin(&self, ticket: StartTicket, new: NewSession) -> Option<Arc<Session>> {
        let mut inner = lock(&self.inner);
        let pending = inner
            .starting
            .as_ref()
            .is_some_and(|t| t.number == ticket.number);
        if ticket.token.is_cancelled() || !pending {
            return None;
        }
        inner.starting = None;
        if let Some(old) = inner.current.take() {
            old.cancel.cancel();
        }
        let host = new.address.host_str().unwrap_or_default().to_owned();
        let session = Arc::new(Session {
            id: ticket.id,
            channel_id: new.channel_id,
            stream_key: new.stream_key,
            saved_name: new.saved_name,
            kind: new.kind,
            host,
            media_type: new.media_type,
            total_len: new.total_len,
            cancel: ticket.token,
            started_at: Instant::now(),
            resources: Mutex::new(Resources::default()),
            first_body: Mutex::new(None),
            failures: Mutex::new(Failures::default()),
            live: new.live,
            sound_note: new.sound_note,
        });
        let kind = match new.kind {
            PlaybackKind::Hls => ResourceKind::Playlist,
            // 010: live sessions are answered from their live session (T014, T015).
            PlaybackKind::Progressive | PlaybackKind::LiveTs | PlaybackKind::LiveAudio => {
                ResourceKind::Media
            }
        };
        session.add_resource(new.address, kind);
        inner.current = Some(Arc::clone(&session));
        Some(session)
    }

    /// Finish a start that failed or was abandoned: forget its token if it is still the
    /// pending one.
    pub fn abandon(&self, ticket: &StartTicket) {
        let mut inner = lock(&self.inner);
        if inner
            .starting
            .as_ref()
            .is_some_and(|t| t.number == ticket.number)
        {
            inner.starting = None;
        }
    }

    /// Stop session `id` if it is the current one. Unknown or old IDs are ignored.
    pub fn stop(&self, id: &str) -> Option<Arc<Session>> {
        let mut inner = lock(&self.inner);
        if inner.current.as_ref().is_some_and(|s| s.id == id) {
            let s = inner.current.take()?;
            s.cancel.cancel();
            return Some(s);
        }
        None
    }

    /// Stop whatever plays or is starting (window close, app exit).
    pub fn stop_current(&self) -> Option<Arc<Session>> {
        let mut inner = lock(&self.inner);
        if let Some(t) = inner.starting.take() {
            t.token.cancel();
        }
        let s = inner.current.take()?;
        s.cancel.cancel();
        Some(s)
    }

    /// Start playing `req` (contracts/commands.md `start_playback`, research.md R4): stop
    /// what plays, fetch the channel address once through the gateway rules, decide the
    /// kind, and create the session. A playlist is rewritten and kept for the player's
    /// first request.
    pub async fn start(&self, net: &Net, req: StartRequest) -> Result<Arc<Session>, StartError> {
        let (ticket, stopped) = self.prepare();
        if let Some(old) = stopped {
            log_stopped(&old);
        }
        let host = host_of(&req.address);
        let result = self.start_inner(net, req, ticket.clone()).await;
        match &result {
            Ok(session) => log::info!(
                "playback started host={} kind={}",
                session.host,
                session.kind.as_str()
            ),
            Err(StartError::Failed(failure)) => {
                log::info!("playback failed host={host} reason={}", failure.as_str());
            }
            Err(StartError::UnsupportedVideo(_)) => {
                log::info!(
                    "playback failed host={host} reason={}",
                    PlaybackFailure::UnsupportedVideo.as_str()
                );
            }
            Err(StartError::Cancelled) => {}
        }
        self.abandon(&ticket);
        result
    }

    async fn start_inner(
        &self,
        net: &Net,
        req: StartRequest,
        ticket: StartTicket,
    ) -> Result<Arc<Session>, StartError> {
        let url = Url::parse(&req.address)
            .map_err(|_| StartError::Failed(PlaybackFailure::Unsupported))?;
        // 010 research.md R3: one connection, opened under the gateway rules, decides the
        // kind; for a live stream the same connection then feeds the session. Everything up
        // to the decision fits in the Network timeout, as before.
        let deadline = Instant::now() + req.timeout;
        let options = LiveOptions {
            timeout: req.timeout,
            idle_limit: live::LIVE_IDLE_LIMIT,
        };
        let opened = tokio::time::timeout_at(
            deadline,
            fetch::open_live(net, &url, &options, &ticket.token),
        )
        .await;
        let mut opened = match opened {
            Err(_) => return Err(StartError::Failed(PlaybackFailure::NoAnswer)),
            Ok(Err(FetchError::Cancelled)) => return Err(StartError::Cancelled),
            Ok(Err(err)) => return Err(StartError::Failed(detect::failure_for_error(err))),
            Ok(Ok(opened)) => opened,
        };
        if !(200..300).contains(&opened.status) {
            return Err(StartError::Failed(detect::failure_for_status(
                opened.status,
            )));
        }
        let first = read_first(&mut opened.reader, deadline).await?;
        let (body, truncated) = match first {
            First::Ts(bytes) => {
                return self
                    .start_ts(
                        req,
                        ticket,
                        opened.final_url,
                        opened.reader,
                        bytes,
                        deadline,
                    )
                    .await;
            }
            First::Audio(bytes, format) => {
                return self.start_audio(
                    req,
                    ticket,
                    opened.final_url,
                    opened.reader,
                    bytes,
                    format,
                );
            }
            First::Other { body, truncated } => (body, truncated),
        };
        drop(opened.reader);
        let resp = FetchResponse {
            status: opened.status,
            final_url: opened.final_url,
            body,
            truncated,
            first_byte_at: None,
            content_type: opened.content_type,
            etag: None,
            last_modified: None,
            content_length: opened.content_length,
            content_range: None,
            accept_ranges: opened.accept_ranges,
        };
        let found = detect::detect(&resp).map_err(StartError::Failed)?;
        // 010 research.md R7: a master playlist offering only H.265 video can't play here;
        // the label from a check and this message agree.
        if found.kind == PlaybackKind::Hls && crate::validation::hls::only_hevc(&resp.body) {
            return Err(StartError::UnsupportedVideo(ts::VideoCodec::Hevc.name()));
        }
        let new = NewSession {
            channel_id: req.channel_id,
            stream_key: req.stream_key,
            saved_name: req.saved_name,
            kind: found.kind,
            address: resp.final_url.clone(),
            media_type: found.media_type,
            total_len: found.total_len,
            live: None,
            sound_note: None,
        };
        let session = self.begin(ticket, new).ok_or(StartError::Cancelled)?;
        if session.kind == PlaybackKind::Hls {
            let prefix = session.prefix();
            match rewrite::rewrite(&resp.body, &resp.final_url, &prefix, |u, k| {
                session.add_resource(u, k)
            }) {
                Ok(body) => session.set_first_body(body),
                Err(_) => {
                    self.stop(&session.id);
                    return Err(StartError::Failed(PlaybackFailure::Unsupported));
                }
            }
        }
        Ok(session)
    }

    /// 010 research.md R4: read on until the program can be chosen (at most
    /// [`ts::PMT_READ_CAP`] or the start deadline), decide, and start the live session on
    /// the same connection.
    async fn start_ts(
        &self,
        req: StartRequest,
        ticket: StartTicket,
        address: Url,
        mut reader: LiveReader,
        mut bytes: Vec<u8>,
        deadline: Instant,
    ) -> Result<Arc<Session>, StartError> {
        let mut psi = ts::PsiReader::new();
        let mut packets = ts::PacketReader::new();
        packets.push(&bytes, |p| psi.push_packet(p));
        let formats = loop {
            if let Some(f) = psi.formats() {
                break Some(f);
            }
            if bytes.len() >= ts::PMT_READ_CAP {
                break psi.formats_so_far();
            }
            match tokio::time::timeout_at(deadline, reader.next_chunk()).await {
                Err(_) | Ok(Ok(None)) | Ok(Err(LiveError::Stalled)) => {
                    break psi.formats_so_far();
                }
                Ok(Ok(Some(chunk))) => {
                    packets.push(&chunk, |p| psi.push_packet(p));
                    bytes.extend_from_slice(&chunk);
                }
                Ok(Err(LiveError::Cancelled)) => return Err(StartError::Cancelled),
                Ok(Err(LiveError::Fetch(err))) => {
                    return Err(StartError::Failed(detect::failure_for_error(err)));
                }
            }
        };
        let Some(formats) = formats else {
            return Err(StartError::Failed(PlaybackFailure::Unsupported));
        };
        // 010 T021: the stream types only (no address or names), to see which formats real
        // channels carry.
        let types: Vec<String> = formats
            .pmt
            .streams
            .iter()
            .map(|e| format!("0x{:02x}", e.stream_type))
            .collect();
        log::info!(
            "transport stream host={} streams={}",
            host_of(address.as_str()),
            types.join(",")
        );
        let (keep, sound_note) = match formats.decide() {
            ts::Decision::Play {
                keep, sound_note, ..
            } => (keep, sound_note),
            ts::Decision::UnsupportedVideo(name) => {
                return Err(StartError::UnsupportedVideo(name));
            }
            ts::Decision::Protected => return Err(StartError::Failed(PlaybackFailure::Protected)),
            ts::Decision::Unsupported => {
                return Err(StartError::Failed(PlaybackFailure::Unsupported));
            }
        };
        let segmenter = Segmenter::ts(TsProgram {
            program: formats.program,
            pmt_pid: formats.pmt_pid,
            pmt: formats.pmt,
            video: formats.video,
            keep,
        });
        let host = address.host_str().unwrap_or_default().to_owned();
        let live = LiveSession::start(reader, bytes, segmenter, ticket.token.clone(), host);
        let new = NewSession {
            channel_id: req.channel_id,
            stream_key: req.stream_key,
            saved_name: req.saved_name,
            kind: PlaybackKind::LiveTs,
            address,
            media_type: detect::HLS_TYPE,
            total_len: None,
            live: Some(Arc::new(live)),
            sound_note: sound_note.map(str::to_owned),
        };
        self.begin(ticket, new).ok_or(StartError::Cancelled)
    }

    /// 010 research.md R5: a plain MP3 or ADTS-AAC stream plays as `live_audio` on the same
    /// connection, cut into packed-audio segments.
    fn start_audio(
        &self,
        req: StartRequest,
        ticket: StartTicket,
        address: Url,
        reader: LiveReader,
        bytes: Vec<u8>,
        format: audio::AudioFormat,
    ) -> Result<Arc<Session>, StartError> {
        let host = address.host_str().unwrap_or_default().to_owned();
        log::info!(
            "audio stream host={host} format={}",
            match format {
                audio::AudioFormat::Mpeg => "mpeg",
                audio::AudioFormat::Adts => "adts",
            }
        );
        let segmenter = Segmenter::audio(format);
        let live = LiveSession::start(reader, bytes, segmenter, ticket.token.clone(), host);
        let new = NewSession {
            channel_id: req.channel_id,
            stream_key: req.stream_key,
            saved_name: req.saved_name,
            kind: PlaybackKind::LiveAudio,
            address,
            media_type: detect::HLS_TYPE,
            total_len: None,
            live: Some(Arc::new(live)),
            sound_note: None,
        };
        self.begin(ticket, new).ok_or(StartError::Cancelled)
    }

    /// The current session, if its ID is `id`.
    pub fn current(&self, id: &str) -> Option<Arc<Session>> {
        lock(&self.inner)
            .current
            .as_ref()
            .filter(|s| s.id == id)
            .cloned()
    }
}

/// What `start` plays.
#[derive(Debug, Clone)]
pub struct StartRequest {
    /// The channel, or the playlist entry ID for an entry no source lists.
    pub channel_id: String,
    pub stream_key: String,
    /// For a playlist entry no turned-on source lists (specs/006 research.md R12): its saved
    /// name, which names the history entry since there is no channel row. `None` for channels.
    pub saved_name: Option<String>,
    /// The channel's stream address. Never logged or sent to the webview.
    pub address: String,
    /// The Network timeout setting.
    pub timeout: Duration,
}

/// The first bytes of the channel address, read until the kind can be decided.
enum First {
    /// A transport stream of 188-byte packets (010 research.md R4).
    Ts(Vec<u8>),
    /// A plain MP3 or ADTS-AAC stream (010 research.md R5).
    Audio(Vec<u8>, audio::AudioFormat),
    /// Anything else, read as before: manifests whole (up to the cap), other bodies until
    /// they can be told apart.
    Other { body: Vec<u8>, truncated: bool },
}

fn is_file_header(b: &[u8]) -> bool {
    (b.len() >= 8 && &b[4..8] == b"ftyp") || b.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
}

async fn read_first(reader: &mut LiveReader, deadline: Instant) -> Result<First, StartError> {
    let mut body = Vec::new();
    loop {
        let sync = if is_file_header(&body) {
            ts::SyncSearch::NotTs
        } else {
            ts::find_sync(&body)
        };
        if matches!(sync, ts::SyncSearch::Found(_)) {
            return Ok(First::Ts(body));
        }
        let sound = if sync == ts::SyncSearch::NeedMore || is_file_header(&body) {
            audio::AudioSearch::NotAudio
        } else {
            audio::find(&body)
        };
        if let audio::AudioSearch::Found(format, _) = sound {
            return Ok(First::Audio(body, format));
        }
        if body.len() >= MANIFEST_CAP {
            body.truncate(MANIFEST_CAP);
            return Ok(First::Other {
                body,
                truncated: true,
            });
        }
        if sync != ts::SyncSearch::NeedMore
            && sound != audio::AudioSearch::NeedMore
            && detect::enough_to_decide(&body)
        {
            return Ok(First::Other {
                body,
                truncated: false,
            });
        }
        match tokio::time::timeout_at(deadline, reader.next_chunk()).await {
            Err(_) => return Err(StartError::Failed(PlaybackFailure::NoAnswer)),
            Ok(Ok(Some(chunk))) => body.extend_from_slice(&chunk),
            Ok(Ok(None)) | Ok(Err(LiveError::Stalled)) => {
                return Ok(First::Other {
                    body,
                    truncated: false,
                });
            }
            Ok(Err(LiveError::Cancelled)) => return Err(StartError::Cancelled),
            Ok(Err(LiveError::Fetch(err))) => {
                return Err(StartError::Failed(detect::failure_for_error(err)));
            }
        }
    }
}

/// Why `start` created no session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartError {
    Failed(PlaybackFailure),
    /// 010 research.md R7: `unsupported_video`, with the video format's name.
    UnsupportedVideo(&'static str),
    /// A newer Play, a stop or app close replaced this start.
    Cancelled,
}

/// Host of `address` for log lines; never the path or query (FR-015).
pub fn host_of(address: &str) -> String {
    Url::parse(address)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_else(|| "(invalid)".to_owned())
}

/// The `playback stopped` log line (research.md R13).
pub fn log_stopped(session: &Session) {
    log::info!(
        "playback stopped host={} secs={}",
        session.host,
        session.started_at.elapsed().as_secs()
    );
}

// 005 T007 — the session table (research.md R5, data-model.md `PlaybackSession`).
#[cfg(test)]
mod tests {
    use super::*;

    fn new_session(n: &str) -> NewSession {
        NewSession {
            channel_id: format!("ch-{n}"),
            stream_key: format!("key-{n}"),
            saved_name: None,
            kind: PlaybackKind::Hls,
            address: Url::parse(&format!("https://a.test/{n}/master.m3u8?token=x")).unwrap(),
            media_type: detect::HLS_TYPE,
            total_len: None,
            live: None,
            sound_note: None,
        }
    }

    fn start(service: &PlaybackService, n: &str) -> Arc<Session> {
        let (token, _) = service.prepare();
        service.begin(token, new_session(n)).unwrap()
    }

    #[test]
    fn ids_are_32_hex_characters_and_new_on_every_start() {
        let service = PlaybackService::new();
        let a = start(&service, "1");
        let b = start(&service, "1");
        for s in [&a, &b] {
            assert_eq!(s.id.len(), 32);
            assert!(s.id.chars().all(|c| c.is_ascii_hexdigit()));
        }
        assert_ne!(a.id, b.id);
        assert_eq!(b.host, "a.test");
        let (url, kind) = b.resource(0).unwrap();
        assert_eq!(url.path(), "/1/master.m3u8");
        assert_eq!(kind, ResourceKind::Playlist);
        assert_eq!(b.prefix(), format!("{STREAM_ORIGIN}/{}", b.id));
    }

    #[test]
    fn a_second_start_cancels_the_first_session() {
        let service = PlaybackService::new();
        let first = start(&service, "1");
        let (token, stopped) = service.prepare();
        assert!(
            first.cancel.is_cancelled(),
            "FR-005: stopped before the new fetch"
        );
        assert_eq!(stopped.unwrap().id, first.id);
        assert!(service.current(&first.id).is_none());
        let second = service.begin(token, new_session("2")).unwrap();
        assert!(!second.cancel.is_cancelled());
        assert!(service.current(&second.id).is_some());
    }

    #[test]
    fn a_replaced_or_stopped_start_creates_no_session() {
        let service = PlaybackService::new();
        let (old, _) = service.prepare();
        let (new, _) = service.prepare();
        assert!(old.token.is_cancelled());
        assert!(service.begin(old, new_session("1")).is_none());
        service.stop_current();
        assert!(new.token.is_cancelled());
        assert!(service.begin(new, new_session("2")).is_none());
    }

    #[test]
    fn stopping_an_unknown_or_old_id_does_nothing() {
        let service = PlaybackService::new();
        let first = start(&service, "1");
        let second = start(&service, "2");
        assert!(service.stop("0123456789abcdef0123456789abcdef").is_none());
        assert!(service.stop(&first.id).is_none());
        assert!(!second.cancel.is_cancelled());
        assert_eq!(service.stop(&second.id).unwrap().id, second.id);
        assert!(second.cancel.is_cancelled());
        assert!(service.current(&second.id).is_none());
    }

    #[test]
    fn first_body_is_served_once() {
        let service = PlaybackService::new();
        let s = start(&service, "1");
        assert!(s.take_first_body().is_none());
        s.set_first_body(b"#EXTM3U\n".to_vec());
        assert!(s.take_first_body().is_some());
        assert!(s.take_first_body().is_none());
    }

    #[test]
    fn resources_are_deduplicated_and_capped_keeping_resource_zero() {
        let service = PlaybackService::new();
        let s = start(&service, "1");
        let url = |i: usize| Url::parse(&format!("https://a.test/seg{i}.ts")).unwrap();
        let seg = ResourceKind::Segment;
        let first = s.add_resource(url(1), seg);
        assert_eq!(first, 1);
        assert_eq!(
            s.add_resource(url(1), seg),
            first,
            "same address, same number"
        );
        for i in 2..=MAX_RESOURCES + 10 {
            s.add_resource(url(i), seg);
        }
        assert_eq!(s.resource_count(), MAX_RESOURCES);
        assert!(s.resource(0).is_some(), "the channel address is kept");
        assert!(
            s.resource(first).is_none(),
            "the oldest segment was dropped"
        );
        let newest = s.add_resource(url(MAX_RESOURCES + 10), seg);
        assert_eq!(s.resource(newest).unwrap(), (url(MAX_RESOURCES + 10), seg));
        // A dropped address added again gets a new number.
        assert!(s.add_resource(url(1), seg) > newest);
    }

    #[test]
    fn failures_are_remembered() {
        let service = PlaybackService::new();
        let s = start(&service, "1");
        assert_eq!(s.failure(), None);
        s.record_failure(PlaybackFailure::NotFound, false);
        assert_eq!(s.failure(), Some(PlaybackFailure::NotFound));
        // A served answer does not clear the reason.
        s.record_success();
        assert_eq!(s.failure(), Some(PlaybackFailure::NotFound));
    }

    #[test]
    fn unreachable_requests_in_a_row_read_as_offline() {
        let service = PlaybackService::new();
        let s = start(&service, "1");
        s.record_failure(PlaybackFailure::NoAnswer, true);
        assert_eq!(
            s.failure(),
            Some(PlaybackFailure::NoAnswer),
            "one is not enough"
        );
        s.record_failure(PlaybackFailure::NoAnswer, true);
        assert_eq!(s.failure(), Some(PlaybackFailure::Offline));
        // Any answer breaks the run.
        s.record_success();
        assert_eq!(s.failure(), Some(PlaybackFailure::NoAnswer));
        s.record_failure(PlaybackFailure::NoAnswer, true);
        s.record_failure(PlaybackFailure::NotFound, false);
        s.record_failure(PlaybackFailure::NoAnswer, true);
        assert_eq!(s.failure(), Some(PlaybackFailure::NoAnswer));
    }
}

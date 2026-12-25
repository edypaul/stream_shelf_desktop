//! The live session behind `live_ts` and `live_audio` playback (010 research.md R3, R6): one
//! reader task per session feeds the upstream bytes into the segmenter, and stops on Close,
//! another channel, a stall, the end of the stream, or a player that stopped asking.
//!
//! No Tauri types (constitution Principle V); the gateway reads the playlist and segments
//! from here.

use std::time::Duration;

/// data-model.md `LIVE_IDLE_LIMIT`: no bytes from the server for this long is a stall, and the
/// session records `stream_stopped` (R3).
pub const LIVE_IDLE_LIMIT: Duration = Duration::from_secs(10);

/// data-model.md `PLAYER_IDLE_LIMIT`: no playlist request from the player for this long stops
/// the reader, because the window went away (R3).
pub const PLAYER_IDLE_LIMIT: Duration = Duration::from_secs(20);

use std::future::Future;
use std::sync::{Arc, Mutex};

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::segmenter::Segmenter;
use crate::models::playback::PlaybackFailure;
use crate::net::fetch::{LiveError, LiveReader};

/// Longest wait for the first segment when the player first asks for the playlist
/// (contracts/commands.md "Stream protocol"). 15 s, not 8: broadcast streams with an IDR
/// picture only every 6 s or more, or slow sources, need longer for the first cut (010
/// validation.md T2). The player's 15 s start limit (005 FR-010) still caps the whole start.
pub const FIRST_SEGMENT_WAIT: Duration = Duration::from_secs(15);

/// Where a live session's bytes come from: the upstream connection, or test data.
pub trait ChunkSource: Send + 'static {
    /// The next chunk; `Ok(None)` at the end of the stream.
    fn next_chunk(&mut self) -> impl Future<Output = Result<Option<Vec<u8>>, LiveError>> + Send;
}

impl ChunkSource for LiveReader {
    fn next_chunk(&mut self) -> impl Future<Output = Result<Option<Vec<u8>>, LiveError>> + Send {
        LiveReader::next_chunk(self)
    }
}

/// How often the reader task checks the stall and player rules.
const TICK: Duration = Duration::from_millis(500);

/// How often a waiting playlist request looks for the first segment.
const WAIT_STEP: Duration = Duration::from_millis(50);

#[derive(Debug)]
struct State {
    segmenter: Segmenter,
    stopped: Option<PlaybackFailure>,
    last_request: Instant,
}

/// data-model.md `LiveSession`: the segments of one live playback and why it stopped.
pub struct LiveSession {
    state: Arc<Mutex<State>>,
}

impl std::fmt::Debug for LiveSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveSession").finish_non_exhaustive()
    }
}

fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Why the reader stopped, for the log line (host and reason only, research.md R11).
fn stop(state: &Mutex<State>, host: &str, why: &str) {
    stop_with(state, host, why, PlaybackFailure::StreamStopped);
}

fn stop_with(state: &Mutex<State>, host: &str, why: &str, failure: PlaybackFailure) {
    lock(state).stopped = Some(failure);
    log::info!("live stream stopped host={host} reason={why}");
}

async fn read(
    mut source: impl ChunkSource,
    state: Arc<Mutex<State>>,
    cancel: CancellationToken,
    host: String,
) {
    let mut ticker = tokio::time::interval(TICK);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_bytes = Instant::now();
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => return,
            _ = ticker.tick() => {
                let now = Instant::now();
                if now.duration_since(last_bytes) >= LIVE_IDLE_LIMIT {
                    return stop(&state, &host, "stalled");
                }
                let asked = lock(&state).last_request;
                if now.duration_since(asked) >= PLAYER_IDLE_LIMIT {
                    return stop(&state, &host, "player_idle");
                }
            }
            chunk = source.next_chunk() => match chunk {
                Ok(Some(bytes)) => {
                    last_bytes = Instant::now();
                    let (ok, switched) = {
                        let mut s = lock(&state);
                        let ok = s.segmenter.push(&bytes, last_bytes);
                        (ok, s.segmenter.unplayable_video().is_some())
                    };
                    if switched {
                        // Spec edge case: a later PMT changed the video to one that can't play.
                        return stop_with(
                            &state,
                            &host,
                            "video_changed",
                            PlaybackFailure::UnsupportedVideo,
                        );
                    }
                    if !ok {
                        return stop(&state, &host, "not_ts");
                    }
                }
                Ok(None) => return stop(&state, &host, "ended"),
                Err(LiveError::Cancelled) => return,
                Err(LiveError::Stalled) => return stop(&state, &host, "stalled"),
                Err(LiveError::Fetch(_)) => return stop(&state, &host, "dropped"),
            },
        }
    }
}

impl LiveSession {
    /// Starts the reader task: `initial` (the bytes read at start) then `source`, into
    /// `segmenter`, until `cancel`, a stall, the end, or a player that stopped asking.
    /// `host` names the server in log lines.
    pub fn start(
        source: impl ChunkSource,
        initial: Vec<u8>,
        mut segmenter: Segmenter,
        cancel: CancellationToken,
        host: String,
    ) -> Self {
        let now = Instant::now();
        let stopped = if segmenter.push(&initial, now) {
            None
        } else {
            Some(PlaybackFailure::StreamStopped)
        };
        let state = Arc::new(Mutex::new(State {
            segmenter,
            stopped,
            last_request: now,
        }));
        if stopped.is_none() {
            tokio::spawn(read(source, Arc::clone(&state), cancel, host));
        }
        Self { state }
    }

    /// The live playlist for the player; waits up to `wait` for the first segment. Counts as
    /// the player asking (the 20 s rule). `Err` after the session stopped, with the reason.
    pub async fn playlist(&self, prefix: &str, wait: Duration) -> Result<String, PlaybackFailure> {
        let until = Instant::now() + wait;
        lock(&self.state).last_request = Instant::now();
        loop {
            {
                let state = lock(&self.state);
                if let Some(failure) = state.stopped {
                    return Err(failure);
                }
                if let Some(text) = state.segmenter.playlist(prefix) {
                    return Ok(text);
                }
            }
            if Instant::now() >= until {
                return Err(PlaybackFailure::NoAnswer);
            }
            tokio::time::sleep(WAIT_STEP).await;
        }
    }

    /// The bytes of segment `seq`, if still kept.
    pub fn segment(&self, seq: u64) -> Option<Arc<Vec<u8>>> {
        lock(&self.state).segmenter.segment(seq)
    }

    /// Why the reader stopped, if it did (not set when cancelled).
    pub fn stopped(&self) -> Option<PlaybackFailure> {
        lock(&self.state).stopped
    }

    /// Content type of the segments: `video/mp2t`, `audio/mpeg` or `audio/aac`.
    pub fn content_type(&self) -> &'static str {
        lock(&self.state).segmenter.content_type()
    }

    /// Bytes held by the segmenter.
    pub fn held_bytes(&self) -> usize {
        lock(&self.state).segmenter.held_bytes()
    }
}

/// 010 T009: the live session's stop rules, with a paused clock and in-memory data.
#[cfg(test)]
mod tests {
    use tokio::sync::mpsc;

    use super::*;
    use crate::playback::segmenter::TsProgram;
    use crate::playback::ts::{self, PacketReader, PsiReader};
    use crate::playback::tsgen::TsStream;

    struct Feed(mpsc::Receiver<Vec<u8>>);

    impl ChunkSource for Feed {
        async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, LiveError> {
            Ok(self.0.recv().await)
        }
    }

    fn segmenter() -> Segmenter {
        let mut s = TsStream::h264_aac();
        let mut psi = PsiReader::new();
        PacketReader::new().push(&s.seconds(0.5), |p| psi.push_packet(p));
        let f = psi.formats().unwrap();
        let ts::Decision::Play { keep, .. } = f.decide() else {
            panic!()
        };
        Segmenter::ts(TsProgram {
            program: f.program,
            pmt_pid: f.pmt_pid,
            pmt: f.pmt,
            video: f.video,
            keep,
        })
    }

    fn session() -> (LiveSession, mpsc::Sender<Vec<u8>>, CancellationToken) {
        let (tx, rx) = mpsc::channel(64);
        let cancel = CancellationToken::new();
        let live = LiveSession::start(
            Feed(rx),
            Vec::new(),
            segmenter(),
            cancel.clone(),
            "a.test".into(),
        );
        (live, tx, cancel)
    }

    /// Sends `seconds` of stream in real-time steps of 0.2 s.
    async fn send(tx: &mpsc::Sender<Vec<u8>>, stream: &mut TsStream, seconds: f64) {
        for _ in 0..(seconds / 0.2).round() as usize {
            tx.send(stream.seconds(0.2)).await.unwrap();
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_initial_bytes_and_the_stream_make_segments() {
        let (tx, rx) = mpsc::channel(64);
        let mut stream = TsStream::h264_aac();
        let initial = stream.seconds(1.0);
        let live = LiveSession::start(
            Feed(rx),
            initial,
            segmenter(),
            CancellationToken::new(),
            "a.test".into(),
        );
        send(&tx, &mut stream, 5.0).await;
        let text = live
            .playlist("http://stream.localhost/s", FIRST_SEGMENT_WAIT)
            .await
            .unwrap();
        assert!(text.contains("http://stream.localhost/s/1\n"));
        assert!(live.segment(0).is_some());
        assert!(live.held_bytes() > 0);
        assert_eq!(live.stopped(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_playlist_request_waits_for_the_first_segment() {
        let (live, tx, _cancel) = session();
        let feeder = tokio::spawn(async move {
            let mut stream = TsStream::h264_aac();
            send(&tx, &mut stream, 5.0).await;
            tx
        });
        let began = Instant::now();
        let text = live.playlist("p", FIRST_SEGMENT_WAIT).await.unwrap();
        assert!(text.starts_with("#EXTM3U"));
        let waited = began.elapsed();
        assert!(
            waited >= Duration::from_secs(2) && waited < Duration::from_secs(4),
            "{waited:?}"
        );
        drop(feeder);

        // Bytes keep coming (padding only) but no segment within the wait: no answer.
        let (live, tx, _cancel) = session();
        let mut null = vec![0xFF_u8; 188];
        null[..4].copy_from_slice(&[0x47, 0x1F, 0xFF, 0x10]);
        let trickle = tokio::spawn(async move {
            while tx.send(null.clone()).await.is_ok() {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
        let began = Instant::now();
        assert_eq!(
            live.playlist("p", FIRST_SEGMENT_WAIT).await,
            Err(PlaybackFailure::NoAnswer)
        );
        assert!(began.elapsed() >= FIRST_SEGMENT_WAIT);
        trickle.abort();

        // No bytes at all: the 10 s stall rule ends it before the 15 s wait does.
        let (live, _tx, _cancel) = session();
        let began = Instant::now();
        assert_eq!(
            live.playlist("p", FIRST_SEGMENT_WAIT).await,
            Err(PlaybackFailure::StreamStopped)
        );
        assert!(began.elapsed() < FIRST_SEGMENT_WAIT);
    }

    #[tokio::test(start_paused = true)]
    async fn ten_seconds_without_bytes_is_a_stall() {
        let (live, tx, _cancel) = session();
        let mut stream = TsStream::h264_aac();
        send(&tx, &mut stream, 3.0).await;
        tokio::time::sleep(Duration::from_secs(9)).await;
        assert!(live.playlist("p", Duration::ZERO).await.is_ok(), "not yet");
        tokio::time::sleep(Duration::from_millis(1_600)).await;
        assert_eq!(live.stopped(), Some(PlaybackFailure::StreamStopped));
        assert_eq!(
            live.playlist("p", Duration::ZERO).await,
            Err(PlaybackFailure::StreamStopped)
        );
        assert!(tx.is_closed(), "the reader let go of the source");
    }

    #[tokio::test(start_paused = true)]
    async fn the_end_of_the_stream_stops_the_session() {
        let (live, tx, _cancel) = session();
        let mut stream = TsStream::h264_aac();
        send(&tx, &mut stream, 3.0).await;
        drop(tx);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(live.stopped(), Some(PlaybackFailure::StreamStopped));
    }

    #[tokio::test(start_paused = true)]
    async fn a_player_that_stops_asking_stops_the_reader() {
        let (live, tx, _cancel) = session();
        let mut stream = TsStream::h264_aac();
        // Asked every 5 s: keeps going for a minute.
        for _ in 0..12 {
            send(&tx, &mut stream, 5.0).await;
            assert!(live.playlist("p", Duration::ZERO).await.is_ok());
        }
        // Not asked: stops after 20 s.
        send(&tx, &mut stream, 19.0).await;
        assert_eq!(live.stopped(), None);
        let mut closed = false;
        for _ in 0..15 {
            if tx.send(stream.seconds(0.2)).await.is_err() {
                closed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert!(closed, "the reader dropped the source");
        assert_eq!(live.stopped(), Some(PlaybackFailure::StreamStopped));
    }

    #[tokio::test(start_paused = true)]
    async fn cancelling_stops_the_reader_at_once() {
        let (live, tx, cancel) = session();
        let mut stream = TsStream::h264_aac();
        send(&tx, &mut stream, 1.0).await;
        cancel.cancel();
        tokio::time::timeout(Duration::from_millis(50), tx.closed())
            .await
            .expect("the source is dropped at once");
        assert_eq!(live.stopped(), None, "a cancel is not a failure");
    }
}

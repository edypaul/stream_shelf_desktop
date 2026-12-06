//! Channel playback (research.md R2–R5, R8): the single playback session, its resource
//! table, and cancellation. The `stream` URI scheme handler in `lib.rs` is the only
//! Tauri-facing part; this module has no Tauri types (constitution Principle V).

pub mod detect;
pub mod gateway;
pub mod rewrite;

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::models::playback::{PlaybackFailure, PlaybackKind};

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
    by_index: HashMap<u64, Url>,
    by_url: HashMap<String, u64>,
    order: VecDeque<u64>,
    next: u64,
}

impl Resources {
    fn add(&mut self, url: Url) -> u64 {
        if let Some(&n) = self.by_url.get(url.as_str()) {
            return n;
        }
        let n = self.next;
        self.next += 1;
        self.by_url.insert(url.as_str().to_owned(), n);
        self.by_index.insert(n, url);
        if n != 0 {
            self.order.push_back(n);
        }
        while self.by_index.len() > MAX_RESOURCES {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(url) = self.by_index.remove(&old) {
                self.by_url.remove(url.as_str());
            }
        }
        n
    }
}

/// What a new session is created from.
#[derive(Debug, Clone)]
pub struct NewSession {
    pub channel_id: String,
    pub stream_key: String,
    pub kind: PlaybackKind,
    /// The channel address after redirects; becomes resource 0.
    pub address: Url,
    /// The first playlist, already rewritten, served once for resource 0.
    pub first_body: Option<Vec<u8>>,
}

/// data-model.md `PlaybackSession`: at most one exists (FR-005).
#[derive(Debug)]
pub struct Session {
    /// data-model.md `PlaybackSession.id`: 32 hex characters, new for every start.
    pub id: String,
    pub channel_id: String,
    pub stream_key: String,
    pub kind: PlaybackKind,
    /// Host of the channel address, for log lines (never the full address).
    pub host: String,
    pub cancel: CancellationToken,
    pub started_at: Instant,
    resources: Mutex<Resources>,
    first_body: Mutex<Option<Vec<u8>>>,
    last_failure: Mutex<Option<PlaybackFailure>>,
}

impl Session {
    /// The number for `url`, adding it if new. The same address keeps its number.
    pub fn add_resource(&self, url: Url) -> u64 {
        lock(&self.resources).add(url)
    }

    pub fn resource(&self, n: u64) -> Option<Url> {
        lock(&self.resources).by_index.get(&n).cloned()
    }

    pub fn resource_count(&self) -> usize {
        lock(&self.resources).by_index.len()
    }

    /// The first playlist body, once; later requests for resource 0 fetch it again
    /// (live playlists change).
    pub fn take_first_body(&self) -> Option<Vec<u8>> {
        lock(&self.first_body).take()
    }

    /// data-model.md `PlaybackSession.lastFailure` (research.md R8).
    pub fn set_failure(&self, failure: PlaybackFailure) {
        *lock(&self.last_failure) = Some(failure);
    }

    pub fn last_failure(&self) -> Option<PlaybackFailure> {
        *lock(&self.last_failure)
    }
}

/// A start in progress: its number and the token its fetch runs under.
#[derive(Debug, Clone)]
pub struct StartTicket {
    number: u64,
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
            id: uuid::Uuid::new_v4().simple().to_string(),
            channel_id: new.channel_id,
            stream_key: new.stream_key,
            kind: new.kind,
            host,
            cancel: ticket.token,
            started_at: Instant::now(),
            resources: Mutex::new(Resources::default()),
            first_body: Mutex::new(new.first_body),
            last_failure: Mutex::new(None),
        });
        session.add_resource(new.address);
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

    /// The current session, if its ID is `id`.
    pub fn current(&self, id: &str) -> Option<Arc<Session>> {
        lock(&self.inner)
            .current
            .as_ref()
            .filter(|s| s.id == id)
            .cloned()
    }
}

// 005 T007 — the session table (research.md R5, data-model.md `PlaybackSession`).
#[cfg(test)]
mod tests {
    use super::*;

    fn new_session(n: &str) -> NewSession {
        NewSession {
            channel_id: format!("ch-{n}"),
            stream_key: format!("key-{n}"),
            kind: PlaybackKind::Hls,
            address: Url::parse(&format!("https://a.test/{n}/master.m3u8?token=x")).unwrap(),
            first_body: Some(b"#EXTM3U\n".to_vec()),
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
        assert_eq!(b.resource(0).unwrap().path(), "/1/master.m3u8");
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
        assert!(s.take_first_body().is_some());
        assert!(s.take_first_body().is_none());
    }

    #[test]
    fn resources_are_deduplicated_and_capped_keeping_resource_zero() {
        let service = PlaybackService::new();
        let s = start(&service, "1");
        let url = |i: usize| Url::parse(&format!("https://a.test/seg{i}.ts")).unwrap();
        let first = s.add_resource(url(1));
        assert_eq!(first, 1);
        assert_eq!(s.add_resource(url(1)), first, "same address, same number");
        for i in 2..=MAX_RESOURCES + 10 {
            s.add_resource(url(i));
        }
        assert_eq!(s.resource_count(), MAX_RESOURCES);
        assert!(s.resource(0).is_some(), "the channel address is kept");
        assert!(
            s.resource(first).is_none(),
            "the oldest segment was dropped"
        );
        let newest = s.add_resource(url(MAX_RESOURCES + 10));
        assert_eq!(s.resource(newest).unwrap(), url(MAX_RESOURCES + 10));
        // A dropped address added again gets a new number.
        assert!(s.add_resource(url(1)) > newest);
    }

    #[test]
    fn failures_are_remembered() {
        let service = PlaybackService::new();
        let s = start(&service, "1");
        assert_eq!(s.last_failure(), None);
        s.set_failure(PlaybackFailure::NotFound);
        assert_eq!(s.last_failure(), Some(PlaybackFailure::NotFound));
    }
}

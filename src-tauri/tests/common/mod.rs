//! Shared helpers for the 003 integration tests (tasks T003). Everything runs against
//! local `wiremock` servers through `NetPolicy::for_tests`; nothing contacts the internet.

#![allow(dead_code)]

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use streamshelf_lib::ingest::{ImportTarget, import_from_path};
use streamshelf_lib::models::import::ImportReport;
use streamshelf_lib::models::scan::{ChannelHealthUpdate, ScanStatus};
use streamshelf_lib::models::source::{ImportOutcome, SourceSummary};
use streamshelf_lib::net::host_gate::HostGates;
use streamshelf_lib::net::{Net, NetPolicy};
use streamshelf_lib::scan::{ScanReporter, ScanTuning};
use streamshelf_lib::state::AppState;
use tokio::time::Instant;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub const MEDIA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/media/");

pub fn media(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(MEDIA).join(name)).unwrap()
}

/// Fake host names used by the tests. `*.test` names map to the local server;
/// `private.test` maps to a private address (always blocked); others do not resolve.
pub fn host_map() -> HashMap<String, IpAddr> {
    let local: IpAddr = "127.0.0.1".parse().unwrap();
    let mut map: HashMap<String, IpAddr> = ["a.test", "b.test", "c.test", "d.test", "e.test"]
        .into_iter()
        .map(|h| (h.to_owned(), local))
        .collect();
    map.insert("private.test".into(), "10.0.0.5".parse().unwrap());
    map
}

/// A test client. `spacing` is the per-host gap (0 for speed, 500 ms for gate tests).
pub fn test_net(spacing: Duration) -> Arc<Net> {
    Arc::new(Net::new(NetPolicy::for_tests(host_map()), HostGates::new(2, spacing)).unwrap())
}

/// Fast timing for tests: short retry delay; everything else as in production.
pub fn fast_tuning() -> ScanTuning {
    ScanTuning {
        retry_delay: Duration::from_millis(100),
        ..ScanTuning::default()
    }
}

/// `http://<host>:<port><path>` on the mock server.
pub fn at(server: &MockServer, host: &str, p: &str) -> String {
    format!("http://{host}:{}{p}", server.address().port())
}

pub async fn serve(server: &MockServer, p: &str, status: u16, body: Vec<u8>) {
    Mock::given(method("GET"))
        .and(path(p))
        .respond_with(ResponseTemplate::new(status).set_body_bytes(body))
        .mount(server)
        .await;
}

pub async fn serve_delayed(server: &MockServer, p: &str, body: Vec<u8>, delay: Duration) {
    Mock::given(method("GET"))
        .and(path(p))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(body)
                .set_delay(delay),
        )
        .mount(server)
        .await;
}

/// `#EXTM3U` text from `(name, url)` pairs.
pub fn playlist(entries: &[(&str, &str)]) -> String {
    let mut text = String::from("#EXTM3U\n");
    for (name, url) in entries {
        text.push_str(&format!("#EXTINF:-1,{name}\n{url}\n"));
    }
    text
}

/// Records when each request arrived, then answers like `inner`.
pub struct Stamped {
    pub at: Arc<Mutex<Vec<(std::time::Instant, String)>>>,
    pub body: Vec<u8>,
    pub delay: Duration,
}

impl wiremock::Respond for Stamped {
    fn respond(&self, req: &wiremock::Request) -> ResponseTemplate {
        self.at
            .lock()
            .unwrap()
            .push((std::time::Instant::now(), req.url.path().to_owned()));
        ResponseTemplate::new(200)
            .set_body_bytes(self.body.clone())
            .set_delay(self.delay)
    }
}

/// Serve every GET with `Stamped`; returns the shared arrival log.
pub async fn serve_stamped(
    server: &MockServer,
    body: Vec<u8>,
    delay: Duration,
) -> Arc<Mutex<Vec<(std::time::Instant, String)>>> {
    let at = Arc::new(Mutex::new(Vec::new()));
    Mock::given(method("GET"))
        .respond_with(Stamped {
            at: Arc::clone(&at),
            body,
            delay,
        })
        .mount(server)
        .await;
    at
}

// ---------- reporter ----------

#[derive(Default)]
pub struct Recording {
    pub statuses: Mutex<Vec<(Instant, ScanStatus)>>,
    pub updates: Mutex<Vec<ChannelHealthUpdate>>,
    pub batches: Mutex<Vec<usize>>,
}

impl ScanReporter for Recording {
    fn status(&self, status: &ScanStatus) {
        self.statuses
            .lock()
            .unwrap()
            .push((Instant::now(), status.clone()));
    }
    fn health(&self, updates: &[ChannelHealthUpdate]) {
        self.batches.lock().unwrap().push(updates.len());
        self.updates.lock().unwrap().extend_from_slice(updates);
    }
}

impl Recording {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn last_status(&self) -> ScanStatus {
        self.statuses.lock().unwrap().last().unwrap().1.clone()
    }
}

// ---------- log capture ----------

struct Capture;
static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }
    fn log(&self, record: &log::Record<'_>) {
        if record.target().starts_with("streamshelf") {
            RECORDS
                .lock()
                .unwrap()
                .push(format!("{} {}", record.target(), record.args()));
        }
    }
    fn flush(&self) {}
}

pub fn install_logger() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        log::set_logger(&Capture).expect("logger installed once");
        log::set_max_level(log::LevelFilter::Trace);
    });
}

pub fn logs() -> Vec<String> {
    RECORDS.lock().unwrap().clone()
}

// ---------- app state ----------

/// (name, health_status, last_error, failure_kind, last_checked_at is set)
pub type HealthRow = (String, String, Option<String>, Option<String>, bool);

pub struct Env {
    pub dir: tempfile::TempDir,
    pub state: AppState,
    pub net: Arc<Net>,
}

pub fn env_with(net: Arc<Net>, tuning: ScanTuning) -> Env {
    install_logger();
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::initialize_with(
        &dir.path().join("data"),
        "0.1.0".into(),
        Some(Arc::clone(&net)),
        tuning,
    );
    assert!(state.status().data_store.is_ready());
    Env { dir, state, net }
}

pub fn env() -> Env {
    env_with(test_net(Duration::ZERO), fast_tuning())
}

impl Env {
    /// Import an M3U playlist built from `(name, url)` pairs as a new file source.
    pub fn add_playlist(&self, file: &str, entries: &[(&str, &str)]) -> SourceSummary {
        self.add_m3u(file, &playlist(entries))
    }

    /// Import raw M3U text as a new file source.
    pub fn add_m3u(&self, file: &str, text: &str) -> SourceSummary {
        self.add_bytes(file, text.as_bytes())
    }

    /// Import raw bytes (any encoding) as a new file source.
    pub fn add_bytes(&self, file: &str, bytes: &[u8]) -> SourceSummary {
        self.import(file, bytes, ImportTarget::New { display_name: None })
    }

    /// Replace an existing file source's channels with `entries` (Update from file).
    pub fn update_playlist(&self, source_id: &str, file: &str, entries: &[(&str, &str)]) {
        self.import(
            file,
            playlist(entries).as_bytes(),
            ImportTarget::Existing {
                source_id: source_id.to_owned(),
            },
        );
    }

    /// Apply raw bytes to an existing file source; returns the import report.
    pub fn update_bytes(&self, source_id: &str, file: &str, bytes: &[u8]) -> ImportReport {
        let path = self.dir.path().join(file);
        std::fs::write(&path, bytes).unwrap();
        let guard = self.state.try_begin_import().expect("not busy");
        let target = ImportTarget::Existing {
            source_id: source_id.to_owned(),
        };
        match import_from_path(&self.state, &guard, &path, target).unwrap() {
            ImportOutcome::Imported { report, .. } => report,
            ImportOutcome::Cancelled => unreachable!(),
        }
    }

    fn import(&self, file: &str, bytes: &[u8], target: ImportTarget) -> SourceSummary {
        let path = self.dir.path().join(file);
        std::fs::write(&path, bytes).unwrap();
        let guard = self.state.try_begin_import().expect("not busy");
        match import_from_path(&self.state, &guard, &path, target).unwrap() {
            ImportOutcome::Imported { source, .. } => source,
            ImportOutcome::Cancelled => unreachable!(),
        }
    }

    /// Channel id by name.
    pub fn id_of(&self, name: &str) -> String {
        self.sql(|c| {
            c.query_row("SELECT id FROM channels WHERE name = ?1", [name], |r| {
                r.get(0)
            })
            .unwrap()
        })
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let p = self.dir.path().join(name);
        std::fs::write(&p, text).unwrap();
        p
    }

    pub fn sql<T>(&self, f: impl FnOnce(&mut rusqlite::Connection) -> T) -> T {
        let mut out = None;
        self.state
            .with_db(|conn| {
                out = Some(f(conn));
                Ok(())
            })
            .unwrap();
        out.unwrap()
    }

    /// (name, health_status, last_error, failure_kind, last_checked_at is set)
    pub fn health(&self) -> Vec<HealthRow> {
        self.sql(|c| {
            c.prepare(
                "SELECT name, health_status, last_error, failure_kind, last_checked_at IS NOT NULL
                 FROM channels ORDER BY name, id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
        })
    }

    pub fn health_of(&self, name: &str) -> (String, Option<String>) {
        self.sql(|c| {
            c.query_row(
                "SELECT health_status, last_error FROM channels WHERE name = ?1",
                [name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        })
    }

    pub fn count(&self, sql: &str) -> i64 {
        self.sql(|c| c.query_row(sql, [], |r| r.get(0)).unwrap())
    }

    pub fn set(&self, key: &str, value: &str) {
        self.sql(|c| {
            c.execute(
                "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, 't')
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                [key, value],
            )
            .unwrap()
        });
    }
}

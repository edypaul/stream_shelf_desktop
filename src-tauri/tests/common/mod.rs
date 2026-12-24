//! Shared helpers for the integration tests (003 tasks T003; 004 fixture library T003; 005
//! playback servers T003; 010 transport streams and live server T002, T003).
//! Everything runs against local `wiremock` servers through `NetPolicy::for_tests`; nothing
//! contacts the internet.

#![allow(dead_code)]

/// 010 T003: the endless local server for live streams.
pub mod live_server;
/// 010 T002: generated transport streams.
pub mod ts;

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use streamshelf_lib::db::health::{CheckResult, record_results};
use streamshelf_lib::ingest::{ImportTarget, import_from_path};
use streamshelf_lib::models::channel::HealthStatus;
use streamshelf_lib::models::health::{CannotPlay, CheckStage, FailureKind, HealthReason};
use streamshelf_lib::models::import::ImportReport;
use streamshelf_lib::models::playlist::PlaylistSummary;
use streamshelf_lib::models::scan::{ChannelHealthUpdate, ScanStatus};
use streamshelf_lib::models::source::{ImportOutcome, SourceSummary};
use streamshelf_lib::net::host_gate::HostGates;
use streamshelf_lib::net::{Net, NetPolicy};
use streamshelf_lib::scan::{ScanReporter, ScanTuning};
use streamshelf_lib::state::AppState;
use streamshelf_lib::validation::CheckOutcome;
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

/// Timed runs per timing test (007 research.md R14).
pub const TIMED_RUNS: usize = 5;

/// The median time of `runs` calls of `f`, and the last result (007 research.md R14): one
/// slow run from scheduler noise doesn't fail a test, a real slowdown still does. Warm up
/// before calling.
pub fn median_time<T>(runs: usize, mut f: impl FnMut() -> T) -> (Duration, T) {
    assert!(runs > 0);
    let mut times = Vec::with_capacity(runs);
    let mut last = None;
    for _ in 0..runs {
        let started = std::time::Instant::now();
        last = Some(f());
        times.push(started.elapsed());
    }
    times.sort();
    (times[runs / 2], last.expect("at least one run"))
}

/// A page budget: the release figure, doubled in debug builds (007 research.md R14).
pub fn page_budget(release_ms: u64) -> Duration {
    Duration::from_millis(if cfg!(debug_assertions) {
        release_ms * 2
    } else {
        release_ms
    })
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
    pub state: AppState,
    pub net: Arc<Net>,
    /// Last, so it is dropped after `state` has closed the store: Windows won't delete a folder
    /// holding an open database, and the folder would be left in %TEMP%.
    pub dir: tempfile::TempDir,
}

/// Close the store as the app does on exit: a scan still running would otherwise keep it open
/// past the test, and Windows would leave the temp folder behind.
impl Drop for Env {
    fn drop(&mut self) {
        self.state.close();
    }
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

// ---------- playlist library (006 T003) ----------

/// Stream addresses of [`PlaylistLibrary`]; `SHARED` is listed by two sources.
pub mod streams {
    pub const ALPHA: &str = "http://alpha.test/live.m3u8";
    pub const SHARED: &str = "http://shared.test/live.m3u8";
    pub const BETA: &str = "http://beta.test/live.m3u8";
    pub const GAMMA: &str = "http://gamma.test/live.m3u8";
    pub const DELTA: &str = "http://delta.test/live.m3u8";
}

/// Three turned-on sources: `news` (Alpha News, Shared News), `more` (Shared Again with the same
/// stream as Shared News, Beta Sport) and `kids` (Gamma Kids, Delta Music).
pub struct PlaylistLibrary {
    pub news: SourceSummary,
    pub more: SourceSummary,
    pub kids: SourceSummary,
}

impl Env {
    pub fn playlist_library(&self) -> PlaylistLibrary {
        let news = self.add_playlist(
            "news.m3u",
            &[
                ("Alpha News", streams::ALPHA),
                ("Shared News", streams::SHARED),
            ],
        );
        let more = self.add_playlist(
            "more.m3u",
            &[
                ("Shared Again", streams::SHARED),
                ("Beta Sport", streams::BETA),
            ],
        );
        let kids = self.add_playlist(
            "kids.m3u",
            &[
                ("Gamma Kids", streams::GAMMA),
                ("Delta Music", streams::DELTA),
            ],
        );
        PlaylistLibrary { news, more, kids }
    }

    /// A new playlist named `name` holding the channels named `channels`, in that order.
    pub fn playlist_with(&self, name: &str, channels: &[&str]) -> PlaylistSummary {
        let created = self.state.create_playlist(name, None).unwrap();
        for channel in channels {
            self.state
                .add_to_playlist(&created.id, &self.id_of(channel))
                .unwrap();
        }
        self.state.get_playlist(&created.id).unwrap()
    }
}

// ---------- 009 TV guide fixtures (T003) ----------

/// A guide fixture from `tests/fixtures/guides/` with its `{T<minutes>,<form>}` placeholders
/// filled relative to `now` (`<form>`: an offset such as `+0100`, `none` or `short`).
pub fn guide_text(name: &str, now: chrono::DateTime<chrono::Utc>) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/guides")
        .join(name);
    let text = std::fs::read_to_string(path).unwrap();
    let re = regex::Regex::new(r"\{T([+-]\d+),([^}]+)\}").unwrap();
    let out = re.replace_all(&text, |c: &regex::Captures<'_>| {
        let t = now + chrono::Duration::minutes(c[1].parse().unwrap());
        match &c[2] {
            "none" => t.format("%Y%m%d%H%M%S").to_string(),
            "short" => t.format("%Y%m%d%H%M").to_string(),
            offset => {
                let sign = if offset.starts_with('-') { -1 } else { 1 };
                let h: i32 = offset[1..3].parse().unwrap();
                let m: i32 = offset[3..5].parse().unwrap();
                let tz = chrono::FixedOffset::east_opt(sign * (h * 3600 + m * 60)).unwrap();
                format!("{} {offset}", t.with_timezone(&tz).format("%Y%m%d%H%M%S"))
            }
        }
    });
    out.replace("{LONG}", &"X".repeat(300))
}

/// gzip-compressed `bytes`.
pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(bytes).unwrap();
    e.finish().unwrap()
}

/// Serve `bytes` as a guide at `p`, with an ETag; a matching `If-None-Match` gets `304`.
pub async fn serve_guide(server: &MockServer, p: &str, bytes: Vec<u8>, etag: &str) {
    Mock::given(method("GET"))
        .and(path(p))
        .and(wiremock::matchers::header("If-None-Match", etag))
        .respond_with(ResponseTemplate::new(304))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(p))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("ETag", etag)
                .set_body_bytes(bytes),
        )
        .mount(server)
        .await;
}

impl Env {
    /// Add a guide from a file through `AppState`, as the command does after the picker.
    pub fn add_guide_file(&self, path: &Path) -> streamshelf_lib::models::guide::GuideOutcome {
        let guard = self.state.try_begin_import().expect("no import running");
        self.state
            .read_guide_file(
                &guard,
                path,
                streamshelf_lib::state::GuideTarget::New { name: None },
            )
            .unwrap()
    }

    /// Add a web guide through `guide_fetch`, as the command does.
    pub async fn add_guide_url(
        &self,
        url: &str,
    ) -> Result<streamshelf_lib::models::guide::GuideOutcome, streamshelf_lib::errors::AppError>
    {
        let net = self.state.net().cloned().expect("a network client");
        streamshelf_lib::guide_fetch::add_from_url(
            self.state.db(),
            &net,
            self.state.imports(),
            url,
            None,
        )
        .await
    }

    /// Write `bytes` as `name` in this test's folder and return its path.
    pub fn write_guide(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

// ---------- fixture library (004 T003) ----------

/// One playlist entry with the metadata Discover searches and filters on.
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub url: String,
    pub country: Option<String>,
    pub language: Option<String>,
    pub group: Option<String>,
    pub logo: Option<String>,
}

/// An entry with no metadata. Chain `.country()`, `.lang()`, `.group()`, `.logo()`.
pub fn entry(name: &str, url: &str) -> Entry {
    Entry {
        name: name.into(),
        url: url.into(),
        country: None,
        language: None,
        group: None,
        logo: None,
    }
}

impl Entry {
    /// `tvg-country`, e.g. "ES".
    pub fn country(mut self, code: &str) -> Self {
        self.country = Some(code.into());
        self
    }
    /// `tvg-language`, e.g. "Spanish" or "Spanish;English".
    pub fn lang(mut self, value: &str) -> Self {
        self.language = Some(value.into());
        self
    }
    /// `group-title`, which sets the genres, e.g. "News" or "News;Sports".
    pub fn group(mut self, value: &str) -> Self {
        self.group = Some(value.into());
        self
    }
    /// `tvg-logo` address.
    pub fn logo(mut self, url: &str) -> Self {
        self.logo = Some(url.into());
        self
    }
}

/// `#EXTM3U` text with `tvg-*` and `group-title` attributes.
pub fn library_m3u(entries: &[Entry]) -> String {
    let mut text = String::from("#EXTM3U\n");
    for e in entries {
        text.push_str("#EXTINF:-1");
        for (attr, value) in [
            ("tvg-country", &e.country),
            ("tvg-language", &e.language),
            ("tvg-logo", &e.logo),
            ("group-title", &e.group),
        ] {
            if let Some(v) = value {
                text.push_str(&format!(" {attr}=\"{v}\""));
            }
        }
        text.push_str(&format!(",{}\n{}\n", e.name, e.url));
    }
    text
}

/// One stored check, oldest first in [`Env::record_history`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// Working.
    Ok,
    /// Unstable (counts as a success).
    Slow,
    /// Not working, confirmed.
    Fail,
    /// 010: Working, but it can't be played here.
    Unplayable(CannotPlay),
}

impl Check {
    pub fn outcome(self) -> CheckOutcome {
        let (status, stage, reason, failure_kind) = match self {
            Check::Ok | Check::Unplayable(_) => (HealthStatus::Healthy, None, None, None),
            Check::Slow => (HealthStatus::Degraded, None, Some(HealthReason::Slow), None),
            Check::Fail => (
                HealthStatus::Unavailable,
                Some(CheckStage::Response),
                Some(HealthReason::NotFound),
                Some(FailureKind::Confirmed),
            ),
        };
        CheckOutcome {
            status,
            stage,
            reason,
            failure_kind,
            duration_ms: 100,
            time_to_media_ms: None,
            cannot_play: match self {
                Check::Unplayable(code) => Some(code),
                _ => None,
            },
        }
    }
}

/// `n` minutes before now, as stored.
pub fn minutes_ago(n: i64) -> String {
    (chrono::Utc::now() - chrono::Duration::minutes(n))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

impl Env {
    /// Import `entries` as a new file source whose `created_at` is strictly later than every
    /// earlier source's, so source order (and so the primary channel) is predictable.
    pub fn add_library(&self, file: &str, entries: &[Entry]) -> SourceSummary {
        let newest: Option<String> = self.sql(|c| {
            c.query_row("SELECT max(created_at) FROM sources", [], |r| r.get(0))
                .unwrap()
        });
        while newest.as_deref() >= Some(streamshelf_lib::db::now().as_str()) {
            std::thread::sleep(Duration::from_millis(1));
        }
        self.add_m3u(file, &library_m3u(entries))
    }

    /// Store `checks` for the channel, oldest first, one minute apart and ending one minute
    /// ago, through the same code path as a scan (history rule, counters, pruning).
    pub fn record_history(&self, channel_id: &str, checks: &[Check]) {
        let n = checks.len() as i64;
        // One batch per check, so each sees the history the previous one wrote.
        for (i, check) in checks.iter().enumerate() {
            let result = CheckResult {
                channel_ids: vec![channel_id.to_owned()],
                outcome: check.outcome(),
                checked_at: minutes_ago(n - i as i64),
            };
            self.sql(|c| record_results(c, &[result]).unwrap());
        }
    }

    /// Store one check for the channel named `name` (first match).
    pub fn mark(&self, name: &str, check: Check) {
        let id = self.id_of(name);
        self.record_history(&id, &[check]);
    }

    /// 008: record that the channel named `name` was played `minutes` ago, as Recently Played
    /// stores it (keyed by its stream).
    pub fn played(&self, name: &str, minutes: i64) {
        let id = self.id_of(name);
        self.sql(|c| {
            let key: String = c
                .query_row(
                    "SELECT stream_key FROM channels WHERE id = ?1",
                    [&id],
                    |r| r.get(0),
                )
                .unwrap();
            streamshelf_lib::db::history::record(c, &key, name, &minutes_ago(minutes)).unwrap();
        });
    }

    /// 008: one source with channels in each Home genre and health state:
    ///
    /// | Channel | Genre | Health |
    /// |---|---|---|
    /// | News Working, News Unstable, News Broken, News Unchecked | News | Working, Unstable, Not working, Not checked yet |
    /// | Movies Working, Sports Working, Kids Working | Movies, Sports, Kids | Working |
    /// | Music Unstable | Music | Unstable |
    /// | General Working | General | Working |
    pub fn genre_library(&self) -> SourceSummary {
        let rows = [
            ("News Working", "News", Some(Check::Ok)),
            ("News Unstable", "News", Some(Check::Slow)),
            ("News Broken", "News", Some(Check::Fail)),
            ("News Unchecked", "News", None),
            ("Movies Working", "Movies", Some(Check::Ok)),
            ("Sports Working", "Sports", Some(Check::Ok)),
            ("Kids Working", "Kids", Some(Check::Ok)),
            ("Music Unstable", "Music", Some(Check::Slow)),
            ("General Working", "General", Some(Check::Ok)),
        ];
        let entries: Vec<Entry> = rows
            .iter()
            .enumerate()
            .map(|(i, (name, group, _))| {
                entry(name, &format!("https://g{i}.example.com/live.m3u8")).group(group)
            })
            .collect();
        let source = self.add_library("genres.m3u", &entries);
        for (name, _, check) in rows {
            if let Some(check) = check {
                self.mark(name, check);
            }
        }
        source
    }

    /// Ids of a source's channels, by name.
    pub fn ids_by_name(&self, source_id: &str) -> HashMap<String, String> {
        self.sql(|c| {
            c.prepare("SELECT name, id FROM channels WHERE source_id = ?1")
                .unwrap()
                .query_map([source_id], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        })
    }

    /// A large library for timing tests: one file source with `n` channels (1 ≤ n) named
    /// "Channel 00000 News" and so on, with countries, languages and genres cycling
    /// through fixed lists (some missing). Every third channel is Working with one stored
    /// check, every seventh of the rest Not working, the others Not checked yet.
    ///
    /// The first channel goes through the real import path (which creates the source); the
    /// rest are generated inside SQLite in one transaction without a disk flush, because the
    /// import path takes about 20 s for 50,000 entries in a debug build. The derived Discover
    /// columns are then filled by the same function the v4 migration uses (about 5 s in all).
    pub fn bulk_library(&self, n: usize) -> SourceSummary {
        let source = self.add_library(
            "bulk.m3u",
            &[
                entry("Channel 00000 News", "https://ch00000.invalid/live.m3u8")
                    .country("ES")
                    .lang("Spanish")
                    .group("News"),
            ],
        );
        self.mark("Channel 00000 News", Check::Ok);
        let checked_at = minutes_ago(1);
        let now = streamshelf_lib::db::now();
        self.sql(|c| {
            // A temporary test database: skip the disk flush, which takes seconds here.
            c.pragma_update(None, "synchronous", "OFF").unwrap();
            let tx = c.transaction().unwrap();
            tx.execute(
                "WITH RECURSIVE seq(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM seq WHERE i < ?1 - 1),
                 rows AS (
                     SELECT i, printf('bulk-%05d', i) AS id,
                            printf('Channel %05d ', i)
                                || CASE i % 4 WHEN 0 THEN 'News' WHEN 1 THEN 'Live'
                                              WHEN 2 THEN 'TV' ELSE 'Sport' END AS name,
                            printf('https://ch%05d.invalid/live.m3u8', i) AS url,
                            CASE i % 8 WHEN 0 THEN 'ES' WHEN 1 THEN 'MX' WHEN 2 THEN 'FR'
                                       WHEN 3 THEN 'DE' WHEN 4 THEN 'US' WHEN 5 THEN 'GB'
                                       WHEN 6 THEN 'AR' END AS code,
                            CASE WHEN i % 3 = 0 THEN 'healthy'
                                 WHEN i % 7 = 0 THEN 'unavailable' ELSE 'unknown' END AS status
                     FROM seq)
                 INSERT INTO channels (id, name, original_name, stream_url, stream_key,
                     country_code, country_name, source_id, health_status, last_checked_at,
                     failure_kind, created_at, updated_at)
                 SELECT id, name, name, url, url, code,
                        CASE code WHEN 'ES' THEN 'Spain' WHEN 'MX' THEN 'Mexico'
                                  WHEN 'FR' THEN 'France' WHEN 'DE' THEN 'Germany'
                                  WHEN 'US' THEN 'United States' WHEN 'GB' THEN 'United Kingdom'
                                  WHEN 'AR' THEN 'Argentina' END,
                        ?2, status, CASE WHEN status <> 'unknown' THEN ?3 END,
                        CASE WHEN status = 'unavailable' THEN 'confirmed' END, ?4, ?4
                 FROM rows",
                rusqlite::params![n as i64, source.id, checked_at, now],
            )
            .unwrap();
            tx.execute_batch(
                "INSERT INTO channel_languages (channel_id, language)
                     SELECT id, CASE CAST(substr(id, 6) AS INTEGER) % 5
                                    WHEN 0 THEN 'es' WHEN 1 THEN 'fr' WHEN 2 THEN 'de'
                                    WHEN 3 THEN 'en' END AS l
                     FROM channels WHERE id LIKE 'bulk-%' AND l IS NOT NULL;
                 INSERT INTO channel_genres (channel_id, genre)
                     SELECT id, CASE CAST(substr(id, 6) AS INTEGER) % 6
                                    WHEN 0 THEN 'news' WHEN 1 THEN 'sports' WHEN 2 THEN 'movies'
                                    WHEN 3 THEN 'kids' WHEN 4 THEN 'music' END AS g
                     FROM channels WHERE id LIKE 'bulk-%' AND g IS NOT NULL;",
            )
            .unwrap();
            tx.execute(
                "INSERT INTO health_checks (channel_id, checked_at, status, failure_kind)
                 SELECT id, last_checked_at, health_status, failure_kind
                 FROM channels WHERE id LIKE 'bulk-%' AND health_status <> 'unknown'",
                [],
            )
            .unwrap();
            // The derived Discover columns the import path would have written (004 T012).
            streamshelf_lib::db::channels::refresh_discovery_columns(&tx).unwrap();
            tx.execute(
                "UPDATE channels SET recent_ok = (health_status = 'healthy'),
                     recent_total = (health_status <> 'unknown')
                 WHERE id LIKE 'bulk-%'",
                [],
            )
            .unwrap();
            tx.commit().unwrap();
            c.pragma_update(None, "synchronous", "FULL").unwrap();
        });
        source
    }
}

impl Env {
    /// A playlist of `n` entries written straight to the database (006 timing tests): even
    /// positions are bulk channels `bulk-00001`, … from [`Env::bulk_library`] (connected), odd
    /// ones are streams no source lists. Needs a bulk library of at least `n / 2` channels.
    pub fn big_playlist(&self, name: &str, n: usize) -> PlaylistSummary {
        let playlist = self.state.create_playlist(name, None).unwrap();
        let now = streamshelf_lib::db::now();
        self.sql(|c| {
            c.execute(
                "UPDATE channels SET is_primary = 1 WHERE id LIKE 'bulk-%'",
                [],
            )
            .unwrap();
            let tx = c.transaction().unwrap();
            {
                let mut insert = tx
                    .prepare(
                        "INSERT INTO playlist_entries (playlist_id, stream_key, entry_id, position,
                             name, stream_url, logo_url, country_code, languages, genres,
                             source_name, channel_id, added_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?2, NULL, 'FR', '[\"fr\"]', '[\"news\"]',
                                 'Old list', ?6, ?7)",
                    )
                    .unwrap();
                for i in 0..n {
                    let (key, name, channel) = if i % 2 == 0 {
                        let k = i / 2 + 1;
                        (
                            format!("https://ch{k:05}.invalid/live.m3u8"),
                            format!("Saved {k:05}"),
                            Some(format!("bulk-{k:05}")),
                        )
                    } else {
                        (
                            format!("https://gone{i:05}.invalid/live.m3u8"),
                            format!("Gone {i:05}"),
                            None,
                        )
                    };
                    insert
                        .execute(rusqlite::params![
                            playlist.id,
                            key,
                            streamshelf_lib::portability::entry_id(&key),
                            i as i64,
                            name,
                            channel,
                            now
                        ])
                        .unwrap();
                }
            }
            tx.commit().unwrap();
        });
        self.state.get_playlist(&playlist.id).unwrap()
    }
}

// ---------------------------------------------------------------------------------------
// Playback (005 T003): an HLS chain and a range-capable MP4 on the local mock server.
// ---------------------------------------------------------------------------------------

/// Bytes the HLS chain serves, so tests can compare gateway bodies with upstream ones.
pub struct HlsChain {
    /// Address of the master playlist (the channel address), on `a.test`.
    pub master_url: String,
    pub master: String,
    /// Low variant: relative URI, MPEG-TS segments, AES-128 key on `b.test`.
    pub low: String,
    /// High variant: absolute URI on `b.test`, fMP4 segments with an `EXT-X-MAP`.
    pub high: String,
    pub key: Vec<u8>,
    pub init: Vec<u8>,
    pub ts_segment: Vec<u8>,
    pub mp4_segment: Vec<u8>,
}

/// Mounts a master → two media playlists → segments chain. It exercises relative paths,
/// `../` paths, absolute addresses on another host, query strings, `EXT-X-KEY`,
/// `EXT-X-MAP` and `#EXT-X-MEDIA` renditions.
pub async fn serve_hls_chain(server: &MockServer) -> HlsChain {
    let port = server.address().port();
    let master = format!(
        "#EXTM3U\n\
         #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"English\",DEFAULT=YES,URI=\"audio/en.m3u8\"\n\
         #EXT-X-STREAM-INF:BANDWIDTH=800000,CODECS=\"avc1.42e01e,mp4a.40.2\",AUDIO=\"aud\"\n\
         low/index.m3u8?token=abc\n\
         #EXT-X-STREAM-INF:BANDWIDTH=2500000,CODECS=\"avc1.64001f,mp4a.40.2\",AUDIO=\"aud\"\n\
         http://b.test:{port}/high/index.m3u8\n"
    );
    let low = format!(
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:6\n#EXT-X-MEDIA-SEQUENCE:7\n\
         #EXT-X-KEY:METHOD=AES-128,URI=\"http://b.test:{port}/keys/k1?sig=xyz\",IV=0x00000000000000000000000000000001\n\
         #EXTINF:6.0,\nseg7.ts?token=abc\n#EXTINF:6.0,\n../low/seg8.ts\n"
    );
    let high = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:6\n\
         #EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:6.0,\npart1.m4s\n#EXTINF:6.0,\npart2.m4s\n"
        .to_owned();
    let audio = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6.0,\na1.aac\n".to_owned();
    let key: Vec<u8> = (0u8..16).collect();
    let init = media("fmp4_init.bin");
    let ts_segment = media("ts_two_packets.bin");
    let mut mp4_segment = b"\0\0\0\x10moof\0\0\0\0\0\0\0\0".to_vec();
    mp4_segment.extend_from_slice(&[0x42; 64]);

    let texts = [
        ("/live/master.m3u8", master.clone()),
        ("/live/low/index.m3u8", low.clone()),
        ("/high/index.m3u8", high.clone()),
        ("/live/audio/en.m3u8", audio),
    ];
    for (p, text) in texts {
        serve(server, p, 200, text.into_bytes()).await;
    }
    serve(server, "/keys/k1", 200, key.clone()).await;
    serve(server, "/high/init.mp4", 200, init.clone()).await;
    for p in ["/live/low/seg7.ts", "/live/low/seg8.ts"] {
        serve(server, p, 200, ts_segment.clone()).await;
    }
    for p in ["/high/part1.m4s", "/high/part2.m4s", "/live/audio/a1.aac"] {
        serve(server, p, 200, mp4_segment.clone()).await;
    }
    HlsChain {
        master_url: at(server, "a.test", "/live/master.m3u8"),
        master,
        low,
        high,
        key,
        init,
        ts_segment,
        mp4_segment,
    }
}

/// Answers `Range: bytes=a-b` (and `a-`) requests on a fixed body with `206`, like a
/// static file server; without `Range` it sends the whole body with `200`.
pub struct RangeFile {
    pub body: Arc<Vec<u8>>,
}

impl wiremock::Respond for RangeFile {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
        let total = self.body.len();
        let range = request
            .headers
            .get("range")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("bytes="))
            .and_then(|v| v.split_once('-'))
            .and_then(|(a, b)| {
                let start: usize = a.parse().ok()?;
                let end: usize = if b.is_empty() {
                    total - 1
                } else {
                    b.parse::<usize>().ok()?.min(total - 1)
                };
                (start <= end).then_some((start, end))
            });
        match range {
            Some((start, end)) => ResponseTemplate::new(206)
                .insert_header("accept-ranges", "bytes")
                .insert_header("content-range", format!("bytes {start}-{end}/{total}"))
                .set_body_bytes(self.body[start..=end].to_vec()),
            None => ResponseTemplate::new(200)
                .insert_header("accept-ranges", "bytes")
                .set_body_bytes(self.body.as_ref().clone()),
        }
    }
}

/// A progressive MP4 of `len` bytes (an `ftyp` header, then a counting pattern so any
/// slice can be checked), served with range support at `p`. Returns the body.
pub async fn serve_mp4(server: &MockServer, p: &str, len: usize) -> Arc<Vec<u8>> {
    let mut body = media("fmp4_init.bin");
    body.truncate(len);
    let mut i = body.len();
    while body.len() < len {
        body.push((i % 251) as u8);
        i += 1;
    }
    let body = Arc::new(body);
    Mock::given(method("GET"))
        .and(path(p))
        .respond_with(RangeFile { body: body.clone() })
        .mount(server)
        .await;
    body
}

// ---------------------------------------------------------------------------------------------
// 007 data-folder helpers (tasks T003): stores at a chosen version, damaged files, log folders.

/// `n` migrations that change nothing but the version, for simulating future upgrades.
pub fn noop_migrations(n: usize) -> Vec<rusqlite_migration::M<'static>> {
    (0..n)
        .map(|i| {
            let sql: &'static str = Box::leak(
                format!("CREATE TABLE test_noop_{i} (x INTEGER) STRICT;").into_boxed_str(),
            );
            rusqlite_migration::M::up(sql)
        })
        .collect()
}

/// A temp data folder holding `streamshelf.db` at the supported version plus `extra` no-op
/// migrations, with one setting row so a copy can be told apart from an empty store.
pub fn data_dir_at(extra: usize) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(streamshelf_lib::db::DB_FILE_NAME);
    let opened = streamshelf_lib::db::open_verified_with(&path, noop_migrations(extra)).unwrap();
    opened
        .conn
        .execute(
            "INSERT INTO settings (key, value, updated_at) VALUES ('test_marker', '1', '2026-12-07')",
            [],
        )
        .unwrap();
    streamshelf_lib::db::close(opened.conn);
    (dir, path)
}

/// Replace the file at `path` with one that has a SQLite header and nothing readable after it.
pub fn write_damaged_db(path: &Path) {
    let mut bytes = b"SQLite format 3\0".to_vec();
    bytes.extend(std::iter::repeat_n(0xA5u8, 8192));
    std::fs::write(path, bytes).unwrap();
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

/// Set `PRAGMA user_version` of the store at `path`.
pub fn set_user_version(path: &Path, version: i64) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.pragma_update(None, "user_version", version).unwrap();
}

/// The `PRAGMA user_version` of the store at `path`, opened read-only.
pub fn user_version(path: &Path) -> i64 {
    let conn =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap()
}

/// A temp log folder with the given files, oldest first, each holding its lines.
pub fn log_dir_with(files: &[(&str, &[&str])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, lines) in files {
        let mut text = lines.join("\n");
        text.push('\n');
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

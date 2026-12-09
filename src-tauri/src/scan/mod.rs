//! The scan engine (research.md R6). Tauri-free: progress goes through [`ScanReporter`],
//! which the command layer implements with Tauri events and tests implement in memory.
//!
//! - One scan at a time; a second start returns the running scan's status.
//! - Stop cancels in-flight requests through a `CancellationToken`.
//! - Concurrency is bounded globally (Maximum concurrent checks) and per host (the shared
//!   host gates).
//! - "Checking" exists only in memory and in events; it is never stored.

mod run;
mod writer;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use rusqlite::Connection;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::db::{self, channels, health, scans};
use crate::discovery::stream_url;
use crate::errors::AppError;
use crate::models::channel::ChannelDetail;
use crate::models::scan::{
    ChannelHealthUpdate, NOTICE_NOTHING_DUE, ScanState, ScanStatus, ScanTrigger,
};
use crate::net::Net;
use crate::state::{Db, ImportLock};
use crate::validation::{CheckContext, RETRY_DELAY, check_stream};

/// Receives scan progress. Implementations must not block.
pub trait ScanReporter: Send + Sync + 'static {
    /// A `scan-status` snapshot.
    fn status(&self, status: &ScanStatus);
    /// A `channel-health-updated` batch (at most 200 updates).
    fn health(&self, updates: &[ChannelHealthUpdate]);
}

/// A reporter that drops everything.
pub struct NoopReporter;

impl ScanReporter for NoopReporter {
    fn status(&self, _: &ScanStatus) {}
    fn health(&self, _: &[ChannelHealthUpdate]) {}
}

/// The wall clock a scan uses to notice a suspend (007 research.md R6): system time, plus an
/// offset that tests can advance. Unlike the monotonic clock, system time always moves on
/// while the machine sleeps.
#[derive(Debug, Clone, Default)]
pub struct WallClock(Option<Arc<AtomicU64>>);

impl WallClock {
    /// A clock tests can move forward with [`WallClock::advance`].
    pub fn adjustable() -> Self {
        Self(Some(Arc::new(AtomicU64::new(0))))
    }

    /// Move the clock forward, as a sleep would. Does nothing on the system clock.
    pub fn advance(&self, by: Duration) {
        if let Some(offset) = &self.0 {
            let ms = u64::try_from(by.as_millis()).unwrap_or(u64::MAX);
            offset.fetch_add(ms, Ordering::SeqCst);
        }
    }

    pub fn now(&self) -> SystemTime {
        let offset = self.0.as_ref().map_or(0, |o| o.load(Ordering::SeqCst));
        SystemTime::now() + Duration::from_millis(offset)
    }

    /// Time since `start` by this clock; zero if the clock went back.
    pub fn since(&self, start: SystemTime) -> Duration {
        self.now().duration_since(start).unwrap_or_default()
    }
}

impl PartialEq for WallClock {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for WallClock {}

/// A check that took this much longer than its timeout by the wall clock spanned a suspend
/// (007 research.md R6).
pub const SUSPEND_MARGIN: Duration = Duration::from_secs(30);
/// Network failures in a row must come from at least this many hosts to suggest an outage.
pub const STREAK_HOSTS: usize = 3;

/// Timing knobs. Production uses [`ScanTuning::default`]; tests shorten the retry delay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanTuning {
    pub retry_delay: Duration,
    /// `scan-status` progress events while running (FR-018).
    pub progress_every: Duration,
    /// Writer batch size and flush interval (research.md R6).
    pub batch_size: usize,
    pub flush_every: Duration,
    /// "checking" markers are sent at most this often (contracts/events.md).
    pub markers_every: Duration,
    /// Results held by the offline guard: min(this, total).
    pub offline_guard: usize,
    /// 007: network failures in a row, on [`STREAK_HOSTS`] or more hosts, that pause the scan
    /// for an offline check (research.md R6).
    pub offline_streak: usize,
    /// 007: the clock used to notice a suspend.
    pub wall_clock: WallClock,
}

impl Default for ScanTuning {
    fn default() -> Self {
        Self {
            retry_delay: RETRY_DELAY,
            progress_every: Duration::from_secs(1),
            batch_size: 100,
            flush_every: Duration::from_millis(500),
            markers_every: Duration::from_millis(250),
            offline_guard: 20,
            offline_streak: 20,
            wall_clock: WallClock::default(),
        }
    }
}

pub(crate) struct Inner {
    pub(crate) db: Db,
    pub(crate) net: Option<Arc<Net>>,
    pub(crate) imports: ImportLock,
    pub(crate) tuning: ScanTuning,
    pub(crate) status: Mutex<ScanStatus>,
    cancel: Mutex<Option<CancellationToken>>,
    startup_requested: AtomicBool,
    idle: watch::Sender<bool>,
}

impl Inner {
    pub(crate) fn snapshot(&self) -> ScanStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(crate) fn update_status(&self, f: impl FnOnce(&mut ScanStatus)) -> ScanStatus {
        let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut status);
        status.clone()
    }

    /// Called by the run when it has fully ended.
    pub(crate) fn finished(&self) {
        *self.cancel.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.idle.send_replace(true);
    }
}

/// Run a database call off the async workers.
pub(crate) async fn db_call<T, F>(db: &Db, f: F) -> Result<T, AppError>
where
    T: Send + 'static,
    F: FnOnce(&mut Connection) -> Result<T, AppError> + Send + 'static,
{
    let db = db.clone();
    tokio::task::spawn_blocking(move || db.with(f))
        .await
        .map_err(AppError::internal)?
}

pub struct ScanManager {
    inner: Arc<Inner>,
}

impl ScanManager {
    pub fn new(db: Db, net: Option<Arc<Net>>, imports: ImportLock, tuning: ScanTuning) -> Self {
        let last_scan = db.with(|c| scans::last_finished(c)).ok().flatten();
        Self {
            inner: Arc::new(Inner {
                db,
                net,
                imports,
                tuning,
                status: Mutex::new(ScanStatus::idle(last_scan)),
                cancel: Mutex::new(None),
                startup_requested: AtomicBool::new(false),
                idle: watch::Sender::new(true),
            }),
        }
    }

    /// The current snapshot (`get_scan_status`).
    pub fn status(&self) -> ScanStatus {
        self.inner.snapshot()
    }

    /// Sources were added, updated, refreshed, turned on or off, or removed: "All channels
    /// were checked recently." described the last check and may no longer hold, so it is
    /// cleared. Other notices, the summary of the last check and a running check are kept.
    pub fn sources_changed(&self) {
        self.inner.update_status(|s| {
            if s.state == ScanState::Idle && s.notice.as_deref() == Some(NOTICE_NOTHING_DUE) {
                s.notice = None;
            }
        });
    }

    /// Start a scan (contracts/commands.md `start_scan`). Must be called inside a tokio
    /// runtime. Returns the new or current status; starts nothing when a scan runs, when a
    /// startup scan was already requested in this process, or when Scan on startup is off.
    pub fn start(
        &self,
        trigger: ScanTrigger,
        force: bool,
        reporter: Arc<dyn ScanReporter>,
    ) -> Result<ScanStatus, AppError> {
        let mut slot = self.inner.cancel.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return Ok(self.status());
        }
        if trigger == ScanTrigger::Startup
            && self.inner.startup_requested.swap(true, Ordering::AcqRel)
        {
            return Ok(self.status());
        }
        let settings = self.inner.db.with(|c| db::settings::load(c))?;
        if trigger == ScanTrigger::Startup && !settings.scan_on_startup {
            log::info!("startup scan skipped: Scan on startup is off");
            return Ok(self.status());
        }
        let net = self
            .inner
            .net
            .clone()
            .ok_or_else(|| AppError::internal("network client unavailable"))?;
        let token = CancellationToken::new();
        *slot = Some(token.clone());
        drop(slot);

        let started_at = db::now();
        let status = self.inner.update_status(|s| {
            *s = ScanStatus {
                state: ScanState::Running,
                trigger: Some(trigger),
                started_at: Some(started_at.clone()),
                ..ScanStatus::idle(s.last_scan.clone())
            };
        });
        self.inner.idle.send_replace(false);
        reporter.status(&status);
        tokio::spawn(run::run(run::RunArgs {
            inner: Arc::clone(&self.inner),
            net,
            token,
            trigger,
            force,
            settings,
            started_at,
            reporter,
        }));
        Ok(status)
    }

    /// Request a stop (contracts/commands.md `cancel_scan`).
    pub fn cancel(&self, reporter: &dyn ScanReporter) -> ScanStatus {
        let slot = self.inner.cancel.lock().unwrap_or_else(|e| e.into_inner());
        let Some(token) = slot.as_ref() else {
            return self.status();
        };
        token.cancel();
        let status = self.inner.update_status(|s| {
            if s.state == ScanState::Running {
                s.state = ScanState::Stopping;
            }
        });
        drop(slot);
        log::info!("scan stop requested");
        reporter.status(&status);
        status
    }

    /// Stop without reporting (app exit).
    pub fn cancel_quietly(&self) {
        if let Some(token) = self
            .inner
            .cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            token.cancel();
        }
    }

    pub fn is_running(&self) -> bool {
        !*self.inner.idle.borrow()
    }

    /// Wait until no scan is running.
    pub async fn wait_idle(&self) {
        let mut rx = self.inner.idle.subscribe();
        let _ = rx.wait_for(|idle| *idle).await;
    }

    /// Check one channel now, even during a scan (FR-025, research.md R6): shared client and
    /// host gates, no global semaphore, stored like a scan result.
    pub async fn check_channel(
        &self,
        channel_id: &str,
        reporter: &dyn ScanReporter,
    ) -> Result<ChannelDetail, AppError> {
        let id = channel_id.to_owned();
        let (url, enabled, settings) = db_call(&self.inner.db, move |conn| {
            let found = conn
                .query_row(
                    "SELECT c.stream_url, s.enabled FROM channels c
                     JOIN sources s ON s.id = c.source_id WHERE c.id = ?1",
                    [&id],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0)),
                )
                .map_err(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => AppError::not_found("channel"),
                    other => AppError::from(other),
                })?;
            Ok((found.0, found.1, db::settings::load(conn)?))
        })
        .await?;
        if !enabled {
            return Err(AppError::invalid(
                "This channel's source is turned off. Turn it on to check the channel.",
            ));
        }
        let net = self
            .inner
            .net
            .clone()
            .ok_or_else(|| AppError::internal("network client unavailable"))?;
        let token = CancellationToken::new();
        let ctx = CheckContext {
            net: &net,
            timeout: Duration::from_secs(
                u64::try_from(settings.network_timeout_secs).unwrap_or(10),
            ),
            cancel: &token,
            retry_delay: self.inner.tuning.retry_delay,
        };
        let outcome = check_stream(&url, &ctx)
            .await
            .map_err(|_| AppError::internal("single check cancelled"))?;
        log::debug!(
            "check again: host={} result={:?} reason={} ms={}",
            stream_url::host_of(&url).unwrap_or_default(),
            outcome.status,
            outcome.reason.map_or("none", |r| r.as_db()),
            outcome.duration_ms
        );
        let id = channel_id.to_owned();
        let (updates, detail) = db_call(&self.inner.db, move |conn| {
            let updates = health::record_results(
                conn,
                &[health::CheckResult {
                    channel_ids: vec![id.clone()],
                    outcome,
                    checked_at: db::now(),
                }],
            )?;
            Ok((updates, channels::detail(conn, &id)?))
        })
        .await?;
        if !updates.is_empty() {
            reporter.health(&updates);
        }
        Ok(detail)
    }
}

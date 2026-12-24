//! One scan run: (refresh catalogs) → select due streams → check them → store → report.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior, interval_at};
use tokio_util::sync::CancellationToken;

use super::writer::{OnlineProbe, Writer, WriterMsg, WriterReport, looks_offline};
use super::{Inner, SUSPEND_MARGIN, ScanReporter, db_call};
use crate::db::health::{self, CheckResult};
use crate::db::scans::{self, ScanCounts};
use crate::db::{self};
use crate::discovery::stream_url;
use crate::errors::AppError;
use crate::models::scan::{
    NOTICE_FAILED, NOTICE_NOTHING_DUE, NOTICE_OFFLINE, NOTICE_STOPPED, ScanOutcome, ScanPhase,
    ScanState, ScanStatus, ScanTrigger,
};
use crate::models::settings::Settings;
use crate::net::Net;
use crate::validation::{CheckContext, check_stream};

pub(crate) struct RunArgs {
    pub inner: Arc<Inner>,
    pub net: Arc<Net>,
    pub token: CancellationToken,
    pub trigger: ScanTrigger,
    pub force: bool,
    pub settings: Settings,
    pub started_at: String,
    pub reporter: Arc<dyn ScanReporter>,
}

struct Ended {
    outcome: ScanOutcome,
    counts: ScanCounts,
    notice: Option<&'static str>,
}

fn secs(v: i32, fallback: u64) -> Duration {
    Duration::from_secs(u64::try_from(v).unwrap_or(fallback))
}

/// Emit `scan-status` once per second while the scan runs (FR-018).
fn spawn_progress(
    inner: Arc<Inner>,
    reporter: Arc<dyn ScanReporter>,
    done: CancellationToken,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let every = inner.tuning.progress_every;
        let mut tick = interval_at(Instant::now() + every, every);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                () = done.cancelled() => break,
                _ = tick.tick() => {
                    let status = inner.snapshot();
                    if status.state == ScanState::Running {
                        reporter.status(&status);
                    }
                }
            }
        }
    })
}

/// Recently Working streams re-checked when every sample check fails to connect (FR-017).
const PROBES: usize = 3;

/// The writer's check that the connection really is gone: re-check up to `PROBES` streams that
/// were Working most recently (outside the sample). Any answer other than a connection or
/// name-lookup failure means the connection works. With none to ask, the sample alone decides.
/// Probe results are not stored.
///
/// 007 research.md R6: the streams are looked up each time the probe runs, so a probe in the
/// middle of a scan can use channels this scan has just found Working.
fn online_probe(a: &RunArgs, sample: &[health::Candidate]) -> OnlineProbe {
    let exclude: Arc<std::collections::HashSet<String>> =
        Arc::new(sample.iter().map(|c| c.stream_key.clone()).collect());
    let db = a.inner.db.clone();
    let net = Arc::clone(&a.net);
    let token = a.token.clone();
    let timeout = secs(a.settings.network_timeout_secs, 10);
    let retry_delay = a.inner.tuning.retry_delay;
    Box::new(move || {
        let exclude = Arc::clone(&exclude);
        let db = db.clone();
        let net = Arc::clone(&net);
        let token = token.clone();
        Box::pin(async move {
            let probes = match db_call(&db, move |conn| {
                health::recent_working(conn, &exclude, PROBES)
            })
            .await
            {
                Ok(probes) => probes,
                Err(err) => {
                    log::error!(
                        "reading channels for the offline check failed: {}",
                        err.message
                    );
                    Vec::new()
                }
            };
            let mut set = JoinSet::new();
            for c in probes.iter().cloned() {
                let net = Arc::clone(&net);
                let token = token.clone();
                set.spawn(async move {
                    let ctx = CheckContext {
                        net: &net,
                        timeout,
                        cancel: &token,
                        retry_delay,
                    };
                    check_stream(&c.stream_url, &ctx)
                        .await
                        .is_ok_and(|o| !looks_offline(o.reason))
                });
            }
            let asked = set.len();
            let mut answered = 0usize;
            while let Some(r) = set.join_next().await {
                answered += usize::from(r.unwrap_or(false));
            }
            log::info!("offline check: {answered} of {asked} recently working channel(s) answered");
            answered > 0
        })
    })
}

async fn execute(a: &RunArgs) -> Result<Ended, AppError> {
    let mut counts = ScanCounts::default();

    // Catalogs first, so new channels are checked in this scan (FR-033).
    let (refreshed, failed) = crate::catalog_fetch::refresh_due(
        &a.inner.db,
        &a.net,
        &a.inner.imports,
        &a.settings,
        &a.token,
        || {
            let status = a
                .inner
                .update_status(|s| s.phase = Some(ScanPhase::RefreshingCatalogs));
            a.reporter.status(&status);
        },
    )
    .await;
    counts.catalogs_refreshed = refreshed;
    counts.catalogs_failed = failed;

    // 009: then web guides due for a refresh, in the same phase (research.md R9).
    let (guides_refreshed, guides_failed) =
        crate::guide_fetch::refresh_due(&a.inner.db, &a.net, &a.inner.imports, &a.token, || {
            let status = a
                .inner
                .update_status(|s| s.phase = Some(ScanPhase::RefreshingCatalogs));
            a.reporter.status(&status);
        })
        .await;
    if guides_refreshed + guides_failed > 0 {
        log::info!("guides refreshed={guides_refreshed} failed={guides_failed}");
    }
    if a.token.is_cancelled() {
        return Ok(Ended {
            outcome: ScanOutcome::Stopped,
            counts,
            notice: Some(NOTICE_STOPPED),
        });
    }

    let ttl = chrono::Duration::hours(i64::from(a.settings.cache_ttl_hours));
    let force = a.force;
    let candidates = db_call(&a.inner.db, move |conn| {
        health::load_candidates(conn, force, ttl, chrono::Utc::now())
    })
    .await?;
    let mut candidates = candidates;
    let due = candidates.due.len();
    let guard_size = a.inner.tuning.offline_guard.min(due);
    health::spread_hosts(&mut candidates.due, guard_size);
    let probe = online_probe(a, &candidates.due[..guard_size]);
    let status = a.inner.update_status(|s| {
        s.phase = Some(ScanPhase::Checking);
        s.due = u32::try_from(due).unwrap_or(u32::MAX);
    });
    a.reporter.status(&status);
    log::info!(
        "scan checking {due} of {} stream(s) (force={force})",
        candidates.total_streams
    );
    if due == 0 {
        let nothing_due = !force && candidates.total_streams > 0;
        return Ok(Ended {
            outcome: ScanOutcome::Finished,
            counts,
            notice: nothing_due.then_some(NOTICE_NOTHING_DUE),
        });
    }

    let progress_done = CancellationToken::new();
    let progress = spawn_progress(
        Arc::clone(&a.inner),
        Arc::clone(&a.reporter),
        progress_done.clone(),
    );

    let (tx, rx) = mpsc::channel::<WriterMsg>(256);
    let writer = tokio::spawn(
        Writer {
            inner: Arc::clone(&a.inner),
            reporter: Arc::clone(&a.reporter),
            cancel: a.token.clone(),
            guard_size,
            probe,
        }
        .run(rx),
    );

    let permits = usize::try_from(a.settings.max_concurrent_checks)
        .unwrap_or(1)
        .max(1);
    let semaphore = Arc::new(Semaphore::new(permits));
    let timeout = secs(a.settings.network_timeout_secs, 10);
    let mut tasks = JoinSet::new();
    for (index, candidate) in candidates.due.into_iter().enumerate() {
        let sample = index < guard_size;
        let permit = tokio::select! {
            biased;
            () = a.token.cancelled() => break,
            permit = Arc::clone(&semaphore).acquire_owned() => {
                permit.expect("the scan semaphore is never closed")
            }
        };
        if tx
            .send(WriterMsg::Checking(candidate.channel_ids.clone()))
            .await
            .is_err()
        {
            break;
        }
        let net = Arc::clone(&a.net);
        let token = a.token.clone();
        let tx = tx.clone();
        let retry_delay = a.inner.tuning.retry_delay;
        let clock = a.inner.tuning.wall_clock.clone();
        tasks.spawn(async move {
            let _permit = permit;
            let ctx = CheckContext {
                net: &net,
                timeout,
                cancel: &token,
                retry_delay,
            };
            let host = stream_url::host_of(&candidate.stream_url).unwrap_or_default();
            let wall_start = clock.now();
            let msg = match check_stream(&candidate.stream_url, &ctx).await {
                // 007 research.md R6: far longer than the timeout by the wall clock means the
                // machine slept during the check, so its result says nothing.
                Ok(_) if clock.since(wall_start) > timeout + SUSPEND_MARGIN => {
                    WriterMsg::Suspended {
                        ids: candidate.channel_ids,
                        sample,
                    }
                }
                Ok(outcome) => {
                    log::debug!(
                        "checked host={host} result={:?} reason={} ms={}",
                        outcome.status,
                        outcome.reason.map_or("none", |r| r.as_db()),
                        outcome.duration_ms
                    );
                    WriterMsg::Done {
                        result: CheckResult {
                            channel_ids: candidate.channel_ids,
                            outcome,
                            checked_at: db::now(),
                        },
                        sample,
                        host,
                    }
                }
                Err(_) => WriterMsg::Abandoned {
                    ids: candidate.channel_ids,
                    sample,
                },
            };
            let _ = tx.send(msg).await;
        });
        while tasks.try_join_next().is_some() {}
    }
    while tasks.join_next().await.is_some() {}
    drop(tx);
    let report: WriterReport = writer.await.map_err(AppError::internal)?;
    progress_done.cancel();
    let _ = progress.await;

    let mut ended = Ended {
        outcome: ScanOutcome::Finished,
        counts: ScanCounts {
            catalogs_refreshed: counts.catalogs_refreshed,
            catalogs_failed: counts.catalogs_failed,
            ..report.counts
        },
        notice: None,
    };
    if report.failed {
        ended.outcome = ScanOutcome::Failed;
        ended.notice = Some(NOTICE_FAILED);
    } else if report.offline {
        ended.outcome = ScanOutcome::Offline;
        ended.notice = Some(NOTICE_OFFLINE);
    } else if a.token.is_cancelled() {
        ended.outcome = ScanOutcome::Stopped;
        ended.notice = Some(NOTICE_STOPPED);
    }
    Ok(ended)
}

pub(crate) async fn run(a: RunArgs) {
    let clock = Instant::now();
    log::info!("scan started (trigger={})", a.trigger.as_db());
    let started_at = a.started_at.clone();
    let trigger = a.trigger;
    let scan_id = db_call(&a.inner.db, move |conn| {
        scans::insert_running(conn, trigger, &started_at)
    })
    .await;

    let ended = match scan_id {
        Ok(id) => execute(&a).await.map(|e| (id, e)),
        Err(err) => Err(err),
    };
    let (outcome, counts, notice) = match ended {
        Ok((id, ended)) => {
            let counts = ended.counts;
            let outcome = ended.outcome;
            let stored = db_call(&a.inner.db, move |conn| {
                scans::finish(conn, id, outcome, &counts, &db::now())
            })
            .await;
            if let Err(err) = stored {
                log::error!("recording the scan failed: {}", err.message);
            }
            (ended.outcome, ended.counts, ended.notice)
        }
        Err(err) => {
            log::error!("scan failed: {}", err.message);
            (
                ScanOutcome::Failed,
                ScanCounts::default(),
                Some(NOTICE_FAILED),
            )
        }
    };

    let last_scan = db_call(&a.inner.db, |conn| scans::last_finished(conn))
        .await
        .ok()
        .flatten();
    let status = a.inner.update_status(|s| {
        *s = ScanStatus {
            notice: notice.map(str::to_owned),
            ..ScanStatus::idle(last_scan.or_else(|| s.last_scan.clone()))
        };
    });
    a.inner.finished();
    a.reporter.status(&status);
    log::info!(
        "scan ended (trigger={}, outcome={}, checked={}, working={}, unstable={}, not_working={}, catalogs_refreshed={}, catalogs_failed={}, secs={:.1})",
        a.trigger.as_db(),
        outcome.as_db(),
        counts.checked,
        counts.healthy,
        counts.degraded,
        counts.unavailable,
        counts.catalogs_refreshed,
        counts.catalogs_failed,
        clock.elapsed().as_secs_f64()
    );
}

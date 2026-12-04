//! The single writer task (research.md R6): batches results (100 or 500 ms) into one
//! transaction each, sends `channel-health-updated` only after a commit, throttles
//! "checking" markers, and holds the first results for the offline guard (FR-017).

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use tokio::sync::mpsc;
use tokio::time::{MissedTickBehavior, interval};
use tokio_util::sync::CancellationToken;

use super::{Inner, ScanReporter, db_call};
use crate::db::health::{self, CheckResult};
use crate::db::scans::ScanCounts;
use crate::models::channel::HealthStatus;
use crate::models::health::HealthReason;
use crate::models::scan::{ChannelHealthUpdate, MAX_UPDATES_PER_EVENT};

pub enum WriterMsg {
    /// These channels are being checked now.
    Checking(Vec<String>),
    /// A finished check. `sample`: one of the first checks started, which decide the
    /// offline guard.
    Done { result: CheckResult, sample: bool },
    /// A check that was cancelled: its channels keep their stored health.
    Abandoned { ids: Vec<String>, sample: bool },
}

/// Asked when every sample check failed to connect: `true` if the connection works after all
/// (a recently Working channel answered). See `run.rs`.
pub type OnlineProbe = Box<dyn Fn() -> Pin<Box<dyn Future<Output = bool> + Send>> + Send + Sync>;

#[derive(Debug, Default)]
pub struct WriterReport {
    pub counts: ScanCounts,
    /// The offline guard stopped the scan; nothing was stored.
    pub offline: bool,
    /// A write failed; the scan stopped.
    pub failed: bool,
}

pub struct Writer {
    pub inner: Arc<Inner>,
    pub reporter: Arc<dyn ScanReporter>,
    pub cancel: CancellationToken,
    /// The first checks started that decide the offline guard: min(20, total). Every result
    /// is held until all of them have finished.
    pub guard_size: usize,
    pub probe: OnlineProbe,
}

pub fn looks_offline(reason: Option<HealthReason>) -> bool {
    matches!(
        reason,
        Some(HealthReason::ConnectionFailed | HealthReason::DnsFailed)
    )
}

/// Refused before any request (a blocked or invalid address): no evidence either way.
fn made_no_contact(reason: Option<HealthReason>) -> bool {
    matches!(
        reason,
        Some(HealthReason::BlockedAddress | HealthReason::InvalidAddress)
    )
}

fn send(reporter: &dyn ScanReporter, updates: &[ChannelHealthUpdate]) {
    for chunk in updates.chunks(MAX_UPDATES_PER_EVENT) {
        reporter.health(chunk);
    }
}

impl Writer {
    async fn flush(&self, pending: &mut Vec<CheckResult>, report: &mut WriterReport) {
        if pending.is_empty() || report.failed {
            pending.clear();
            return;
        }
        let batch = std::mem::take(pending);
        let firsts: Vec<String> = batch
            .iter()
            .filter_map(|r| r.channel_ids.first().cloned())
            .collect();
        let updates = match db_call(&self.inner.db, move |conn| {
            health::record_results(conn, &batch)
        })
        .await
        {
            Ok(updates) => updates,
            Err(err) => {
                log::error!("storing check results failed: {}", err.message);
                report.failed = true;
                self.cancel.cancel();
                return;
            }
        };
        // Count each stream once, by the stored result of its first channel still listed.
        let by_id: HashMap<&str, HealthStatus> = updates
            .iter()
            .map(|u| (u.channel_id.as_str(), u.health))
            .collect();
        let c = &mut report.counts;
        for id in &firsts {
            let Some(status) = by_id.get(id.as_str()) else {
                continue;
            };
            c.checked += 1;
            match status {
                HealthStatus::Healthy => c.healthy += 1,
                HealthStatus::Degraded => c.degraded += 1,
                _ => c.unavailable += 1,
            }
        }
        let counts = *c;
        self.inner.update_status(|s| {
            s.checked = counts.checked;
            s.healthy = counts.healthy;
            s.degraded = counts.degraded;
            s.unavailable = counts.unavailable;
        });
        send(self.reporter.as_ref(), &updates);
    }

    pub async fn run(self, mut rx: mpsc::Receiver<WriterMsg>) -> WriterReport {
        let tuning = self.inner.tuning;
        let mut report = WriterReport::default();
        let mut pending: Vec<CheckResult> = Vec::new();
        let mut held: Vec<CheckResult> = Vec::new();
        let mut guard_open = self.guard_size > 0;
        // Sample checks finished; how many failed to connect; how many never used the network.
        let mut sample_done = 0usize;
        let mut sample_offline = 0usize;
        let mut sample_neutral = 0usize;
        let mut in_flight: HashSet<String> = HashSet::new();
        let mut markers: Vec<String> = Vec::new();
        let mut revert: Vec<String> = Vec::new();

        let mut flush_tick = interval(tuning.flush_every);
        flush_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut marker_tick = interval(tuning.markers_every);
        marker_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                msg = rx.recv() => match msg {
                    None => break,
                    Some(WriterMsg::Checking(ids)) => {
                        in_flight.extend(ids.iter().cloned());
                        markers.extend(ids);
                    }
                    Some(WriterMsg::Abandoned { ids, sample }) => {
                        for id in &ids {
                            in_flight.remove(id);
                        }
                        revert.extend(ids);
                        if sample {
                            sample_done += 1;
                        }
                    }
                    Some(WriterMsg::Done { result, sample }) => {
                        for id in &result.channel_ids {
                            in_flight.remove(id);
                        }
                        if report.offline || report.failed {
                            revert.extend(result.channel_ids);
                        } else if guard_open {
                            if sample {
                                sample_done += 1;
                                if looks_offline(result.outcome.reason) {
                                    sample_offline += 1;
                                } else if made_no_contact(result.outcome.reason) {
                                    sample_neutral += 1;
                                }
                            }
                            held.push(result);
                        } else {
                            pending.push(result);
                            if pending.len() >= tuning.batch_size {
                                self.flush(&mut pending, &mut report).await;
                            }
                        }
                    }
                },
                _ = flush_tick.tick() => self.flush(&mut pending, &mut report).await,
                _ = marker_tick.tick() => {
                    let live: Vec<ChannelHealthUpdate> = markers
                        .drain(..)
                        .filter(|id| in_flight.contains(id))
                        .map(|id| ChannelHealthUpdate {
                            channel_id: id,
                            health: HealthStatus::Checking,
                            last_checked_at: None,
                            reason: None,
                            failure_kind: None,
                        })
                        .collect();
                    send(self.reporter.as_ref(), &live);
                }
            }

            // Every sample check has finished: decide the offline guard (FR-017).
            if guard_open && sample_done >= self.guard_size {
                guard_open = false;
                // Checks that never used the network say nothing about the connection.
                let all_failed =
                    sample_offline > 0 && sample_offline + sample_neutral == self.guard_size;
                if all_failed && !(self.probe)().await {
                    if self.cancel.is_cancelled() {
                        // Stopped while confirming: nothing is known, so nothing is stored.
                        revert.extend(held.drain(..).flat_map(|r| r.channel_ids));
                    } else {
                        log::warn!("scan stopped: no internet connection");
                        report.offline = true;
                        self.cancel.cancel();
                        revert.extend(held.drain(..).flat_map(|r| r.channel_ids));
                    }
                } else {
                    if all_failed {
                        log::info!(
                            "offline check: a recently working channel answered; the scan continues"
                        );
                    }
                    pending.append(&mut held);
                }
            }
        }

        // The scan ended before the guard filled (for example, it was stopped): these
        // are real results, so keep them.
        if guard_open && !report.offline {
            pending.append(&mut held);
        }
        self.flush(&mut pending, &mut report).await;

        // Channels shown as "checking" go back to their stored health (FR-015).
        revert.extend(in_flight);
        if !revert.is_empty() {
            match db_call(&self.inner.db, move |conn| {
                health::stored_health(conn, &revert)
            })
            .await
            {
                Ok(updates) => send(self.reporter.as_ref(), &updates),
                Err(err) => log::error!("reading stored health failed: {}", err.message),
            }
        }
        report
    }
}

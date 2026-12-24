//! The single writer task (research.md R6): batches results (100 or 500 ms) into one
//! transaction each, sends `channel-health-updated` only after a commit, throttles
//! "checking" markers, and holds the first results for the offline guard (FR-017).
//!
//! 007 research.md R6 extends the guard to the whole scan: a run of network failures on
//! several hosts, or a check that spanned a suspend, pauses for the same online probe. If the
//! connection is gone the held results are dropped and the scan ends offline.

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use tokio::sync::mpsc;
use tokio::time::{MissedTickBehavior, interval};
use tokio_util::sync::CancellationToken;

use super::{Inner, STREAK_HOSTS, SUSPEND_MARGIN, ScanReporter, db_call};
use crate::db::health::{self, CheckResult};
use crate::db::scans::ScanCounts;
use crate::errors::ErrorCode;
use crate::models::channel::HealthStatus;
use crate::models::health::HealthReason;
use crate::models::scan::{ChannelHealthUpdate, MAX_UPDATES_PER_EVENT};

pub enum WriterMsg {
    /// These channels are being checked now.
    Checking(Vec<String>),
    /// A finished check. `sample`: one of the first checks started, which decide the
    /// offline guard. `host`: the stream's host, for the failure streak.
    Done {
        result: CheckResult,
        sample: bool,
        host: String,
    },
    /// A check that was cancelled: its channels keep their stored health.
    Abandoned { ids: Vec<String>, sample: bool },
    /// 007: a check that spanned a suspend. Its result is dropped (the channels stay due) and
    /// the connection is checked at once.
    Suspended { ids: Vec<String>, sample: bool },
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

/// A failure that a lost connection would also cause (007 research.md R6).
fn network_failure(reason: Option<HealthReason>) -> bool {
    matches!(
        reason,
        Some(HealthReason::ConnectionFailed | HealthReason::DnsFailed | HealthReason::Timeout)
    )
}

/// The latest network failures in a row, held back until they either prove nothing (a
/// success arrives, or they come from too few hosts) or look like an outage.
///
/// After a probe finds the connection working, the window doubles (up to
/// [`STREAK_BACKOFF_MAX`] times its first size) until a check succeeds again, so a long run
/// of dead streams costs a few probes, not one every 20 results (found in M6).
struct Streak<T> {
    held: VecDeque<(T, String)>,
    base: usize,
    size: usize,
}

/// How far the streak window may grow, as a multiple of its first size.
const STREAK_BACKOFF_MAX: usize = 16;

impl<T> Streak<T> {
    fn new(size: usize) -> Self {
        let base = size.max(1);
        Self {
            held: VecDeque::new(),
            base,
            size: base,
        }
    }

    /// The connection worked although the window looked like an outage: ask less often.
    fn back_off(&mut self) {
        self.size = (self.size * 2).min(self.base * STREAK_BACKOFF_MAX);
    }

    /// A check succeeded: the run of failures is over.
    fn reset(&mut self) -> Vec<T> {
        self.size = self.base;
        self.take()
    }

    /// Hold a network failure. When the window is full, the oldest is released: a full window
    /// on too few hosts is ordinary dead streams, not an outage.
    fn push(&mut self, item: T, host: String) -> Option<T> {
        self.held.push_back((item, host));
        (self.held.len() > self.size)
            .then(|| self.held.pop_front().map(|(item, _)| item))
            .flatten()
    }

    /// A full window from at least [`STREAK_HOSTS`] hosts.
    fn looks_like_outage(&self) -> bool {
        self.held.len() >= self.size && self.hosts() >= STREAK_HOSTS
    }

    fn hosts(&self) -> usize {
        self.held
            .iter()
            .map(|(_, h)| h.as_str())
            .collect::<HashSet<_>>()
            .len()
    }

    fn take(&mut self) -> Vec<T> {
        self.held.drain(..).map(|(item, _)| item).collect()
    }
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
            Err(err) if err.code == ErrorCode::DataStoreUnavailable => {
                // The app is closing while a scan runs; the next start marks it stopped.
                log::info!("check results not stored: the data store has closed");
                report.failed = true;
                self.cancel.cancel();
                return;
            }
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
        let tuning = self.inner.tuning.clone();
        let mut report = WriterReport::default();
        let mut pending: Vec<CheckResult> = Vec::new();
        let mut held: Vec<CheckResult> = Vec::new();
        let mut guard_open = self.guard_size > 0;
        let mut streak: Streak<CheckResult> = Streak::new(tuning.offline_streak);
        // A check spanned a suspend, or the streak looks like an outage: probe once the
        // current message is handled.
        let mut probe_now = false;
        // When the last probe ran, by the wall clock. Every check in flight during a sleep
        // ends just after the wake; one probe answers for all of them (found in M6).
        let mut last_probe: Option<std::time::SystemTime> = None;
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
                    Some(WriterMsg::Suspended { ids, sample }) => {
                        for id in &ids {
                            in_flight.remove(id);
                        }
                        revert.extend(ids);
                        if sample {
                            sample_done += 1;
                        }
                        let just_probed = last_probe
                            .is_some_and(|at| tuning.wall_clock.since(at) < SUSPEND_MARGIN);
                        if !report.offline && !report.failed && !just_probed && !probe_now {
                            log::info!("a check spanned a suspend; checking the connection");
                            probe_now = true;
                        }
                    }
                    Some(WriterMsg::Done { result, sample, host }) => {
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
                        } else if network_failure(result.outcome.reason) {
                            if let Some(released) = streak.push(result, host) {
                                pending.push(released);
                            }
                            if streak.looks_like_outage() {
                                log::info!(
                                    "{} network failures in a row on {} hosts; checking the connection",
                                    streak.held.len(),
                                    streak.hosts()
                                );
                                probe_now = true;
                            }
                        } else {
                            pending.extend(streak.reset());
                            pending.push(result);
                        }
                        if pending.len() >= tuning.batch_size {
                            self.flush(&mut pending, &mut report).await;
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
                            // A marker: the frontend keeps the stored label until the result.
                            cannot_play: None,
                        })
                        .collect();
                    send(self.reporter.as_ref(), &live);
                }
            }

            // Every sample check has finished: decide the offline guard (FR-017). A suspend
            // during the sample also asks for the probe (007 research.md R6).
            if guard_open && sample_done >= self.guard_size {
                guard_open = false;
                // Checks that never used the network say nothing about the connection.
                let all_failed =
                    sample_offline > 0 && sample_offline + sample_neutral == self.guard_size;
                let must_probe = all_failed || std::mem::take(&mut probe_now);
                if must_probe {
                    last_probe = Some(tuning.wall_clock.now());
                }
                if must_probe && !(self.probe)().await {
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
            } else if probe_now && !guard_open {
                // 007 research.md R6: mid-scan, the streak or a suspend asks for the probe.
                probe_now = false;
                last_probe = Some(tuning.wall_clock.now());
                if report.offline || report.failed {
                    revert.extend(streak.take().into_iter().flat_map(|r| r.channel_ids));
                } else if (self.probe)().await {
                    log::info!("offline check: the connection works; the scan continues");
                    if streak.looks_like_outage() {
                        streak.back_off();
                    }
                    pending.extend(streak.take());
                } else {
                    if !self.cancel.is_cancelled() {
                        log::warn!("scan stopped: the connection was lost during the scan");
                        report.offline = true;
                        self.cancel.cancel();
                    }
                    // Stopped or offline: nothing is known about these, so nothing is stored.
                    revert.extend(streak.take().into_iter().flat_map(|r| r.channel_ids));
                }
            }
        }

        // The scan ended before the guard filled (for example, it was stopped): these
        // are real results, so keep them.
        if guard_open && !report.offline {
            pending.append(&mut held);
        }
        // Failures still held when the scan ended normally are real results.
        if report.offline {
            revert.extend(streak.take().into_iter().flat_map(|r| r.channel_ids));
        } else {
            pending.extend(streak.take());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(streak: &mut Streak<u32>, hosts: &[&str]) -> Vec<u32> {
        let mut released = Vec::new();
        for (i, host) in hosts.iter().enumerate() {
            released.extend(streak.push(i as u32, (*host).to_owned()));
        }
        released
    }

    #[test]
    fn a_full_streak_on_three_hosts_looks_like_an_outage() {
        let mut streak = Streak::new(4);
        assert!(fill(&mut streak, &["a", "b", "c"]).is_empty());
        assert!(!streak.looks_like_outage(), "not full yet");
        fill(&mut streak, &["a"]);
        assert!(streak.looks_like_outage());
        assert_eq!(streak.take(), [0, 1, 2, 0]);
        assert!(!streak.looks_like_outage());
    }

    #[test]
    fn failures_on_too_few_hosts_are_released_oldest_first() {
        let mut streak = Streak::new(3);
        let released = fill(&mut streak, &["a", "b", "a", "b", "a"]);
        assert_eq!(released, [0, 1], "the window slides");
        assert!(!streak.looks_like_outage(), "only two hosts");
        // A third host in the window makes it an outage candidate.
        assert_eq!(streak.push(9, "c".into()), Some(2));
        assert!(streak.looks_like_outage());
    }

    #[test]
    fn the_window_backs_off_after_a_false_alarm_and_resets_on_success() {
        let mut streak = Streak::new(3);
        for _ in 0..10 {
            streak.back_off();
        }
        assert_eq!(streak.size, 3 * STREAK_BACKOFF_MAX, "capped");
        fill(&mut streak, &["a", "b", "c", "a", "b", "c"]);
        assert!(!streak.looks_like_outage(), "needs the larger window now");
        assert_eq!(streak.reset().len(), 6);
        assert_eq!(streak.size, 3);
        fill(&mut streak, &["a", "b", "c"]);
        assert!(streak.looks_like_outage(), "back to the first size");
    }

    #[test]
    fn only_connection_failures_build_a_streak() {
        for reason in [
            HealthReason::ConnectionFailed,
            HealthReason::DnsFailed,
            HealthReason::Timeout,
        ] {
            assert!(network_failure(Some(reason)), "{reason:?}");
        }
        for reason in [
            HealthReason::NotFound,
            HealthReason::ServerError,
            HealthReason::BlockedAddress,
            HealthReason::NotMedia,
        ] {
            assert!(!network_failure(Some(reason)), "{reason:?}");
        }
        assert!(!network_failure(None));
    }
}

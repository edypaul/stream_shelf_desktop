//! Health results (data-model.md → Channel health fields, HealthCheck; research.md R5, R6).

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, params};

use crate::errors::AppError;
use crate::models::channel::HealthStatus;
use crate::models::health::{CannotPlay, CheckStage, FailureKind, HealthCheckEntry, HealthReason};
use crate::models::scan::ChannelHealthUpdate;
use crate::validation::schedule::{self, ScheduleInput};
use crate::validation::{CheckOutcome, apply_recent_history};

/// History rows kept per channel (data-model.md `HealthCheck` pruning).
pub const KEEP_CHECKS: i64 = 20;
/// History older than this is deleted.
pub const KEEP_DAYS: i64 = 30;

/// One stream to check, and every channel (in enabled sources) that holds it (FR-021).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub stream_key: String,
    /// The address as stored. Never logged or sent to the webview.
    pub stream_url: String,
    pub channel_ids: Vec<String>,
}

/// Candidates to check, in priority order, plus the number of distinct streams in enabled
/// sources (to tell "nothing due" from "nothing at all").
#[derive(Debug, Clone, Default)]
pub struct Candidates {
    pub due: Vec<Candidate>,
    pub total_streams: usize,
}

pub fn schedule_input(
    status: &str,
    last_checked_at: Option<&str>,
    failure_kind: Option<&str>,
    consecutive_failures: i64,
) -> ScheduleInput {
    ScheduleInput {
        status: HealthStatus::parse(status),
        last_checked_at: last_checked_at.and_then(schedule::parse_time),
        failure_kind: failure_kind.and_then(FailureKind::parse),
        consecutive_failures: u32::try_from(consecutive_failures).unwrap_or(0),
    }
}

/// Streams of enabled sources to check: all of them when `force`, otherwise those with at
/// least one due channel (research.md R5). Ordered by the most urgent channel.
pub fn load_candidates(
    conn: &Connection,
    force: bool,
    ttl: Duration,
    now: DateTime<Utc>,
) -> Result<Candidates, AppError> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.stream_key, c.stream_url, c.health_status, c.last_checked_at,
                c.failure_kind, c.consecutive_failures
         FROM channels c JOIN sources s ON s.id = c.source_id
         WHERE s.enabled = 1
         ORDER BY c.id",
    )?;
    type Key = (u8, Option<DateTime<Utc>>);
    let mut groups: HashMap<String, (Candidate, Option<Key>)> = HashMap::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let key: String = row.get(1)?;
        let url: String = row.get(2)?;
        let input = schedule_input(
            &row.get::<_, String>(3)?,
            row.get::<_, Option<String>>(4)?.as_deref(),
            row.get::<_, Option<String>>(5)?.as_deref(),
            row.get(6)?,
        );
        let due = force || schedule::is_due(&input, ttl, now);
        let entry = groups.entry(key.clone()).or_insert_with(|| {
            (
                Candidate {
                    stream_key: key,
                    stream_url: url,
                    channel_ids: Vec::new(),
                },
                None,
            )
        });
        entry.0.channel_ids.push(id);
        if due {
            let k = schedule::order_key(&input);
            entry.1 = Some(entry.1.map_or(k, |old: Key| old.min(k)));
        }
    }
    let total_streams = groups.len();
    let mut due: Vec<(Key, Candidate)> = groups
        .into_values()
        .filter_map(|(c, key)| key.map(|k| (k, c)))
        .collect();
    due.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.stream_key.cmp(&b.1.stream_key))
    });
    Ok(Candidates {
        due: due.into_iter().map(|(_, c)| c).collect(),
        total_streams,
    })
}

/// Reorder `due` so its first `n` entries use as many different hosts as possible, keeping the
/// order otherwise (FR-017). Then one dead server cannot fill the whole offline-guard sample.
pub fn spread_hosts(due: &mut Vec<Candidate>, n: usize) {
    let mut seen = std::collections::HashSet::new();
    let mut first = Vec::with_capacity(n);
    let mut rest = Vec::with_capacity(due.len());
    for c in due.drain(..) {
        let host = crate::discovery::stream_url::host_of(&c.stream_url).unwrap_or_default();
        if first.len() < n && seen.insert(host) {
            first.push(c);
        } else {
            rest.push(c);
        }
    }
    // Fewer hosts than `n`: the sample is topped up in the original order.
    first.append(&mut rest);
    *due = first;
}

/// Up to `limit` streams of enabled sources that were Working, most recent first, other than
/// `exclude` (stream keys). Used to confirm an apparent loss of connection (FR-017).
pub fn recent_working(
    conn: &Connection,
    exclude: &std::collections::HashSet<String>,
    limit: usize,
) -> Result<Vec<Candidate>, AppError> {
    let mut stmt = conn.prepare(
        "SELECT c.stream_key, c.stream_url
         FROM channels c JOIN sources s ON s.id = c.source_id
         WHERE s.enabled = 1 AND c.health_status = 'healthy'
         ORDER BY c.last_checked_at DESC, c.stream_key",
    )?;
    let mut rows = stmt.query([])?;
    let mut keys = std::collections::HashSet::new();
    let mut out = Vec::new();
    while out.len() < limit {
        let Some(row) = rows.next()? else { break };
        let key: String = row.get(0)?;
        if exclude.contains(&key) || !keys.insert(key.clone()) {
            continue;
        }
        out.push(Candidate {
            stream_key: key,
            stream_url: row.get(1)?,
            channel_ids: Vec::new(),
        });
    }
    Ok(out)
}

/// One finished check, to be written to every channel that holds the stream.
#[derive(Debug, Clone)]
pub struct CheckResult {
    pub channel_ids: Vec<String>,
    pub outcome: CheckOutcome,
    pub checked_at: String,
}

/// Write a batch of results in ONE transaction (research.md R6). For each channel:
/// apply the Unstable history rule, update the health fields (only while its source is
/// enabled, FR-020), insert a history row, and prune history. Returns the updates that
/// were stored, for `channel-health-updated`.
pub fn record_results(
    conn: &mut Connection,
    batch: &[CheckResult],
) -> Result<Vec<ChannelHealthUpdate>, AppError> {
    let tx = conn.transaction()?;
    let mut updates = Vec::new();
    {
        let mut previous = tx.prepare_cached(
            "SELECT failure_kind FROM health_checks WHERE channel_id = ?1
             ORDER BY checked_at DESC, id DESC LIMIT 2",
        )?;
        // data-model.md Channel.healthStatus, Channel.lastCheckedAt, Channel.healthReason
        // (`last_error`), Channel.failureKind, Channel.consecutiveFailures.
        let mut update = tx.prepare_cached(
            "UPDATE channels SET health_status = ?2, last_checked_at = ?3, last_error = ?4,
                 failure_kind = ?5, cannot_play = ?6,
                 consecutive_failures = CASE WHEN ?2 = 'unavailable'
                                             THEN consecutive_failures + 1 ELSE 0 END
             WHERE id = ?1 AND source_id IN (SELECT id FROM sources WHERE enabled = 1)",
        )?;
        // data-model.md HealthCheck.channelId (cascade delete), .checkedAt, .status, .stage,
        // .reason (`error`), .failureKind, .durationMs.
        let mut insert = tx.prepare_cached(
            "INSERT INTO health_checks (channel_id, checked_at, status, stage, error,
                                        failure_kind, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        let mut prune_count = tx.prepare_cached(
            "DELETE FROM health_checks WHERE channel_id = ?1 AND id NOT IN
                 (SELECT id FROM health_checks WHERE channel_id = ?1
                  ORDER BY checked_at DESC, id DESC LIMIT ?2)",
        )?;
        let mut prune_age = tx.prepare_cached(
            "DELETE FROM health_checks WHERE channel_id = ?1 AND checked_at < ?2",
        )?;
        // 004 data-model.md `Channel.recentOk` and `Channel.recentTotal`: the kept history,
        // counted after pruning.
        let mut count = tx.prepare_cached(
            "UPDATE channels SET
                 recent_ok = (SELECT count(*) FROM health_checks
                              WHERE channel_id = ?1 AND status IN ('healthy', 'degraded')),
                 recent_total = (SELECT count(*) FROM health_checks WHERE channel_id = ?1)
             WHERE id = ?1",
        )?;
        let cutoff = (Utc::now() - Duration::days(KEEP_DAYS))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

        for result in batch {
            for id in &result.channel_ids {
                let history: Vec<Option<FailureKind>> = previous
                    .query_map([id], |r| r.get::<_, Option<String>>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?
                    .into_iter()
                    .map(|k| k.as_deref().and_then(FailureKind::parse))
                    .collect();
                let mut outcome = result.outcome.clone();
                apply_recent_history(&mut outcome, &history);
                let status = status_db(outcome.status);
                let reason = outcome.reason.map(HealthReason::as_db);
                let kind = outcome.failure_kind.map(FailureKind::as_db);
                // 010 data-model.md `channels.cannot_play`: the code on a pass, NULL on a fail.
                let cannot_play = if outcome.status == HealthStatus::Unavailable {
                    None
                } else {
                    outcome.cannot_play
                };
                let changed = update.execute(params![
                    id,
                    status,
                    result.checked_at,
                    reason,
                    kind,
                    cannot_play.map(CannotPlay::as_db)
                ])?;
                if changed == 0 {
                    continue; // removed, or its source was turned off
                }
                insert.execute(params![
                    id,
                    result.checked_at,
                    status,
                    outcome.stage.map(CheckStage::as_db),
                    reason,
                    kind,
                    outcome.duration_ms
                ])?;
                prune_count.execute(params![id, KEEP_CHECKS])?;
                prune_age.execute(params![id, cutoff])?;
                count.execute([id])?;
                updates.push(ChannelHealthUpdate {
                    channel_id: id.clone(),
                    health: outcome.status,
                    last_checked_at: Some(result.checked_at.clone()),
                    reason: outcome.reason,
                    failure_kind: outcome.failure_kind,
                    cannot_play,
                });
            }
        }
    }
    tx.commit()?;
    Ok(updates)
}

fn status_db(status: HealthStatus) -> &'static str {
    match status {
        HealthStatus::Healthy => "healthy",
        HealthStatus::Degraded => "degraded",
        HealthStatus::Unavailable => "unavailable",
        // Never stored (research.md R6); a check always ends in one of the above.
        HealthStatus::Unknown | HealthStatus::Checking => "unknown",
    }
}

/// The newest `n` checks of a channel, newest first.
pub fn recent_checks(
    conn: &Connection,
    channel_id: &str,
    n: u32,
) -> Result<Vec<HealthCheckEntry>, AppError> {
    let mut stmt = conn.prepare_cached(
        "SELECT checked_at, status, stage, error, failure_kind, duration_ms
         FROM health_checks WHERE channel_id = ?1
         ORDER BY checked_at DESC, id DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![channel_id, n], |r| {
        Ok(HealthCheckEntry {
            checked_at: r.get(0)?,
            status: HealthStatus::parse(&r.get::<_, String>(1)?),
            stage: r
                .get::<_, Option<String>>(2)?
                .as_deref()
                .and_then(CheckStage::parse),
            reason: r
                .get::<_, Option<String>>(3)?
                .as_deref()
                .and_then(HealthReason::parse),
            failure_kind: r
                .get::<_, Option<String>>(4)?
                .as_deref()
                .and_then(FailureKind::parse),
            duration_ms: u32::try_from(r.get::<_, Option<i64>>(5)?.unwrap_or(0)).unwrap_or(0),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// The stored health of these channels (to replace "checking" markers after a stop).
/// Channels that no longer exist, or whose source is off, are left out.
pub fn stored_health(
    conn: &Connection,
    ids: &[String],
) -> Result<Vec<ChannelHealthUpdate>, AppError> {
    let mut stmt = conn.prepare_cached(
        "SELECT c.health_status, c.last_checked_at, c.last_error, c.failure_kind, c.cannot_play
         FROM channels c JOIN sources s ON s.id = c.source_id
         WHERE c.id = ?1 AND s.enabled = 1",
    )?;
    let mut out = Vec::new();
    for id in ids {
        let mut rows = stmt.query([id])?;
        if let Some(r) = rows.next()? {
            out.push(ChannelHealthUpdate {
                channel_id: id.clone(),
                health: HealthStatus::parse(&r.get::<_, String>(0)?),
                last_checked_at: r.get(1)?,
                reason: r
                    .get::<_, Option<String>>(2)?
                    .as_deref()
                    .and_then(HealthReason::parse),
                failure_kind: r
                    .get::<_, Option<String>>(3)?
                    .as_deref()
                    .and_then(FailureKind::parse),
                cannot_play: CannotPlay::from_db(r.get(4)?),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(url: &str) -> Candidate {
        Candidate {
            stream_key: url.to_owned(),
            stream_url: url.to_owned(),
            channel_ids: Vec::new(),
        }
    }

    fn urls(v: &[Candidate]) -> Vec<&str> {
        v.iter().map(|c| c.stream_url.as_str()).collect()
    }

    #[test]
    fn spread_hosts_puts_different_servers_first() {
        let mut due = vec![
            c("http://dead.example/1"),
            c("http://dead.example/2"),
            c("http://dead.example/3"),
            c("http://b.example/1"),
            c("http://c.example/1"),
            c("http://b.example/2"),
        ];
        spread_hosts(&mut due, 3);
        assert_eq!(
            urls(&due),
            [
                "http://dead.example/1",
                "http://b.example/1",
                "http://c.example/1",
                "http://dead.example/2",
                "http://dead.example/3",
                "http://b.example/2",
            ]
        );
    }

    #[test]
    fn spread_hosts_keeps_order_when_hosts_run_out() {
        let mut due = vec![
            c("http://a.example/1"),
            c("http://a.example/2"),
            c("http://b.example/1"),
        ];
        spread_hosts(&mut due, 3);
        assert_eq!(
            urls(&due),
            [
                "http://a.example/1",
                "http://b.example/1",
                "http://a.example/2"
            ]
        );
    }
}

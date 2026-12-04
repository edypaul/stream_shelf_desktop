//! Scan history (data-model.md → Scan). Only the newest 50 rows are kept.

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::errors::AppError;
use crate::models::scan::{ScanOutcome, ScanSummary, ScanTrigger};

/// Rows kept in `scans`.
pub const KEEP_SCANS: i64 = 50;

/// Counts recorded for one scan (data-model.md `Scan.checked` … `Scan.catalogsFailed`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanCounts {
    pub checked: u32,
    pub healthy: u32,
    pub degraded: u32,
    pub unavailable: u32,
    pub catalogs_refreshed: u32,
    pub catalogs_failed: u32,
}

/// Insert a running scan (`Scan.startedAt` set, `Scan.endedAt` NULL). Returns its id.
pub fn insert_running(
    conn: &Connection,
    trigger: ScanTrigger,
    started_at: &str,
) -> Result<i64, AppError> {
    conn.execute(
        "INSERT INTO scans (started_at, ended_at, trigger, outcome) VALUES (?1, NULL, ?2, 'running')",
        params![started_at, trigger.as_db()],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Finish a scan with its outcome and counts (`Scan.endedAt` set), then keep the newest 50.
pub fn finish(
    conn: &Connection,
    id: i64,
    outcome: ScanOutcome,
    counts: &ScanCounts,
    ended_at: &str,
) -> Result<(), AppError> {
    conn.execute(
        "UPDATE scans SET ended_at = ?2, outcome = ?3, checked = ?4, healthy = ?5, degraded = ?6,
             unavailable = ?7, catalogs_refreshed = ?8, catalogs_failed = ?9
         WHERE id = ?1",
        params![
            id,
            ended_at,
            outcome.as_db(),
            counts.checked,
            counts.healthy,
            counts.degraded,
            counts.unavailable,
            counts.catalogs_refreshed,
            counts.catalogs_failed
        ],
    )?;
    conn.execute(
        "DELETE FROM scans WHERE id NOT IN (SELECT id FROM scans ORDER BY id DESC LIMIT ?1)",
        [KEEP_SCANS],
    )?;
    Ok(())
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<ScanSummary> {
    let n = |i: usize| -> rusqlite::Result<u32> {
        Ok(u32::try_from(row.get::<_, i64>(i)?).unwrap_or(0))
    };
    Ok(ScanSummary {
        started_at: row.get(0)?,
        ended_at: row.get(1)?,
        trigger: ScanTrigger::parse(&row.get::<_, String>(2)?),
        outcome: ScanOutcome::parse(&row.get::<_, String>(3)?),
        checked: n(4)?,
        healthy: n(5)?,
        degraded: n(6)?,
        unavailable: n(7)?,
        catalogs_refreshed: n(8)?,
        catalogs_failed: n(9)?,
    })
}

/// The newest finished scan: the "last scan" in the status indicator (FR-027).
pub fn last_finished(conn: &Connection) -> Result<Option<ScanSummary>, AppError> {
    Ok(conn
        .query_row(
            "SELECT started_at, ended_at, trigger, outcome, checked, healthy, degraded,
                    unavailable, catalogs_refreshed, catalogs_failed
             FROM scans WHERE ended_at IS NOT NULL ORDER BY id DESC LIMIT 1",
            [],
            from_row,
        )
        .optional()?)
}

/// A row left `running` when the app closed mid-scan becomes `stopped`.
pub fn mark_interrupted(conn: &Connection) -> Result<usize, AppError> {
    Ok(conn.execute(
        "UPDATE scans SET outcome = 'stopped', ended_at = COALESCE(ended_at, started_at)
         WHERE outcome = 'running'",
        [],
    )?)
}

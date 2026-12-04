//! Source repository (data-model.md → Source; contracts/commands.md).

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::errors::AppError;
use crate::models::import::ImportReport;
use crate::models::source::{SourceFormat, SourceSummary};

/// Longest display name, in characters (data-model.md `Source.displayName`).
pub const MAX_DISPLAY_NAME_CHARS: usize = 80;

const SELECT: &str = "SELECT s.id, s.display_name, s.location, s.enabled, s.created_at,
            s.last_imported_at, s.last_report,
            (SELECT COUNT(*) FROM channels c WHERE c.source_id = s.id)
     FROM sources s";

fn from_row(row: &Row<'_>) -> rusqlite::Result<SourceSummary> {
    let report: Option<String> = row.get(6)?;
    Ok(SourceSummary {
        id: row.get(0)?,
        display_name: row.get(1)?,
        file_name: row.get(2)?,
        format: SourceFormat::UserM3u,
        enabled: row.get::<_, i64>(3)? != 0,
        created_at: row.get(4)?,
        last_imported_at: row.get(5)?,
        // A report that no longer parses is simply not shown.
        last_report: report.and_then(|json| serde_json::from_str::<ImportReport>(&json).ok()),
        channel_count: u32::try_from(row.get::<_, i64>(7)?).unwrap_or(u32::MAX),
    })
}

/// All sources ordered by name, case-insensitively.
pub fn list(conn: &Connection) -> Result<Vec<SourceSummary>, AppError> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} ORDER BY s.display_name COLLATE NOCASE, s.id"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn get(conn: &Connection, id: &str) -> Result<SourceSummary, AppError> {
    conn.query_row(&format!("{SELECT} WHERE s.id = ?1"), [id], from_row)
        .optional()?
        .ok_or_else(|| AppError::not_found("source"))
}

pub fn exists(conn: &Connection, id: &str) -> Result<bool, AppError> {
    Ok(conn
        .query_row("SELECT 1 FROM sources WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some())
}

/// Trim and check 1–80 characters (FR-022; data-model.md `Source.displayName`).
pub fn validate_display_name(raw: &str) -> Result<String, AppError> {
    let name = raw.trim();
    let len = name.chars().count();
    if len == 0 || len > MAX_DISPLAY_NAME_CHARS {
        return Err(AppError::invalid("Source name must be 1–80 characters."));
    }
    Ok(name.to_owned())
}

/// Default name from a file stem, made unique with " (2)", " (3)", …
pub fn unique_default_name(conn: &Connection, stem: &str) -> Result<String, AppError> {
    let mut base: String = stem
        .trim()
        .chars()
        .take(MAX_DISPLAY_NAME_CHARS - 5)
        .collect();
    if base.trim().is_empty() {
        base = "Playlist".to_owned();
    }
    let base = base.trim().to_owned();
    let taken = |name: &str| -> Result<bool, AppError> {
        Ok(conn
            .query_row(
                "SELECT 1 FROM sources WHERE display_name = ?1 COLLATE NOCASE",
                [name],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    };
    if !taken(&base)? {
        return Ok(base);
    }
    for n in 2.. {
        let candidate = format!("{base} ({n})");
        if !taken(&candidate)? {
            return Ok(candidate);
        }
    }
    unreachable!("an unused name always exists")
}

fn touch(
    conn: &Connection,
    id: &str,
    set: &str,
    value: &dyn rusqlite::ToSql,
) -> Result<(), AppError> {
    let now = super::now();
    let changed = conn.execute(
        &format!("UPDATE sources SET {set} = ?1, updated_at = ?2 WHERE id = ?3"),
        params![value, now, id],
    )?;
    if changed == 0 {
        return Err(AppError::not_found("source"));
    }
    Ok(())
}

/// Rename a source (FR-022). Sets a new `Source.updatedAt`.
pub fn rename(conn: &Connection, id: &str, display_name: &str) -> Result<SourceSummary, AppError> {
    let name = validate_display_name(display_name)?;
    touch(conn, id, "display_name", &name)?;
    get(conn, id)
}

/// Switch a source on or off without touching its channels (FR-024).
pub fn set_enabled(conn: &Connection, id: &str, enabled: bool) -> Result<SourceSummary, AppError> {
    touch(conn, id, "enabled", &i64::from(enabled))?;
    get(conn, id)
}

/// Delete the channels, then the source, in one transaction (FR-025). Playlist entries
/// have no foreign key and are kept (FR-026).
pub fn remove(conn: &mut Connection, id: &str) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    if tx
        .query_row("SELECT 1 FROM sources WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_none()
    {
        return Err(AppError::not_found("source"));
    }
    tx.execute("DELETE FROM channels WHERE source_id = ?1", [id])?;
    tx.execute("DELETE FROM sources WHERE id = ?1", [id])?;
    tx.commit()?;
    Ok(())
}

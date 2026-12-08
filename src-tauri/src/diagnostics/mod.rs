//! Diagnostics report (specs/007-release-hardening research.md R7,
//! contracts/diagnostics-report.md). Tauri-free: gathers versions, counts, scans, settings and
//! filtered log lines into plain text the user saves and reads before sending.
//!
//! Only numbers, settings, app-made values and redacted log lines go in: never a name, address
//! or folder from the library.

pub mod redact;
pub mod report;

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::db::{self, backup};
use crate::errors::AppError;
use crate::models::app_status::{AppStatus, DataStoreState};
use crate::models::settings::Settings;

/// Log lines included, newest last.
pub const LOG_LINES: usize = 200;
/// Scan rows included, newest first.
pub const RECENT_SCANS: usize = 5;
/// The active log file (tauri-plugin-log names it after the app); set-aside files are
/// `StreamShelf_<date>[_<n>].log`.
pub const ACTIVE_LOG: &str = "StreamShelf.log";

/// Everything the report shows. `None` sections render as "Not available".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportInput {
    /// ISO time, UTC.
    pub created_at: String,
    pub app_version: String,
    pub schema_version: Option<u32>,
    pub supported_schema_version: u32,
    /// `ready` or `error (<code>)`.
    pub data_store: String,
    pub windows: String,
    pub library: Option<Library>,
    pub backups: Backups,
    pub settings: Option<Settings>,
    pub scans: Option<Vec<ScanLine>>,
    /// Raw lines; [`report::render`] redacts them.
    pub log_lines: Vec<String>,
}

/// Counts from the data store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library {
    pub sources: u32,
    pub sources_on: u32,
    pub file_sources: u32,
    pub web_sources: u32,
    pub channels: u32,
    /// One per stream in turned-on sources: what Discover shows.
    pub shown: u32,
    /// Health of the shown channels.
    pub healthy: u32,
    pub degraded: u32,
    pub unavailable: u32,
    pub unknown: u32,
    pub playlists: u32,
    pub entries: u32,
    /// Entries whose stream is in a turned-on source.
    pub connected: u32,
    pub recent: u32,
}

/// Backups in the data folder's `backups` folder. Read from the files, so they show in an
/// error state too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Backups {
    pub count: usize,
    /// Data version and local time of the newest.
    pub newest: Option<(u32, String)>,
}

/// One row of the scans table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanLine {
    pub started_at: String,
    pub ended_at: Option<String>,
    pub trigger: String,
    /// `None` while the scan runs.
    pub outcome: Option<String>,
    pub checked: u32,
    pub healthy: u32,
    pub degraded: u32,
    pub unavailable: u32,
}

/// Gather the report input. `conn` is `None` when the data store isn't open.
pub fn gather(
    conn: Option<&Connection>,
    status: &AppStatus,
    log_dir: &Path,
    windows: String,
) -> ReportInput {
    let data_store = match &status.data_store {
        DataStoreState::Ready => "ready".to_owned(),
        DataStoreState::Error { code, .. } => {
            let code = serde_json::to_value(code)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| "unknown".to_owned());
            format!("error ({code})")
        }
    };
    let (library, settings, scans) = match conn {
        Some(conn) => (
            from_db("counts", library(conn)),
            from_db("settings", db::settings::load(conn)),
            from_db("scans", recent_scans(conn)),
        ),
        None => (None, None, None),
    };
    ReportInput {
        created_at: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        app_version: status.app_version.clone(),
        schema_version: status.schema_version,
        supported_schema_version: status.supported_schema_version,
        data_store,
        windows,
        library,
        backups: backups(Path::new(&status.data_dir)),
        settings,
        scans,
        log_lines: last_lines(log_dir, LOG_LINES),
    }
}

/// A section from the data store, or `None` (shown as "Not available") if it can't be read.
fn from_db<T>(what: &str, result: Result<T, AppError>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(err) => {
            log::warn!("diagnostics: {what} not available: {}", err.message);
            None
        }
    }
}

fn count(conn: &Connection, sql: &str) -> Result<u32, AppError> {
    Ok(conn.query_row(sql, [], |r| r.get::<_, i64>(0))?.max(0) as u32)
}

/// The library counts, each from SQL.
pub fn library(conn: &Connection) -> Result<Library, AppError> {
    let (sources, sources_on, file_sources, web_sources) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(enabled = 1), 0),
                COALESCE(SUM(format = 'user_m3u'), 0), COALESCE(SUM(format <> 'user_m3u'), 0)
         FROM sources",
        [],
        |r| Ok((r.get::<_, u32>(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let (shown, healthy, degraded, unavailable) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(health_status = 'healthy'), 0),
                COALESCE(SUM(health_status = 'degraded'), 0),
                COALESCE(SUM(health_status = 'unavailable'), 0)
         FROM channels WHERE is_primary = 1",
        [],
        |r| Ok((r.get::<_, u32>(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    Ok(Library {
        sources,
        sources_on,
        file_sources,
        web_sources,
        channels: count(conn, "SELECT COUNT(*) FROM channels")?,
        shown,
        healthy,
        degraded,
        unavailable,
        unknown: shown - healthy - degraded - unavailable,
        playlists: count(conn, "SELECT COUNT(*) FROM playlists")?,
        entries: count(conn, "SELECT COUNT(*) FROM playlist_entries")?,
        // Same match as the playlist page: a primary channel with the entry's stream.
        connected: count(
            conn,
            "SELECT COUNT(*) FROM playlist_entries e
             WHERE EXISTS (SELECT 1 FROM channels c
                           WHERE c.stream_key = e.stream_key AND +c.is_primary = 1)",
        )?,
        recent: db::history::count(conn)?,
    })
}

/// The newest scans, newest first.
pub fn recent_scans(conn: &Connection) -> Result<Vec<ScanLine>, AppError> {
    let mut stmt = conn.prepare(
        "SELECT started_at, ended_at, trigger, outcome, checked, healthy, degraded, unavailable
         FROM scans ORDER BY started_at DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt
        .query_map([RECENT_SCANS as i64], |r| {
            Ok(ScanLine {
                started_at: r.get(0)?,
                ended_at: r.get(1)?,
                trigger: r.get(2)?,
                outcome: r.get(3)?,
                checked: r.get::<_, Option<u32>>(4)?.unwrap_or(0),
                healthy: r.get::<_, Option<u32>>(5)?.unwrap_or(0),
                degraded: r.get::<_, Option<u32>>(6)?.unwrap_or(0),
                unavailable: r.get::<_, Option<u32>>(7)?.unwrap_or(0),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn backups(data_dir: &Path) -> Backups {
    let list = backup::list_backups(data_dir);
    Backups {
        count: list.len(),
        newest: list.first().map(|b| {
            (
                b.schema_version,
                b.created_at.format("%Y-%m-%d %H:%M").to_string(),
            )
        }),
    }
}

/// The log files, oldest first: set-aside files by name (their names hold the date), then the
/// active file.
fn log_files(log_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(log_dir) else {
        return Vec::new();
    };
    let mut set_aside: Vec<PathBuf> = Vec::new();
    let mut active = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ACTIVE_LOG {
            active = Some(entry.path());
        } else if name.ends_with(".log") || name.ends_with(".log.bak") {
            set_aside.push(entry.path());
        }
    }
    set_aside.sort();
    set_aside.extend(active);
    set_aside
}

/// The last `n` non-empty lines across the log files, oldest first, newest last.
pub fn last_lines(log_dir: &Path, n: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::with_capacity(n);
    for file in log_files(log_dir).iter().rev() {
        let Ok(bytes) = fs::read(file) else { continue };
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines().rev().filter(|l| !l.trim().is_empty()) {
            if lines.len() == n {
                break;
            }
            lines.push(line.to_owned());
        }
        if lines.len() == n {
            break;
        }
    }
    lines.reverse();
    lines
}

/// "Windows 11 Home 24H2 (build 26100)", or "Windows (version unknown)".
pub fn windows_version() -> String {
    #[cfg(windows)]
    {
        let read = || -> windows_registry::Result<String> {
            let key = windows_registry::LOCAL_MACHINE
                .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")?;
            let product = key.get_string("ProductName")?;
            let build = key.get_string("CurrentBuild")?;
            let display = key
                .get_string("DisplayVersion")
                .or_else(|_| key.get_string("ReleaseId"))
                .unwrap_or_default();
            Ok(describe_windows(&product, &display, &build))
        };
        if let Ok(text) = read() {
            return text;
        }
    }
    "Windows (version unknown)".to_owned()
}

/// Windows 11 still says "Windows 10" in `ProductName`; its builds start at 22000.
pub fn describe_windows(product: &str, display: &str, build: &str) -> String {
    let product = match build.parse::<u32>() {
        Ok(b) if b >= 22000 => product.replacen("Windows 10", "Windows 11", 1),
        _ => product.to_owned(),
    };
    if display.is_empty() {
        format!("{product} (build {build})")
    } else {
        format!("{product} {display} (build {build})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_11_is_named_from_the_build() {
        assert_eq!(
            describe_windows("Windows 10 Home", "24H2", "26100"),
            "Windows 11 Home 24H2 (build 26100)"
        );
        assert_eq!(
            describe_windows("Windows 10 Pro", "22H2", "19045"),
            "Windows 10 Pro 22H2 (build 19045)"
        );
        assert_eq!(
            describe_windows("Windows 10 Pro", "", "17763"),
            "Windows 10 Pro (build 17763)"
        );
    }

    #[test]
    fn the_windows_version_is_read_or_unknown() {
        let text = windows_version();
        assert!(text.starts_with("Windows"), "{text}");
    }
}

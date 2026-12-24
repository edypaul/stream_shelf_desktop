//! Local SQLite data store: verified open + embedded migrations (research.md R3, R4).
//!
//! Open order (no write happens until every check passes):
//! 1. create the file if missing
//! 2. read `user_version`; reject if newer than supported
//! 3. `PRAGMA quick_check`; reject if not `ok`
//! 4. an existing store with pending migrations: write and check a backup (007 research.md R4)
//! 5. only then: WAL mode, foreign keys, pending migrations (each in a transaction); after a
//!    successful upgrade, keep only the newest backups

pub mod backup;
pub mod channels;
pub mod discover;
pub mod guides;
pub mod health;
pub mod history;
pub mod home;
pub mod playlists;
pub mod recovery;
pub mod scans;
pub mod settings;
pub mod sources;

use std::fmt;
use std::io::Read;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use rusqlite_migration::{M, Migrations};

use crate::models::app_status::DataStoreErrorCode;

pub const DB_FILE_NAME: &str = "streamshelf.db";

/// Embedded migrations, in order. Index + 1 = schema version after applying.
const BASE_MIGRATIONS: &[&str] = &[
    include_str!("migrations/0001_initial.sql"),
    include_str!("migrations/0002_catalog_ingestion.sql"),
    include_str!("migrations/0003_scan_lifecycle.sql"),
    include_str!("migrations/0004_discovery.sql"),
    include_str!("migrations/0005_playback.sql"),
    include_str!("migrations/0006_playlists.sql"),
    include_str!("migrations/0007_tv_guide.sql"),
    include_str!("migrations/0008_playability.sql"),
];

/// Schema version whose migration needs the Rust back-fill hook (research.md R9).
const DISCOVERY_VERSION: usize = 4;
/// 006: the migration that reshapes playlists; its hook fills entry IDs (data-model.md
/// "Migration `0006_playlists`", step 5).
const PLAYLISTS_VERSION: usize = 6;

/// The embedded migrations as `rusqlite_migration` steps. 0004 runs
/// [`channels::refresh_discovery_columns`] in its own transaction, so a failure rolls the
/// whole upgrade back to v3. 0006 runs [`playlists::fill_entry_ids`] the same way.
fn base_migrations() -> Vec<M<'static>> {
    BASE_MIGRATIONS
        .iter()
        .enumerate()
        .map(|(i, sql)| {
            if i + 1 == DISCOVERY_VERSION {
                M::up_with_hook(sql, |tx: &rusqlite::Transaction<'_>| {
                    channels::refresh_discovery_columns(tx)?;
                    Ok(())
                })
            } else if i + 1 == PLAYLISTS_VERSION {
                M::up_with_hook(sql, |tx: &rusqlite::Transaction<'_>| {
                    playlists::fill_entry_ids(tx)?;
                    Ok(())
                })
            } else {
                M::up(sql)
            }
        })
        .collect()
}

/// SQLite page cache per connection, in KiB (64 MB).
const CACHE_KIB: i64 = 64 * 1024;

/// Current time as ISO-8601 UTC with milliseconds.
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Highest schema version this build understands.
pub fn supported_schema_version() -> u32 {
    BASE_MIGRATIONS.len() as u32
}

/// An open, verified, fully migrated connection.
#[derive(Debug)]
pub struct OpenedStore {
    pub conn: Connection,
    pub schema_version: u32,
}

/// Why the store could not be opened. `detail` is for logs only, never for the UI.
#[derive(Debug)]
pub struct DataStoreError {
    pub code: DataStoreErrorCode,
    pub detail: String,
}

impl DataStoreError {
    pub fn new(code: DataStoreErrorCode, detail: impl fmt::Display) -> Self {
        Self {
            code,
            detail: detail.to_string(),
        }
    }
}

impl fmt::Display for DataStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.code, self.detail)
    }
}

impl std::error::Error for DataStoreError {}

fn corrupt(detail: impl fmt::Display) -> DataStoreError {
    DataStoreError::new(DataStoreErrorCode::DataStoreCorrupt, detail)
}

/// Every SQLite 3 database file starts with these 16 bytes.
const SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";

/// Accept an empty file (a new database) or one starting with the SQLite header.
fn check_header(path: &Path) -> Result<(), DataStoreError> {
    let mut file = std::fs::File::open(path).map_err(corrupt)?;
    let mut header = [0u8; 16];
    let mut read = 0;
    while read < header.len() {
        match file.read(&mut header[read..]).map_err(corrupt)? {
            0 => break,
            n => read += n,
        }
    }
    match read {
        0 => Ok(()),
        16 if &header == SQLITE_HEADER => Ok(()),
        _ => Err(corrupt("file does not have a SQLite header")),
    }
}

/// Close a connection so SQLite checkpoints the WAL into the main file and removes it.
pub fn close(conn: Connection) {
    if let Err((_, err)) = conn.close() {
        log::error!("closing data store failed: {err}");
    }
}

/// Open the data store at `path` using the embedded migrations.
pub fn open_verified(path: &Path) -> Result<OpenedStore, DataStoreError> {
    open_verified_with(path, Vec::new())
}

/// Like [`open_verified`], with `extra` migrations appended after the embedded ones.
/// Used by tests to simulate future upgrades.
pub fn open_verified_with(
    path: &Path,
    extra: Vec<M<'static>>,
) -> Result<OpenedStore, DataStoreError> {
    let target_version = supported_schema_version() + extra.len() as u32;

    // 0. Header check without SQLite — read-only. A non-empty file that is not a SQLite
    //    file is damaged; SQLite itself would treat a short file as empty and could
    //    rebuild it from a leftover `-wal`, writing to the WAL/SHM files.
    if path.exists() {
        check_header(path)?;
    }

    // 1. Open (create only if missing).
    let mut conn = if path.exists() {
        Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(corrupt)?
    } else {
        Connection::open(path)
            .map_err(|e| DataStoreError::new(DataStoreErrorCode::DataDirUnwritable, e))?
    };

    // 2. Version check — read-only.
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(corrupt)?;
    if version < 0 {
        return Err(corrupt(format!("negative user_version {version}")));
    }
    if version > i64::from(target_version) {
        return Err(DataStoreError::new(
            DataStoreErrorCode::DataStoreTooNew,
            format!("schema version {version} > supported {target_version}"),
        ));
    }

    // 3. Integrity check — read-only.
    let check: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(corrupt)?;
    if check != "ok" {
        return Err(corrupt(format!("quick_check: {check}")));
    }

    // 4. 007 research.md R4: an existing store about to be upgraded is copied first. If the
    //    copy can't be written or checked, nothing is changed.
    let upgrading = version >= 1 && version < i64::from(target_version);
    let data_dir = path.parent().unwrap_or(Path::new("."));
    if upgrading {
        let from = version as u32;
        match backup::backup_before_upgrade(&conn, data_dir, from) {
            Ok(backup) => log::info!(
                "backup written before upgrade: {}",
                backup.file_name().unwrap_or_default().to_string_lossy()
            ),
            Err(detail) => {
                return Err(DataStoreError::new(
                    DataStoreErrorCode::BackupFailed,
                    detail,
                ));
            }
        }
    }

    // 5. Verified: now it is safe to write.
    let _mode: String = conn
        .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
        .map_err(corrupt)?;
    conn.pragma_update(None, "foreign_keys", true)
        .map_err(corrupt)?;
    // 004 research.md R4: a search reads every primary channel's row (about 17 MB at 50,000
    // channels). SQLite's 2 MB default would reread them from disk on every keystroke; this
    // is an upper bound, used only as pages are read.
    conn.pragma_update(None, "cache_size", -CACHE_KIB)
        .map_err(corrupt)?;

    run_migrations(&mut conn, extra)?;
    if upgrading {
        let removed = backup::prune(data_dir, backup::KEEP);
        if removed > 0 {
            log::info!("removed {removed} old backup(s)");
        }
    }

    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(corrupt)?;
    Ok(OpenedStore {
        conn,
        schema_version: version as u32,
    })
}

/// Apply all pending embedded migrations plus `extra`. A failing migration is rolled
/// back, leaving the previous schema version and data intact (FR-015).
pub fn run_migrations(conn: &mut Connection, extra: Vec<M<'static>>) -> Result<(), DataStoreError> {
    let mut all = base_migrations();
    all.extend(extra);
    Migrations::new(all)
        .to_latest(conn)
        .map_err(|e| DataStoreError::new(DataStoreErrorCode::MigrationFailed, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_migrations_are_valid() {
        assert!(Migrations::new(base_migrations()).validate().is_ok());
    }
}

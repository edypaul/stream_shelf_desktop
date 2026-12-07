//! Recovery from a data store that can't be opened (specs/007-release-hardening research.md
//! R5, data-model.md "Recovery actions"). Tauri-free: the commands call these and then restart
//! the app.
//!
//! The damaged file is never deleted. It is moved aside, with its `-wal`, `-shm` and
//! `-journal` files, as `streamshelf.damaged-<yyyyMMdd-HHmmss>.db*` (FR-009). Moving the side
//! files matters: SQLite would otherwise replay them into the restored or new store.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;

use super::DB_FILE_NAME;
use super::backup::{self, Backup};
use crate::models::app_status::{DataStoreErrorCode, Recovery};

const SIDE_FILES: [&str; 3] = ["-wal", "-shm", "-journal"];
const STAMP: &str = "%Y%m%d-%H%M%S";

/// Why a recovery action did nothing. Each has a plain message for the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryError {
    /// No backup passed `quick_check`; nothing was moved.
    NoReadableBackup,
    /// The damaged file couldn't be moved; anything already moved was put back.
    MoveFailed(String),
    /// The backup couldn't be copied in; the damaged file was put back.
    CopyFailed(String),
}

impl RecoveryError {
    pub fn user_message(&self) -> &'static str {
        match self {
            Self::NoReadableBackup => "No backup could be read.",
            Self::MoveFailed(_) => {
                "StreamShelf couldn't move the damaged file. Close other programs that may be \
                 using it and try again."
            }
            Self::CopyFailed(_) => {
                "StreamShelf couldn't copy the backup. Free some disk space and try again."
            }
        }
    }

    /// For logs: the error kind, never a path.
    pub fn detail(&self) -> &str {
        match self {
            Self::NoReadableBackup => "no readable backup",
            Self::MoveFailed(d) | Self::CopyFailed(d) => d,
        }
    }
}

/// What a restore did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    /// The schema version of the backup copied in.
    pub backup_version: u32,
    /// The kept damaged file's name, if there was a file to move.
    pub kept: Option<String>,
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// `streamshelf.damaged-<stamp>.db`, with `-<seq>` before `.db` when `seq` > 0.
pub fn damaged_name(at: NaiveDateTime, seq: u32) -> String {
    let stamp = at.format(STAMP);
    if seq == 0 {
        format!("streamshelf.damaged-{stamp}.db")
    } else {
        format!("streamshelf.damaged-{stamp}-{seq}.db")
    }
}

/// Move `streamshelf.db` and its side files aside under a dated name. Returns the kept main
/// file's name, or `None` when there was no store file. On failure, files already moved are
/// put back.
pub fn move_aside(data_dir: &Path, at: NaiveDateTime) -> Result<Option<String>, RecoveryError> {
    let db = data_dir.join(DB_FILE_NAME);
    let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    let name = (0..)
        .map(|seq| damaged_name(at, seq))
        .find(|n| {
            let kept = data_dir.join(n);
            !kept.exists() && SIDE_FILES.iter().all(|s| !with_suffix(&kept, s).exists())
        })
        .expect("an unused name");
    let kept = data_dir.join(&name);
    if db.exists() {
        moves.push((db.clone(), kept.clone()));
    }
    for suffix in SIDE_FILES {
        let side = with_suffix(&db, suffix);
        if side.exists() {
            moves.push((side, with_suffix(&kept, suffix)));
        }
    }
    let mut done: Vec<&(PathBuf, PathBuf)> = Vec::new();
    for pair in &moves {
        if let Err(err) = fs::rename(&pair.0, &pair.1) {
            for (from, to) in done.iter().rev() {
                if fs::rename(to, from).is_err() {
                    log::error!("a moved data file could not be put back");
                }
            }
            return Err(RecoveryError::MoveFailed(format!("rename: {}", err.kind())));
        }
        done.push(pair);
    }
    Ok(db_was_moved(&moves).then_some(name))
}

fn db_was_moved(moves: &[(PathBuf, PathBuf)]) -> bool {
    moves
        .first()
        .is_some_and(|(from, _)| from.file_name().is_some_and(|n| n == DB_FILE_NAME))
}

/// Put a kept file set back under the store's name (undo of [`move_aside`]).
fn put_back(data_dir: &Path, kept: &str) {
    let kept = data_dir.join(kept);
    let db = data_dir.join(DB_FILE_NAME);
    for (from, to) in std::iter::once((kept.clone(), db.clone())).chain(
        SIDE_FILES
            .iter()
            .map(|s| (with_suffix(&kept, s), with_suffix(&db, s))),
    ) {
        if from.exists() && fs::rename(&from, &to).is_err() {
            log::error!("a moved data file could not be put back");
        }
    }
}

/// The newest backup that passes `quick_check` now.
pub fn latest_readable_backup(data_dir: &Path) -> Option<Backup> {
    backup::list_backups(data_dir)
        .into_iter()
        .find(|b| backup::is_readable(&b.path))
}

/// Replace the damaged store with the newest readable backup. With no readable backup,
/// nothing is moved.
pub fn restore_latest(data_dir: &Path, at: NaiveDateTime) -> Result<Restored, RecoveryError> {
    let backup = latest_readable_backup(data_dir).ok_or(RecoveryError::NoReadableBackup)?;
    // Copy first, next to the store, so the final step is a rename on the same disk.
    let incoming = data_dir.join(format!("{DB_FILE_NAME}.restoring"));
    if let Err(err) = fs::copy(&backup.path, &incoming) {
        let _ = fs::remove_file(&incoming);
        return Err(RecoveryError::CopyFailed(format!("copy: {}", err.kind())));
    }
    let kept = match move_aside(data_dir, at) {
        Ok(kept) => kept,
        Err(err) => {
            let _ = fs::remove_file(&incoming);
            return Err(err);
        }
    };
    if let Err(err) = fs::rename(&incoming, data_dir.join(DB_FILE_NAME)) {
        let _ = fs::remove_file(&incoming);
        if let Some(name) = &kept {
            put_back(data_dir, name);
        }
        return Err(RecoveryError::CopyFailed(format!("rename: {}", err.kind())));
    }
    Ok(Restored {
        backup_version: backup.schema_version,
        kept,
    })
}

/// Move the damaged store aside so the next start creates an empty one.
pub fn start_empty(data_dir: &Path, at: NaiveDateTime) -> Result<Option<String>, RecoveryError> {
    move_aside(data_dir, at)
}

/// What the recovery screen offers for `code` (data-model.md table and research.md R5).
/// `data_dir` is `None` when the folder couldn't be resolved.
pub fn recovery_for(code: DataStoreErrorCode, data_dir: Option<&Path>) -> Recovery {
    let folder = data_dir.filter(|d| d.is_dir());
    let can_open_folder = folder.is_some() && code != DataStoreErrorCode::DataDirUnwritable;
    match (code, folder) {
        (DataStoreErrorCode::DataStoreCorrupt, Some(dir)) => {
            let backup = latest_readable_backup(dir);
            Recovery {
                can_restore: backup.is_some(),
                latest_backup_at: backup.map(|b| b.created_at_iso()),
                can_start_empty: true,
                can_open_folder,
            }
        }
        _ => Recovery {
            can_open_folder,
            ..Recovery::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
    }

    #[test]
    fn damaged_names_are_dated() {
        assert_eq!(
            damaged_name(at("2026-12-07 08:09:10"), 0),
            "streamshelf.damaged-20261207-080910.db"
        );
        assert_eq!(
            damaged_name(at("2026-12-07 08:09:10"), 1),
            "streamshelf.damaged-20261207-080910-1.db"
        );
    }

    #[test]
    fn moving_aside_takes_the_side_files_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_FILE_NAME);
        let when = at("2026-12-07 08:09:10");
        fs::write(&db, b"first").unwrap();
        fs::write(with_suffix(&db, "-wal"), b"wal").unwrap();
        let first = move_aside(dir.path(), when).unwrap().unwrap();
        assert_eq!(first, "streamshelf.damaged-20261207-080910.db");
        assert!(!db.exists());
        assert!(!with_suffix(&db, "-wal").exists());
        assert_eq!(
            fs::read(dir.path().join(format!("{first}-wal"))).unwrap(),
            b"wal"
        );

        fs::write(&db, b"second").unwrap();
        let second = move_aside(dir.path(), when).unwrap().unwrap();
        assert_eq!(second, "streamshelf.damaged-20261207-080910-1.db");
        assert_eq!(fs::read(dir.path().join(first)).unwrap(), b"first");
        assert_eq!(fs::read(dir.path().join(second)).unwrap(), b"second");
    }

    #[test]
    fn moving_aside_with_no_store_moves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(move_aside(dir.path(), at("2026-12-07 08:09:10")), Ok(None));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn every_error_has_a_plain_message() {
        for err in [
            RecoveryError::NoReadableBackup,
            RecoveryError::MoveFailed("rename: x".into()),
            RecoveryError::CopyFailed("copy: x".into()),
        ] {
            let msg = err.user_message();
            assert!(msg.ends_with('.'));
            assert!(!msg.contains("rename") && !msg.contains("::"));
        }
    }
}

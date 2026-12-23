//! 007 T013: recovery from damaged or newer data (research.md R5, data-model.md "Recovery
//! actions" and "Files in the data folder").

mod common;

use std::fs;
use std::path::Path;

use chrono::NaiveDateTime;
use sha2::{Digest, Sha256};
use streamshelf_lib::db::recovery::{self, RecoveryError};
use streamshelf_lib::db::{self, backup};
use streamshelf_lib::models::app_status::{DataStoreErrorCode, DataStoreState, Recovery};
use streamshelf_lib::state::AppState;

fn at(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
}

fn sha256(path: &Path) -> Vec<u8> {
    Sha256::digest(fs::read(path).unwrap()).to_vec()
}

fn marker_count(path: &Path) -> i64 {
    let opened = db::open_verified(path).unwrap();
    let n = opened
        .conn
        .query_row(
            "SELECT COUNT(*) FROM settings WHERE key = 'test_marker'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    db::close(opened.conn);
    n
}

/// A data folder whose store was upgraded `upgrades` times (one backup each), then damaged.
/// The store is at version [`latest`] + `upgrades` before the damage.
fn damaged_with_backups(upgrades: usize) -> (tempfile::TempDir, std::path::PathBuf) {
    let (dir, path) = common::data_dir_at(0);
    for n in 1..=upgrades {
        db::close(
            db::open_verified_with(&path, common::noop_migrations(n))
                .unwrap()
                .conn,
        );
    }
    common::write_damaged_db(&path);
    assert_eq!(
        db::open_verified(&path).unwrap_err().code,
        DataStoreErrorCode::DataStoreCorrupt
    );
    (dir, path)
}

/// The schema version this build upgrades to.
fn latest() -> u32 {
    db::supported_schema_version()
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn restore_latest_moves_damaged_aside() {
    let (dir, path) = damaged_with_backups(1);
    let damaged = sha256(&path);

    let restored = recovery::restore_latest(dir.path(), at("2026-12-07 14:15:16")).unwrap();
    assert_eq!(restored.backup_version, latest());
    assert_eq!(
        restored.kept.as_deref(),
        Some("streamshelf.damaged-20261207-141516.db")
    );
    let kept = dir.path().join("streamshelf.damaged-20261207-141516.db");
    assert_eq!(sha256(&kept), damaged, "the damaged file is kept unchanged");

    assert_eq!(
        marker_count(&path),
        1,
        "the restored store opens with its data"
    );
    assert_eq!(common::user_version(&path), i64::from(latest()));
}

#[test]
fn skips_a_damaged_backup() {
    let (dir, path) = damaged_with_backups(2);
    let backups = backup::list_backups(dir.path());
    assert_eq!(
        backups.iter().map(|b| b.schema_version).collect::<Vec<_>>(),
        [latest() + 1, latest()]
    );
    common::write_damaged_db(&backups[0].path);

    let restored = recovery::restore_latest(dir.path(), at("2026-12-07 14:15:16")).unwrap();
    assert_eq!(
        restored.backup_version,
        latest(),
        "the older, readable backup is used"
    );
    assert_eq!(marker_count(&path), 1);
}

#[test]
fn no_readable_backup_changes_nothing() {
    let (dir, path) = damaged_with_backups(1);
    common::write_damaged_db(&backup::list_backups(dir.path())[0].path);
    let before_names = names_in(dir.path());
    let before = sha256(&path);

    let err = recovery::restore_latest(dir.path(), at("2026-12-07 14:15:16")).unwrap_err();
    assert_eq!(err, RecoveryError::NoReadableBackup);
    assert_eq!(err.user_message(), "No backup could be read.");
    assert_eq!(sha256(&path), before);
    assert_eq!(names_in(dir.path()), before_names, "nothing moved or added");
}

#[test]
fn start_empty_keeps_the_damaged_file() {
    let (dir, path) = damaged_with_backups(0);
    let damaged = sha256(&path);

    let kept = recovery::start_empty(dir.path(), at("2026-12-07 14:15:16")).unwrap();
    assert_eq!(
        kept.as_deref(),
        Some("streamshelf.damaged-20261207-141516.db")
    );
    assert!(!path.exists());
    assert_eq!(
        sha256(&dir.path().join("streamshelf.damaged-20261207-141516.db")),
        damaged
    );
    assert_eq!(
        marker_count(&path),
        0,
        "the next start creates an empty store"
    );

    // A second recovery in the same second keeps both damaged files.
    common::write_damaged_db(&path);
    let again = recovery::start_empty(dir.path(), at("2026-12-07 14:15:16")).unwrap();
    assert_eq!(
        again.as_deref(),
        Some("streamshelf.damaged-20261207-141516-1.db")
    );
    assert!(
        dir.path()
            .join("streamshelf.damaged-20261207-141516.db")
            .exists()
    );
}

#[test]
fn too_new_is_not_changed() {
    let (dir, path) = common::data_dir_at(0);
    common::set_user_version(&path, 99);
    let before = sha256(&path);

    let state = AppState::initialize(dir.path(), "0.1.0".into());
    assert_eq!(
        state.status().data_store,
        DataStoreState::error(
            DataStoreErrorCode::DataStoreTooNew,
            Recovery {
                can_open_folder: true,
                ..Recovery::default()
            }
        )
    );
    assert_eq!(sha256(&path), before, "FR-010: the file is unchanged");
    assert!(!dir.path().join(backup::BACKUP_FOLDER).exists());
}

fn recovery_of(state: &AppState) -> Recovery {
    match &state.status().data_store {
        DataStoreState::Error { recovery, .. } => recovery.clone(),
        DataStoreState::Ready => panic!("expected an error state"),
    }
}

#[test]
fn recovery_flags_for_each_code() {
    // Damaged with a readable backup: restore offered, with the backup's time.
    let (dir, _path) = damaged_with_backups(1);
    let state = AppState::initialize(dir.path(), "0.1.0".into());
    let flags = recovery_of(&state);
    assert!(flags.can_restore && flags.can_start_empty && flags.can_open_folder);
    let newest = &backup::list_backups(dir.path())[0];
    assert_eq!(flags.latest_backup_at, Some(newest.created_at_iso()));

    // Damaged with no backup: start empty only.
    let (dir, _path) = damaged_with_backups(0);
    let flags = recovery_of(&AppState::initialize(dir.path(), "0.1.0".into()));
    assert_eq!(
        flags,
        Recovery {
            can_restore: false,
            latest_backup_at: None,
            can_start_empty: true,
            can_open_folder: true,
        }
    );

    // Unchanged data: open the folder only.
    let dir = tempfile::tempdir().unwrap();
    for code in [
        DataStoreErrorCode::DataStoreTooNew,
        DataStoreErrorCode::MigrationFailed,
        DataStoreErrorCode::BackupFailed,
    ] {
        assert_eq!(
            recovery::recovery_for(code, Some(dir.path())),
            Recovery {
                can_open_folder: true,
                ..Recovery::default()
            },
            "{code:?}"
        );
    }

    // An unwritable or unknown folder: quit only.
    let blocker = dir.path().join("blocker");
    fs::write(&blocker, b"x").unwrap();
    let state = AppState::initialize(&blocker.join("data"), "0.1.0".into());
    assert_eq!(recovery_of(&state), Recovery::default());
    assert_eq!(
        recovery::recovery_for(DataStoreErrorCode::DataStoreCorrupt, None),
        Recovery::default()
    );
}

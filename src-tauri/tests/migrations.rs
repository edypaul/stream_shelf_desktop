//! T012 — data store creation, upgrade, and protection (spec FR-013..FR-017, SC-004, SC-007).

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use rusqlite_migration::M;
use sha2::{Digest, Sha256};
use streamshelf_lib::db::{self, DB_FILE_NAME};
use streamshelf_lib::models::app_status::DataStoreErrorCode;

fn db_path(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join(DB_FILE_NAME)
}

fn sha256(path: &Path) -> Vec<u8> {
    Sha256::digest(fs::read(path).unwrap()).to_vec()
}

fn user_version(conn: &Connection) -> i64 {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap()
}

fn insert_setting(conn: &Connection) {
    conn.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES ('scan_on_startup', 'false', '2026-12-03T00:00:00Z')",
        [],
    )
    .unwrap();
}

fn setting_count(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM settings", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn fresh_file_creates_all_tables_indexes_and_current_version() {
    let dir = tempfile::tempdir().unwrap();
    let opened = db::open_verified(&db_path(&dir)).unwrap();
    let conn = &opened.conn;

    assert_eq!(opened.schema_version, 3);
    assert_eq!(db::supported_schema_version(), 3);
    assert_eq!(user_version(conn), 3);

    let names: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type IN ('table','index') AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for expected in [
        "settings",
        "sources",
        "channels",
        "channel_languages",
        "channel_genres",
        "playlists",
        "playlist_channels",
        "health_checks",
        "idx_channels_name",
        "idx_channels_country_code",
        "idx_channels_health_status",
        "idx_channels_source_id",
        "idx_playlist_channels_order",
        "idx_channels_stream_key",
        "idx_channels_source_name",
        "scans",
        "idx_channels_source_health",
        "idx_sources_web_location",
    ] {
        assert!(names.iter().any(|n| n == expected), "missing {expected}");
    }

    let fk: i64 = conn
        .pragma_query_value(None, "foreign_keys", |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1, "foreign_keys must be ON");
}

#[test]
fn reopening_current_version_is_a_noop_that_preserves_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    {
        let opened = db::open_verified(&path).unwrap();
        insert_setting(&opened.conn);
    }
    let opened = db::open_verified(&path).unwrap();
    assert_eq!(opened.schema_version, 3);
    assert_eq!(setting_count(&opened.conn), 1);
}

#[test]
fn upgrade_with_extra_migration_preserves_existing_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    {
        let opened = db::open_verified(&path).unwrap();
        insert_setting(&opened.conn);
    }
    let extra = vec![M::up("CREATE TABLE test_extra (x INTEGER) STRICT;")];
    let opened = db::open_verified_with(&path, extra).unwrap();
    assert_eq!(opened.schema_version, 4);
    assert_eq!(
        setting_count(&opened.conn),
        1,
        "SC-004: settings survive upgrade"
    );
}

#[test]
fn failed_migration_leaves_previous_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    {
        let opened = db::open_verified(&path).unwrap();
        insert_setting(&opened.conn);
    }
    let broken = vec![M::up("THIS IS NOT VALID SQL;")];
    let err = db::open_verified_with(&path, broken).unwrap_err();
    assert_eq!(err.code, DataStoreErrorCode::MigrationFailed);

    let conn = Connection::open(&path).unwrap();
    assert_eq!(user_version(&conn), 3, "FR-015: version unchanged");
    assert_eq!(setting_count(&conn), 1, "FR-015: data unchanged");
}

/// 002 T008: the Phase 2 columns exist on a fresh database.
#[test]
fn fresh_database_has_catalog_ingestion_columns() {
    let dir = tempfile::tempdir().unwrap();
    let opened = db::open_verified(&db_path(&dir)).unwrap();
    let columns = |table: &str| -> Vec<String> {
        opened
            .conn
            .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let sources = columns("sources");
    for c in ["last_imported_at", "last_report"] {
        assert!(sources.iter().any(|n| n == c), "sources.{c}");
    }
    let channels = columns("channels");
    for c in ["stream_key", "quality", "notes", "meta_hash"] {
        assert!(channels.iter().any(|n| n == c), "channels.{c}");
    }
}

/// 002 T008 / quickstart C12: a Phase 1 (v1) database upgrades to v2 with its data kept.
#[test]
fn phase1_database_upgrades_to_v2_keeping_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    {
        let mut conn = Connection::open(&path).unwrap();
        rusqlite_migration::Migrations::new(vec![M::up(include_str!(
            "../src/db/migrations/0001_initial.sql"
        ))])
        .to_latest(&mut conn)
        .unwrap();
        assert_eq!(user_version(&conn), 1);
        insert_setting(&conn);
    }
    let opened = db::open_verified(&path).unwrap();
    assert_eq!(opened.schema_version, 3);
    assert_eq!(setting_count(&opened.conn), 1);
    let value: String = opened
        .conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'scan_on_startup'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(value, "false");
}

#[test]
fn too_new_database_is_rejected_and_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE t (x); PRAGMA user_version = 99;")
            .unwrap();
    }
    let before = sha256(&path);

    let err = db::open_verified(&path).unwrap_err();
    assert_eq!(err.code, DataStoreErrorCode::DataStoreTooNew);
    assert_eq!(sha256(&path), before, "FR-016: file must not be modified");
}

#[test]
fn corrupt_file_is_rejected_and_left_byte_for_byte_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    fs::write(
        &path,
        b"garbage - this is definitely not a SQLite database file\r\n".repeat(20),
    )
    .unwrap();
    let before = sha256(&path);

    let err = db::open_verified(&path).unwrap_err();
    assert_eq!(err.code, DataStoreErrorCode::DataStoreCorrupt);
    assert_eq!(
        sha256(&path),
        before,
        "SC-007: file must be byte-for-byte unchanged"
    );
    assert!(!dir.path().join(format!("{DB_FILE_NAME}-wal")).exists());
    assert!(!dir.path().join(format!("{DB_FILE_NAME}-journal")).exists());
}

#[test]
fn short_garbage_file_is_also_rejected_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    fs::write(&path, b"garbage").unwrap();
    let before = sha256(&path);

    let err = db::open_verified(&path).unwrap_err();
    assert_eq!(err.code, DataStoreErrorCode::DataStoreCorrupt);
    assert_eq!(sha256(&path), before);
}

/// Reproduces manual scenario V11: the app exited without checkpointing, so a large
/// `-wal` file remains; the main file is then overwritten with garbage. SQLite alone would
/// treat the short main file as empty and silently rebuild it from the WAL.
#[test]
fn garbage_main_file_with_leftover_wal_is_rejected_and_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    let wal = dir.path().join(format!("{DB_FILE_NAME}-wal"));
    let shm = dir.path().join(format!("{DB_FILE_NAME}-shm"));
    {
        let opened = db::open_verified(&path).unwrap();
        insert_setting(&opened.conn);
        // Simulate process exit without closing the connection (no checkpoint).
        std::mem::forget(opened);
    }
    assert!(wal.exists(), "precondition: WAL left behind");
    fs::write(&path, b"garbage\r\n").unwrap();
    let (db_before, wal_before, shm_before) = (sha256(&path), sha256(&wal), sha256(&shm));

    let err = db::open_verified(&path).unwrap_err();
    assert_eq!(err.code, DataStoreErrorCode::DataStoreCorrupt);
    assert_eq!(sha256(&path), db_before, "main file unchanged");
    assert_eq!(sha256(&wal), wal_before, "WAL unchanged");
    assert_eq!(sha256(&shm), shm_before, "SHM unchanged");
}

#[test]
fn empty_file_is_treated_as_a_new_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    fs::write(&path, b"").unwrap();
    let opened = db::open_verified(&path).unwrap();
    assert_eq!(opened.schema_version, 3);
}

#[test]
fn closing_checkpoints_the_wal_into_the_main_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    let opened = db::open_verified(&path).unwrap();
    insert_setting(&opened.conn);
    db::close(opened.conn);

    assert!(
        !dir.path().join(format!("{DB_FILE_NAME}-wal")).exists(),
        "WAL removed after clean close"
    );
    // The main file alone now holds the data.
    let conn = Connection::open(&path).unwrap();
    assert_eq!(setting_count(&conn), 1);
}

#[test]
fn health_status_check_constraint_is_enforced() {
    let dir = tempfile::tempdir().unwrap();
    let opened = db::open_verified(&db_path(&dir)).unwrap();
    let conn = &opened.conn;
    conn.execute(
        "INSERT INTO sources (id, display_name, location, format, created_at, updated_at)
         VALUES ('s1', 'Test', 'fixture.m3u', 'm3u', 't', 't')",
        [],
    )
    .unwrap();

    let bad = conn.execute(
        "INSERT INTO channels (id, name, original_name, stream_url, source_id, health_status, created_at, updated_at)
         VALUES ('c1', 'A', 'A', 'https://example.org/a.m3u8', 's1', 'bogus', 't', 't')",
        [],
    );
    assert!(bad.is_err(), "invalid health_status must be rejected");

    let ok: String = {
        conn.execute(
            "INSERT INTO channels (id, name, original_name, stream_url, source_id, created_at, updated_at)
             VALUES ('c2', 'B', 'B', 'https://example.org/b.m3u8', 's1', 't', 't')",
            [],
        )
        .unwrap();
        conn.query_row(
            "SELECT health_status FROM channels WHERE id = 'c2'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(
        ok, "unknown",
        "default health_status is unknown (Principle III)"
    );
}

#[test]
fn playlist_entry_survives_without_channel_fk() {
    let dir = tempfile::tempdir().unwrap();
    let opened = db::open_verified(&db_path(&dir)).unwrap();
    let conn = &opened.conn;
    conn.execute(
        "INSERT INTO playlists (id, name, created_at, updated_at) VALUES ('p1', 'News', 't', 't')",
        [],
    )
    .unwrap();
    // channel 'missing' does not exist; entry must still be accepted (unresolved item).
    conn.execute(
        "INSERT INTO playlist_channels (playlist_id, channel_id, position, added_at)
         VALUES ('p1', 'missing', 0, 't')",
        [],
    )
    .unwrap();
}

/// 003 T005: a Phase 2 (v2) database with sources, channels, history and settings upgrades
/// to v3 with every row and value kept; new columns get their defaults (data-model.md
/// `Channel.consecutiveFailures`, `Channel.failureKind`, `HealthCheck.failureKind`, the
/// Source web fields and `Scan`).
#[test]
fn phase2_database_upgrades_to_v3() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    let dump = |conn: &Connection| -> Vec<String> {
        let mut out = Vec::new();
        for (table, cols) in [
            ("settings", "key, value, updated_at"),
            (
                "sources",
                "id, display_name, location, format, enabled, last_imported_at, last_report",
            ),
            (
                "channels",
                "id, name, stream_url, stream_key, source_id, health_status, last_checked_at, last_error, meta_hash",
            ),
            (
                "health_checks",
                "channel_id, checked_at, status, stage, error, duration_ms",
            ),
        ] {
            let mut stmt = conn
                .prepare(&format!("SELECT {cols} FROM {table} ORDER BY 1, 2"))
                .unwrap();
            let n = stmt.column_count();
            let rows = stmt
                .query_map([], |r| {
                    let vals: Vec<String> = (0..n)
                        .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                        .collect();
                    Ok(format!("{table}: {}", vals.join(" | ")))
                })
                .unwrap()
                .map(Result::unwrap);
            out.extend(rows);
        }
        out
    };
    let before = {
        let mut conn = Connection::open(&path).unwrap();
        rusqlite_migration::Migrations::new(vec![
            M::up(include_str!("../src/db/migrations/0001_initial.sql")),
            M::up(include_str!(
                "../src/db/migrations/0002_catalog_ingestion.sql"
            )),
        ])
        .to_latest(&mut conn)
        .unwrap();
        assert_eq!(user_version(&conn), 2);
        conn.execute_batch(
            "INSERT INTO settings (key, value, updated_at) VALUES ('cache_ttl_hours', '48', 't');
             INSERT INTO sources (id, display_name, location, format, enabled, created_at, updated_at,
                                  last_imported_at, last_report)
                 VALUES ('s1', 'News', 'news.m3u', 'user_m3u', 0, 't', 't', 't', '{}');
             INSERT INTO channels (id, name, original_name, stream_url, stream_key, source_id,
                                   health_status, last_checked_at, last_error, meta_hash,
                                   created_at, updated_at)
                 VALUES ('c1', 'A', 'A', 'https://example.com/a', 'https://example.com/a', 's1',
                         'healthy', '2026-12-01T00:00:00Z', NULL, 'h1', 't', 't');
             INSERT INTO health_checks (channel_id, checked_at, status, stage, error, duration_ms)
                 VALUES ('c1', '2026-12-01T00:00:00Z', 'healthy', NULL, NULL, 120);",
        )
        .unwrap();
        dump(&conn)
    };

    let opened = db::open_verified(&path).unwrap();
    assert_eq!(opened.schema_version, 3);
    let conn = &opened.conn;
    assert_eq!(dump(conn), before, "every row and value is kept");

    let (failures, kind): (i64, Option<String>) = conn
        .query_row(
            "SELECT consecutive_failures, failure_kind FROM channels WHERE id = 'c1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((failures, kind), (0, None));
    let hc_kind: Option<String> = conn
        .query_row("SELECT failure_kind FROM health_checks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(hc_kind, None);
    type Web = (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let web: Web = conn
        .query_row(
            "SELECT catalog_etag, catalog_last_modified, last_refresh_at, last_refresh_error,
                    last_refresh_error_at FROM sources WHERE id = 's1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(web, (None, None, None, None, None));
    let scans: i64 = conn
        .query_row("SELECT COUNT(*) FROM scans", [], |r| r.get(0))
        .unwrap();
    assert_eq!(scans, 0);
}

/// 003 T005: the unique partial index refuses a second web source at the same address,
/// while file sources may share a file name.
#[test]
fn web_location_is_unique_but_file_names_are_not() {
    let dir = tempfile::tempdir().unwrap();
    let opened = db::open_verified(&db_path(&dir)).unwrap();
    let conn = &opened.conn;
    let insert = |id: &str, location: &str, format: &str| {
        conn.execute(
            "INSERT INTO sources (id, display_name, location, format, created_at, updated_at)
             VALUES (?1, ?1, ?2, ?3, 't', 't')",
            [id, location, format],
        )
    };
    insert("f1", "news.m3u", "user_m3u").unwrap();
    insert("f2", "news.m3u", "user_m3u").unwrap();
    insert("w1", "https://example.com/a.m3u", "m3u").unwrap();
    assert!(insert("w2", "https://example.com/a.m3u", "m3u").is_err());
    // Isolate the CHECK from the foreign key.
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    let bad_kind = conn.execute(
        "INSERT INTO health_checks (channel_id, checked_at, status, failure_kind)
         VALUES ('x', 't', 'healthy', 'sometimes')",
        [],
    );
    assert!(bad_kind.is_err(), "failure_kind CHECK is enforced");
}

//! T012 — data store creation, upgrade, and protection (spec FR-013..FR-017, SC-004, SC-007).

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use rusqlite_migration::M;
use sha2::{Digest, Sha256};
use streamshelf_lib::db::backup::{self, BACKUP_FOLDER};
use streamshelf_lib::db::{self, DB_FILE_NAME};
use streamshelf_lib::models::app_status::DataStoreErrorCode;

fn db_path(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join(DB_FILE_NAME)
}

fn sha256(path: &Path) -> Vec<u8> {
    Sha256::digest(fs::read(path).unwrap()).to_vec()
}

/// Columns compared between an old store and its upgrade: all but those later migrations add
/// (they are null on old rows and say nothing about whether data was kept).
fn compared_columns(stmt: &rusqlite::Statement<'_>) -> Vec<usize> {
    const ADDED_LATER: &[&str] = &["guide_url", "cannot_play"];
    stmt.column_names()
        .enumerate()
        .filter(|(_, name)| !ADDED_LATER.contains(name))
        .map(|(i, _)| i)
        .collect()
}

/// The schema version this build upgrades to; later migrations raise it (009: 7, 010: 8).
fn latest() -> u32 {
    db::supported_schema_version()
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

    assert_eq!(opened.schema_version, latest());
    assert_eq!(db::supported_schema_version(), 8, "0001-0008");
    assert_eq!(user_version(conn), i64::from(latest()));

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
        "playlist_entries",
        "health_checks",
        "idx_channels_name",
        "idx_channels_country_code",
        "idx_channels_health_status",
        "idx_channels_source_id",
        "playlist_entries_order",
        "playlist_entries_entry",
        "playlists_name_key",
        "idx_channels_stream_key",
        "idx_channels_source_name",
        "scans",
        "idx_channels_source_health",
        "idx_sources_web_location",
        "idx_channels_primary_sort",
        "idx_channels_primary_health",
        "idx_channels_primary_created",
        "idx_channels_primary_country",
        "logo_cache",
        "idx_logo_cache_used",
        "playback_history",
        "playback_history_recent",
        "guide_sources",
        "guide_channels",
        "programmes",
        "guide_channels_id_key",
        "guide_channels_name_key",
        "programmes_by_channel",
        "programmes_by_end",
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
    assert_eq!(opened.schema_version, latest());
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
    assert_eq!(opened.schema_version, latest() + 1);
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
    assert_eq!(
        user_version(&conn),
        i64::from(latest()),
        "FR-015: version unchanged"
    );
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
    assert_eq!(opened.schema_version, latest());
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
        // Simulate process exit without closing the connection (no checkpoint): copy the WAL
        // and SHM while the connection is open, then close it normally. Leaking the connection
        // instead would keep the files open, and Windows would leave the temp folder behind.
        let other = tempfile::tempdir().unwrap();
        let live = db_path(&other);
        let opened = db::open_verified(&live).unwrap();
        insert_setting(&opened.conn);
        for suffix in ["-wal", "-shm"] {
            let from = other.path().join(format!("{DB_FILE_NAME}{suffix}"));
            fs::copy(&from, dir.path().join(format!("{DB_FILE_NAME}{suffix}"))).unwrap();
        }
        db::close(opened.conn);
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
    assert_eq!(opened.schema_version, latest());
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
        "INSERT INTO playlists (id, name, name_key, created_at, updated_at)
         VALUES ('p1', 'News', 'news', 't', 't')",
        [],
    )
    .unwrap();
    // No channel has this stream; the entry must still be accepted (Not in your sources).
    conn.execute(
        "INSERT INTO playlist_entries (playlist_id, stream_key, entry_id, position, name,
                                       stream_url, channel_id, added_at)
         VALUES ('p1', 'https://gone.test/', 'pe_1', 0, 'Gone', 'https://gone.test/',
                 'missing', 't')",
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
    assert_eq!(opened.schema_version, latest());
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

/// 004 T005: a Phase 3 (v3) database upgrades to v4 with every row kept and the derived
/// Discover columns back-filled (data-model.md `Channel.isPrimary`, `Channel.searchText`,
/// `Channel.sortName`, `Channel.recentOk`, `Channel.recentTotal`; the `logo_cache` table).
#[test]
fn phase3_database_upgrades_to_v4() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    let dump = |conn: &Connection| -> Vec<String> {
        let mut out = Vec::new();
        for (table, cols) in [
            ("settings", "key, value"),
            ("sources", "id, display_name, enabled, created_at"),
            (
                "channels",
                "id, name, original_name, stream_key, source_id, country_name, health_status, last_checked_at, failure_kind",
            ),
            ("channel_languages", "channel_id, language"),
            ("channel_genres", "channel_id, genre"),
            ("health_checks", "channel_id, checked_at, status"),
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
            M::up(include_str!("../src/db/migrations/0003_scan_lifecycle.sql")),
        ])
        .to_latest(&mut conn)
        .unwrap();
        assert_eq!(user_version(&conn), 3);
        conn.execute_batch(
            "INSERT INTO settings (key, value, updated_at) VALUES ('cache_ttl_hours', '48', 't');
             INSERT INTO sources (id, display_name, location, format, enabled, created_at, updated_at)
                 VALUES ('s_new', 'Newer', 'new.m3u', 'user_m3u', 1, '2026-11-02T00:00:00.000Z', 't'),
                        ('s_old', 'Older', 'old.m3u', 'user_m3u', 1, '2026-11-01T00:00:00.000Z', 't'),
                        ('s_off', 'Off', 'off.m3u', 'user_m3u', 0, '2026-10-01T00:00:00.000Z', 't');
             INSERT INTO channels (id, name, original_name, stream_url, stream_key, source_id,
                                   country_code, country_name, health_status, created_at, updated_at)
                 VALUES ('new1', 'Telefé', 'AR: Telefé HD', 'https://a.test/1', 'https://a.test/1',
                         's_new', 'AR', 'Argentina', 'degraded', 't', 't'),
                        ('old1', 'Telefé', 'Telefé', 'https://a.test/1', 'https://a.test/1',
                         's_old', 'AR', 'Argentina', 'degraded', 't', 't'),
                        ('off1', 'Telefé', 'Telefé', 'https://a.test/1', 'https://a.test/1',
                         's_off', NULL, NULL, 'unknown', 't', 't'),
                        ('new2', 'Россия 24', 'Россия 24', 'https://b.test/2', 'https://b.test/2',
                         's_new', 'RU', 'Russia', 'unknown', 't', 't'),
                        ('off2', 'Only Off', 'Only Off', 'https://c.test/3', 'https://c.test/3',
                         's_off', NULL, NULL, 'unknown', 't', 't');
             INSERT INTO channel_languages (channel_id, language) VALUES ('old1', 'es'), ('new2', 'ru');
             INSERT INTO channel_genres (channel_id, genre) VALUES ('old1', 'entertainment'),
                                                                   ('new2', 'news');
             INSERT INTO health_checks (channel_id, checked_at, status)
                 VALUES ('old1', '2026-12-01T00:00:00Z', 'healthy'),
                        ('old1', '2026-12-01T01:00:00Z', 'unavailable'),
                        ('old1', '2026-12-01T02:00:00Z', 'degraded'),
                        ('new1', '2026-12-01T02:00:00Z', 'unavailable');",
        )
        .unwrap();
        dump(&conn)
    };

    let opened = db::open_verified(&path).unwrap();
    assert_eq!(opened.schema_version, latest());
    let conn = &opened.conn;
    assert_eq!(dump(conn), before, "every row and value is kept");

    type Derived = (String, i64, String, String, i64, i64);
    let derived: Vec<Derived> = conn
        .prepare(
            "SELECT id, is_primary, search_text, sort_name, recent_ok, recent_total
             FROM channels ORDER BY id",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let row = |id: &str| derived.iter().find(|d| d.0 == id).unwrap().clone();
    // The older turned-on source's copy is the primary; turned-off sources never are.
    assert_eq!(row("old1").1, 1);
    assert_eq!(row("new1").1, 0);
    assert_eq!(row("off1").1, 0);
    assert_eq!(row("new2").1, 1);
    assert_eq!(
        row("off2").1,
        0,
        "a stream only in turned-off sources has no primary"
    );
    assert_eq!(row("old1").2, "telefe argentina spanish entertainment");
    assert_eq!(row("new1").2, "telefe ar: telefe hd argentina");
    assert_eq!(row("new2").2, "россия 24 russia russian news");
    assert_eq!(row("old1").3, "telefe");
    assert_eq!(row("new2").3, "россия 24");
    assert_eq!(
        (row("old1").4, row("old1").5),
        (2, 3),
        "healthy and degraded count as ok"
    );
    assert_eq!((row("new1").4, row("new1").5), (0, 1));
    assert_eq!((row("new2").4, row("new2").5), (0, 0));

    let logo_rows: i64 = conn
        .query_row("SELECT count(*) FROM logo_cache", [], |r| r.get(0))
        .unwrap();
    assert_eq!(logo_rows, 0);
}

/// 005 T004: a Phase 4 (v4) database upgrades to v5 with every row kept and the empty
/// `playback_history` table (data-model.md `PlaybackHistory.streamKey`,
/// `PlaybackHistory.channelName`, `PlaybackHistory.lastPlayedAt`) and its index.
#[test]
fn phase4_database_upgrades_to_v5() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    let dump = |conn: &Connection| -> Vec<String> {
        let mut out = Vec::new();
        for table in [
            "settings",
            "sources",
            "channels",
            "channel_languages",
            "channel_genres",
            "health_checks",
            "logo_cache",
        ] {
            let mut stmt = conn
                .prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2"))
                .unwrap();
            let kept = compared_columns(&stmt);
            let rows = stmt
                .query_map([], |r| {
                    let vals: Vec<String> = kept
                        .iter()
                        .map(|&i| format!("{:?}", r.get_ref(i).unwrap()))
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
            M::up(include_str!("../src/db/migrations/0003_scan_lifecycle.sql")),
            M::up(include_str!("../src/db/migrations/0004_discovery.sql")),
        ])
        .to_latest(&mut conn)
        .unwrap();
        assert_eq!(user_version(&conn), 4);
        conn.execute_batch(
            "INSERT INTO settings (key, value, updated_at)
                 VALUES ('keep_playback_history', 'false', 't'), ('show_channel_logos', 'true', 't');
             INSERT INTO sources (id, display_name, location, format, enabled, created_at, updated_at)
                 VALUES ('s1', 'One', 'one.m3u', 'user_m3u', 1, '2026-11-01T00:00:00.000Z', 't');
             INSERT INTO channels (id, name, original_name, stream_url, stream_key, source_id,
                                   country_code, country_name, health_status, created_at,
                                   updated_at, is_primary, search_text, sort_name,
                                   recent_ok, recent_total)
                 VALUES ('c1', 'News', 'News HD', 'https://a.test/1', 'https://a.test/1', 's1',
                         'FR', 'France', 'healthy', 't', 't', 1, 'news france', 'news', 1, 1);
             INSERT INTO channel_languages (channel_id, language) VALUES ('c1', 'fr');
             INSERT INTO channel_genres (channel_id, genre) VALUES ('c1', 'news');
             INSERT INTO health_checks (channel_id, checked_at, status)
                 VALUES ('c1', '2026-12-01T00:00:00Z', 'healthy');
             INSERT INTO logo_cache (url_hash, format, bytes, fetched_at, last_used_at)
                 VALUES ('h1', 'png', 10, 't', 't');",
        )
        .unwrap();
        dump(&conn)
    };

    let opened = db::open_verified(&path).unwrap();
    assert_eq!(opened.schema_version, latest());
    let conn = &opened.conn;
    assert_eq!(dump(conn), before, "every row and value is kept");

    let columns: Vec<(String, String, i64, i64)> = conn
        .prepare("SELECT name, type, \"notnull\", pk FROM pragma_table_info('playback_history')")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        columns,
        vec![
            ("stream_key".into(), "TEXT".into(), 1, 1),
            ("channel_name".into(), "TEXT".into(), 1, 0),
            ("last_played_at".into(), "TEXT".into(), 1, 0),
        ]
    );
    let rows: i64 = conn
        .query_row("SELECT count(*) FROM playback_history", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0);
    let fks: i64 = conn
        .query_row(
            "SELECT count(*) FROM pragma_foreign_key_list('playback_history')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(fks, 0, "history survives source removal (FR-021)");
    // The name snapshot is limited to 1–200 characters.
    for bad in ["", &"x".repeat(201)] {
        assert!(
            conn.execute(
                "INSERT INTO playback_history (stream_key, channel_name, last_played_at)
                 VALUES ('k', ?1, 't')",
                [bad],
            )
            .is_err()
        );
    }
}

/// 006 T004: a Phase 5 (v5) database upgrades to v6. Every source, channel, history and
/// settings row is kept; `playlists` gains data-model.md `Playlist.nameKey` with its unique
/// index; `playlist_channels` becomes `playlist_entries` (data-model.md `PlaylistEntry.*`),
/// keyed by `PlaylistEntry.streamKey`, with `PlaylistEntry.entryId` filled by the hook and
/// `PlaylistEntry.position` renumbered densely. Rows whose channel is gone are dropped.
#[test]
fn phase5_database_upgrades_to_v6() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    let kept = |conn: &Connection| -> Vec<String> {
        let mut out = Vec::new();
        for table in ["settings", "sources", "channels", "playback_history"] {
            let mut stmt = conn
                .prepare(&format!("SELECT * FROM {table} ORDER BY 1"))
                .unwrap();
            let kept = compared_columns(&stmt);
            out.extend(
                stmt.query_map([], |r| {
                    Ok(kept
                        .iter()
                        .map(|&i| format!("{:?}", r.get_ref(i).unwrap()))
                        .collect::<Vec<_>>()
                        .join(" | "))
                })
                .unwrap()
                .map(Result::unwrap),
            );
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
            M::up(include_str!("../src/db/migrations/0003_scan_lifecycle.sql")),
            M::up(include_str!("../src/db/migrations/0004_discovery.sql")),
            M::up(include_str!("../src/db/migrations/0005_playback.sql")),
        ])
        .to_latest(&mut conn)
        .unwrap();
        assert_eq!(user_version(&conn), 5);
        conn.execute_batch(
            "INSERT INTO settings (key, value, updated_at) VALUES ('player_volume', '40', 't');
             INSERT INTO sources (id, display_name, location, format, enabled, created_at, updated_at)
                 VALUES ('s1', 'One', 'one.m3u', 'user_m3u', 1, '2026-11-01T00:00:00.000Z', 't');
             INSERT INTO channels (id, name, original_name, stream_url, stream_key, source_id,
                                   logo_url, country_code, country_name, health_status,
                                   created_at, updated_at, is_primary)
                 VALUES ('c1', 'News', 'News HD', 'https://a.test/1#x', 'https://a.test/1', 's1',
                         'https://a.test/logo.png', 'FR', 'France', 'healthy', 't', 't', 1),
                        ('c2', 'Sport', 'Sport', 'https://a.test/2', 'https://a.test/2', 's1',
                         NULL, NULL, NULL, 'unknown', 't', 't', 1);
             INSERT INTO channel_languages (channel_id, language) VALUES ('c1', 'fr'), ('c1', 'en');
             INSERT INTO channel_genres (channel_id, genre) VALUES ('c1', 'news');
             INSERT INTO playback_history (stream_key, channel_name, last_played_at)
                 VALUES ('https://a.test/1', 'News', '2026-12-01T00:00:00.000Z');
             INSERT INTO playlists (id, name, description, created_at, updated_at)
                 VALUES ('p1', '  Morning NEWS ', 'Daily', 'c', 'u');
             INSERT INTO playlist_channels (playlist_id, channel_id, position, snapshot_name,
                                            snapshot_stream_url, added_at)
                 VALUES ('p1', 'c2', 9, NULL, NULL, 'a2'),
                        ('p1', 'gone', 3, 'Gone', NULL, 'a0'),
                        ('p1', 'c1', 5, 'Old', 'https://a.test/1', 'a1');",
        )
        .unwrap();
        kept(&conn)
    };

    let opened = db::open_verified(&path).unwrap();
    assert_eq!(opened.schema_version, latest());
    let conn = &opened.conn;
    assert_eq!(
        kept(conn),
        before,
        "every source, channel, history and settings row is kept"
    );

    let key: String = conn
        .query_row("SELECT name_key FROM playlists WHERE id = 'p1'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(key, "morning news");
    assert!(
        conn.execute(
            "INSERT INTO playlists (id, name, name_key, created_at, updated_at)
             VALUES ('p2', 'Morning news', 'morning news', 't', 't')",
            [],
        )
        .is_err(),
        "data-model.md Playlist.nameKey is unique"
    );

    let entry_id = |key: &str| {
        let digest = Sha256::digest(key.as_bytes());
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        format!("pe_{}", &hex[..32])
    };
    type Row = (
        String,
        String,
        i64,
        String,
        String,
        Option<String>,
        Option<String>,
        String,
        String,
        Option<String>,
        Option<String>,
        String,
    );
    let rows: Vec<Row> = conn
        .prepare(
            "SELECT stream_key, entry_id, position, name, stream_url, logo_url, country_code,
                    languages, genres, source_name, channel_id, added_at
             FROM playlist_entries WHERE playlist_id = 'p1' ORDER BY position",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
                r.get(10)?,
                r.get(11)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "https://a.test/1".into(),
                entry_id("https://a.test/1"),
                0,
                "News".into(),
                "https://a.test/1#x".into(),
                Some("https://a.test/logo.png".into()),
                Some("FR".into()),
                r#"["en","fr"]"#.into(),
                r#"["news"]"#.into(),
                Some("One".into()),
                Some("c1".into()),
                "a1".into(),
            ),
            (
                "https://a.test/2".into(),
                entry_id("https://a.test/2"),
                1,
                "Sport".into(),
                "https://a.test/2".into(),
                None,
                None,
                "[]".into(),
                "[]".into(),
                Some("One".into()),
                Some("c2".into()),
                "a2".into(),
            ),
        ],
        "the row whose channel is gone is dropped; positions are dense in old order"
    );

    let old: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name IN ('playlist_channels',
                                                            'idx_playlist_channels_order')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(old, 0, "the old table and its index are gone");

    // Deleting the playlist deletes its entries (FR-003 cascade), nothing else.
    conn.execute("DELETE FROM playlists WHERE id = 'p1'", [])
        .unwrap();
    let left: i64 = conn
        .query_row("SELECT count(*) FROM playlist_entries", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
    let channels: i64 = conn
        .query_row("SELECT count(*) FROM channels", [], |r| r.get(0))
        .unwrap();
    assert_eq!(channels, 2);
}

// ---------------------------------------------------------------------------------------------
// 007 T012: a checked backup before every data upgrade (research.md R4, data-model.md "Backup").

fn marker_count(path: &Path) -> i64 {
    let conn =
        Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM settings WHERE key = 'test_marker'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn upgrade_makes_a_checked_backup_first() {
    let (dir, path) = common::data_dir_at(0);
    let opened = db::open_verified_with(&path, common::noop_migrations(1)).unwrap();
    assert_eq!(opened.schema_version, latest() + 1);
    db::close(opened.conn);

    let backups = backup::list_backups(dir.path());
    assert_eq!(backups.len(), 1);
    let copy = &backups[0];
    assert_eq!(
        copy.schema_version,
        latest(),
        "the backup holds the old version"
    );
    assert!(
        copy.file_name()
            .starts_with(&format!("streamshelf-v{}-", latest())),
        "{}",
        copy.file_name()
    );
    assert!(
        backup::is_readable(&copy.path),
        "the backup passes quick_check"
    );
    assert_eq!(common::user_version(&copy.path), i64::from(latest()));
    assert_eq!(marker_count(&copy.path), 1, "the backup holds the data");
    assert_eq!(common::user_version(&path), i64::from(latest() + 1));
}

#[test]
fn failed_backup_leaves_data_unchanged() {
    let (dir, path) = common::data_dir_at(0);
    // A file where the backup folder should be makes the backup fail.
    fs::write(dir.path().join(BACKUP_FOLDER), b"not a folder").unwrap();
    let before = sha256(&path);

    let err = db::open_verified_with(&path, common::noop_migrations(1)).unwrap_err();
    assert_eq!(err.code, DataStoreErrorCode::BackupFailed);
    assert_eq!(
        common::user_version(&path),
        i64::from(latest()),
        "the upgrade did not run"
    );
    assert_eq!(sha256(&path), before, "the data file is unchanged");
    assert_eq!(marker_count(&path), 1);
}

#[test]
fn only_three_backups_are_kept() {
    let (dir, path) = common::data_dir_at(0);
    for n in 1..=5 {
        let opened = db::open_verified_with(&path, common::noop_migrations(n)).unwrap();
        assert_eq!(opened.schema_version, latest() + n as u32);
        db::close(opened.conn);
    }
    let versions: Vec<u32> = backup::list_backups(dir.path())
        .iter()
        .map(|b| b.schema_version)
        .collect();
    assert_eq!(
        versions,
        [latest() + 4, latest() + 3, latest() + 2],
        "the three newest are kept"
    );
    assert_eq!(
        fs::read_dir(dir.path().join(BACKUP_FOLDER))
            .unwrap()
            .count(),
        3
    );
}

#[test]
fn no_backup_for_a_new_or_current_store() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    db::close(db::open_verified(&path).unwrap().conn);
    db::close(db::open_verified(&path).unwrap().conn);
    assert!(
        !dir.path().join(BACKUP_FOLDER).exists(),
        "new, then current"
    );

    let empty = tempfile::tempdir().unwrap();
    fs::write(db_path(&empty), b"").unwrap();
    db::close(db::open_verified(&db_path(&empty)).unwrap().conn);
    assert!(
        !empty.path().join(BACKUP_FOLDER).exists(),
        "an empty file is new"
    );
}

// ---------- 009 T010: guide tables ----------

/// A store as version 6 left it: the latest store without what 0007 adds.
fn v6_store(path: &Path) {
    {
        let opened = db::open_verified(path).unwrap();
        insert_setting(&opened.conn);
        db::close(opened.conn);
    }
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "DROP TABLE programmes; DROP TABLE guide_channels; DROP TABLE guide_sources;
         ALTER TABLE sources DROP COLUMN guide_url;
         ALTER TABLE channels DROP COLUMN cannot_play;
         PRAGMA user_version = 6;",
    )
    .unwrap();
}

#[test]
fn v6_upgrades_to_v7_with_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    v6_store(&path);

    let opened = db::open_verified(&path).unwrap();
    assert_eq!(opened.schema_version, db::supported_schema_version());
    assert_eq!(setting_count(&opened.conn), 1, "data kept");
    let columns: Vec<String> = opened
        .conn
        .prepare("SELECT name FROM pragma_table_info('sources')")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(columns.iter().any(|c| c == "guide_url"));
    db::close(opened.conn);

    let backups = backup::list_backups(dir.path());
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].schema_version, 6);
    assert!(backups[0].file_name().starts_with("streamshelf-v6-"));
}

/// A v7 store with a setting.
fn v7_store(path: &Path) {
    {
        let opened = db::open_verified(path).unwrap();
        insert_setting(&opened.conn);
        db::close(opened.conn);
    }
    let conn = Connection::open(path).unwrap();
    conn.execute_batch("ALTER TABLE channels DROP COLUMN cannot_play; PRAGMA user_version = 7;")
        .unwrap();
}

/// 010 T023: the column is added, every row is NULL, a backup is written; nothing else.
#[test]
fn v7_upgrades_to_v8_with_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = db_path(&dir);
    v7_store(&path);

    let opened = db::open_verified(&path).unwrap();
    assert_eq!(opened.schema_version, 8);
    assert_eq!(setting_count(&opened.conn), 1, "data kept");
    let columns: Vec<String> = opened
        .conn
        .prepare("SELECT name FROM pragma_table_info('channels')")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(columns.iter().any(|c| c == "cannot_play"));
    let judged: i64 = opened
        .conn
        .query_row(
            "SELECT COUNT(*) FROM channels WHERE cannot_play IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(judged, 0, "every row is NULL");
    db::close(opened.conn);

    let backups = backup::list_backups(dir.path());
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].schema_version, 7);
    assert!(backups[0].file_name().starts_with("streamshelf-v7-"));
}

#[test]
fn guide_rows_cascade_and_respect_their_limits() {
    let dir = tempfile::tempdir().unwrap();
    let opened = db::open_verified(&db_path(&dir)).unwrap();
    let conn = &opened.conn;
    conn.execute_batch(
        "INSERT INTO guide_sources (id, name, kind, location, added_at)
             VALUES ('gs_1', 'Guide', 'file', 'g.xml', 't');
         INSERT INTO guide_channels (id, guide_id, channel_id, id_key, display_name, name_key,
                                     name_unique)
             VALUES (1, 'gs_1', 'A', 'a', 'A', 'a', 1);
         INSERT INTO programmes (guide_channel_id, start_at, end_at, title)
             VALUES (1, 's', 'e', 'Show');",
    )
    .unwrap();
    // Names are 1-80 characters; titles at most 200.
    assert!(
        conn.execute(
            "INSERT INTO guide_sources (id, name, kind, location, added_at)
             VALUES ('gs_2', '', 'file', 'g.xml', 't')",
            [],
        )
        .is_err()
    );
    assert!(
        conn.execute(
            "INSERT INTO programmes (guide_channel_id, start_at, title) VALUES (1, 's', ?1)",
            [&"x".repeat(201)],
        )
        .is_err()
    );
    conn.execute("DELETE FROM guide_sources WHERE id = 'gs_1'", [])
        .unwrap();
    let left: i64 = conn
        .query_row(
            "SELECT (SELECT count(*) FROM guide_channels) + (SELECT count(*) FROM programmes)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        left, 0,
        "removing a guide removes its channels and programmes"
    );
}

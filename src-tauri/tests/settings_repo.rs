//! T030 — settings repository (spec FR-018..FR-023, SC-003).

use rusqlite::Connection;
use streamshelf_lib::db::{self, DB_FILE_NAME, settings as repo};
use streamshelf_lib::errors::ErrorCode;
use streamshelf_lib::models::settings::{SettingKey, Settings, SettingsPatch};

fn open(dir: &tempfile::TempDir) -> Connection {
    db::open_verified(&dir.path().join(DB_FILE_NAME))
        .unwrap()
        .conn
}

fn stored(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
        r.get(0)
    })
    .ok()
}

#[test]
fn empty_store_returns_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let conn = open(&dir);
    assert_eq!(repo::load(&conn).unwrap(), Settings::default());
}

#[test]
fn update_round_trips_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let expected = Settings {
        scan_on_startup: false,
        cache_ttl_hours: 72,
        max_concurrent_checks: 4,
        network_timeout_secs: 30,
        keep_playback_history: false,
        scan_notice_acknowledged: true,
        show_channel_logos: true,
        player_volume: 35,
        player_muted: true,
    };
    {
        let mut conn = open(&dir);
        let patch = SettingsPatch {
            scan_on_startup: Some(false),
            cache_ttl_hours: Some(72),
            max_concurrent_checks: Some(4),
            network_timeout_secs: Some(30),
            keep_playback_history: Some(false),
            scan_notice_acknowledged: Some(true),
            show_channel_logos: Some(true),
            player_volume: Some(35),
            player_muted: Some(true),
        };
        assert_eq!(repo::update(&mut conn, &patch).unwrap(), expected);
    }
    let conn = open(&dir);
    assert_eq!(repo::load(&conn).unwrap(), expected, "SC-003");
}

#[test]
fn missing_or_invalid_values_fall_back_per_key() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open(&dir);
    repo::update(
        &mut conn,
        &SettingsPatch {
            cache_ttl_hours: Some(100),
            max_concurrent_checks: Some(16),
            ..Default::default()
        },
    )
    .unwrap();
    // Hand-edit: one out-of-range value, one wrong type, one non-JSON value.
    conn.execute_batch(
        "UPDATE settings SET value = '999' WHERE key = 'max_concurrent_checks';
         INSERT INTO settings (key, value, updated_at) VALUES ('scan_on_startup', '\"yes\"', 't');
         INSERT INTO settings (key, value, updated_at) VALUES ('network_timeout_secs', 'abc', 't');
         INSERT INTO settings (key, value, updated_at) VALUES ('obsolete_key', '1', 't');",
    )
    .unwrap();

    let loaded = repo::load(&conn).unwrap();
    let defaults = Settings::default();
    assert_eq!(loaded.cache_ttl_hours, 100, "valid stored value kept");
    assert_eq!(loaded.max_concurrent_checks, defaults.max_concurrent_checks);
    assert_eq!(loaded.scan_on_startup, defaults.scan_on_startup);
    assert_eq!(loaded.network_timeout_secs, defaults.network_timeout_secs);
}

#[test]
fn invalid_update_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open(&dir);
    let patch = SettingsPatch {
        cache_ttl_hours: Some(48),     // valid
        network_timeout_secs: Some(0), // invalid
        ..Default::default()
    };
    let err = repo::update(&mut conn, &patch).unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert_eq!(err.field, Some(SettingKey::NetworkTimeoutSecs));
    assert_eq!(stored(&conn, "cache_ttl_hours"), None, "nothing written");
    assert_eq!(repo::load(&conn).unwrap(), Settings::default());
}

#[test]
fn multi_key_update_is_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open(&dir);
    // Make the second write fail inside the transaction via a trigger.
    conn.execute_batch(
        "CREATE TRIGGER fail_timeout BEFORE INSERT ON settings
         WHEN NEW.key = 'network_timeout_secs'
         BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
    )
    .unwrap();
    let patch = SettingsPatch {
        cache_ttl_hours: Some(48),
        network_timeout_secs: Some(30),
        ..Default::default()
    };
    let err = repo::update(&mut conn, &patch).unwrap_err();
    assert_eq!(err.code, ErrorCode::Internal);
    assert_eq!(
        stored(&conn, "cache_ttl_hours"),
        None,
        "FR-023: first key rolled back"
    );
}

#[test]
fn scan_notice_acknowledged_defaults_false_and_survives_reset() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open(&dir);
    assert!(!repo::load(&conn).unwrap().scan_notice_acknowledged);
    repo::update(
        &mut conn,
        &SettingsPatch {
            scan_notice_acknowledged: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        stored(&conn, "scan_notice_acknowledged").as_deref(),
        Some("true")
    );
    let reset = repo::reset(&mut conn).unwrap();
    assert!(
        reset.scan_notice_acknowledged,
        "reset keeps the notice answered"
    );
}

#[test]
fn reset_writes_all_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open(&dir);
    repo::update(
        &mut conn,
        &SettingsPatch {
            network_timeout_secs: Some(45),
            scan_on_startup: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(repo::reset(&mut conn).unwrap(), Settings::default());
    assert_eq!(repo::load(&conn).unwrap(), Settings::default());
    for key in SettingKey::ALL {
        assert!(stored(&conn, key.db_key()).is_some(), "{key:?} persisted");
    }
}

/// 004 T015: data-model.md `Settings.showChannelLogos` is off by default, round-trips, and
/// Restore defaults turns it off again.
#[test]
fn show_channel_logos_defaults_off_round_trips_and_resets() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open(&dir);
    assert!(!repo::load(&conn).unwrap().show_channel_logos);
    let on = repo::update(
        &mut conn,
        &SettingsPatch {
            show_channel_logos: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(on.show_channel_logos);
    assert_eq!(stored(&conn, "show_channel_logos").as_deref(), Some("true"));
    assert!(repo::load(&conn).unwrap().show_channel_logos);
    assert!(!repo::reset(&mut conn).unwrap().show_channel_logos);
    assert!(!repo::load(&conn).unwrap().show_channel_logos);
    assert!(SettingKey::ShowChannelLogos.is_bool());
}

/// 005 T005: data-model.md `Settings.playerVolume` (0–100, default 100) and
/// `Settings.playerMuted` (default false) are validated, round-trip and reset.
#[test]
fn player_volume_and_mute_validate_round_trip_and_reset() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open(&dir);
    let loaded = repo::load(&conn).unwrap();
    assert_eq!(loaded.player_volume, 100);
    assert!(!loaded.player_muted);

    for ok in [0, 100] {
        let s = repo::update(
            &mut conn,
            &SettingsPatch {
                player_volume: Some(ok),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(s.player_volume, ok);
    }
    for bad in [-1, 101] {
        let err = repo::update(
            &mut conn,
            &SettingsPatch {
                player_volume: Some(bad),
                player_muted: Some(true),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Validation);
        assert_eq!(err.field, Some(SettingKey::PlayerVolume));
        assert!(err.message.contains('0') && err.message.contains("100"));
    }
    assert!(!repo::load(&conn).unwrap().player_muted, "nothing written");

    repo::update(
        &mut conn,
        &SettingsPatch {
            player_volume: Some(40),
            player_muted: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(stored(&conn, "player_volume").as_deref(), Some("40"));
    assert_eq!(stored(&conn, "player_muted").as_deref(), Some("true"));
    let loaded = repo::load(&conn).unwrap();
    assert_eq!((loaded.player_volume, loaded.player_muted), (40, true));

    let reset = repo::reset(&mut conn).unwrap();
    assert_eq!((reset.player_volume, reset.player_muted), (100, false));
    assert!(!SettingKey::PlayerVolume.is_bool());
    assert!(SettingKey::PlayerMuted.is_bool());
}

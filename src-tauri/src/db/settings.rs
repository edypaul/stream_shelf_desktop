//! Settings repository over the `settings` key/value table (data-model.md → settings).

use rusqlite::{Connection, params};

use crate::errors::AppError;
use crate::models::settings::{SettingKey, SettingValue, Settings, SettingsPatch};

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn parse(key: SettingKey, raw: &str) -> Option<SettingValue> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    if key.is_bool() {
        value.as_bool().map(SettingValue::Bool)
    } else {
        value
            .as_i64()
            .and_then(|i| i32::try_from(i).ok())
            .map(SettingValue::Int)
    }
}

/// Load settings. Missing, unknown-typed, or out-of-range stored values fall back to the
/// default for that key only.
pub fn load(conn: &Connection) -> Result<Settings, AppError> {
    let mut settings = Settings::default();
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (key, raw) = row?;
        let Some(key) = SettingKey::from_db_key(&key) else {
            continue;
        };
        let applied = parse(key, &raw).is_some_and(|v| settings.set_if_valid(key, v));
        if !applied {
            log::warn!(
                "ignoring invalid stored value for setting '{}'",
                key.db_key()
            );
        }
    }
    Ok(settings)
}

fn write_keys(
    conn: &mut Connection,
    settings: &Settings,
    keys: &[SettingKey],
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    let ts = now();
    for key in keys {
        tx.execute(
            "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key.db_key(), settings.get(*key).to_json(), ts],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Merge `patch` over current settings, validate, and write changed keys in one
/// transaction. Nothing is written if validation fails (FR-019, FR-023).
pub fn update(conn: &mut Connection, patch: &SettingsPatch) -> Result<Settings, AppError> {
    let current = load(conn)?;
    let next = current.merge(patch);
    next.validate()?;
    // Persist every key named in the patch, so the stored value is explicit.
    let keys: Vec<SettingKey> = SettingKey::ALL
        .into_iter()
        .filter(|k| patch_has(patch, *k))
        .collect();
    write_keys(conn, &next, &keys)?;
    Ok(next)
}

fn patch_has(patch: &SettingsPatch, key: SettingKey) -> bool {
    match key {
        SettingKey::ScanOnStartup => patch.scan_on_startup.is_some(),
        SettingKey::CacheTtlHours => patch.cache_ttl_hours.is_some(),
        SettingKey::MaxConcurrentChecks => patch.max_concurrent_checks.is_some(),
        SettingKey::NetworkTimeoutSecs => patch.network_timeout_secs.is_some(),
        SettingKey::KeepPlaybackHistory => patch.keep_playback_history.is_some(),
        SettingKey::ScanNoticeAcknowledged => patch.scan_notice_acknowledged.is_some(),
        SettingKey::ShowChannelLogos => patch.show_channel_logos.is_some(),
        SettingKey::PlayerVolume => patch.player_volume.is_some(),
        SettingKey::PlayerMuted => patch.player_muted.is_some(),
    }
}

/// Write all defaults in one transaction. The hidden first-scan acknowledgement is kept,
/// so a reset does not bring the notice back (research.md R9).
pub fn reset(conn: &mut Connection) -> Result<Settings, AppError> {
    let defaults = Settings {
        scan_notice_acknowledged: load(conn)?.scan_notice_acknowledged,
        ..Settings::default()
    };
    write_keys(conn, &defaults, &SettingKey::ALL)?;
    Ok(defaults)
}

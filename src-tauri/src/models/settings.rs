//! User settings: single source of truth for defaults and allowed ranges
//! (data-model.md → Settings; spec FR-018, FR-019).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::errors::AppError;

/// Identifies one setting. Serialized in camelCase to match `Settings` fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SettingKey {
    ScanOnStartup,
    CacheTtlHours,
    MaxConcurrentChecks,
    NetworkTimeoutSecs,
    KeepPlaybackHistory,
    /// Hidden: the first-scan notice was answered (data-model.md
    /// `Settings.scanNoticeAcknowledged`, research.md R9).
    ScanNoticeAcknowledged,
    /// 004 data-model.md `Settings.showChannelLogos` (FR-020).
    ShowChannelLogos,
    /// Hidden: 005 data-model.md `Settings.playerVolume` (FR-007).
    PlayerVolume,
    /// Hidden: 005 data-model.md `Settings.playerMuted` (FR-007).
    PlayerMuted,
}

impl SettingKey {
    pub const ALL: [SettingKey; 9] = [
        SettingKey::ScanOnStartup,
        SettingKey::CacheTtlHours,
        SettingKey::MaxConcurrentChecks,
        SettingKey::NetworkTimeoutSecs,
        SettingKey::KeepPlaybackHistory,
        SettingKey::ScanNoticeAcknowledged,
        SettingKey::ShowChannelLogos,
        SettingKey::PlayerVolume,
        SettingKey::PlayerMuted,
    ];

    /// Key stored in the `settings` table (data-model.md `settings.key`).
    pub fn db_key(self) -> &'static str {
        match self {
            Self::ScanOnStartup => "scan_on_startup",
            Self::CacheTtlHours => "cache_ttl_hours",
            Self::MaxConcurrentChecks => "max_concurrent_checks",
            Self::NetworkTimeoutSecs => "network_timeout_secs",
            Self::KeepPlaybackHistory => "keep_playback_history",
            Self::ScanNoticeAcknowledged => "scan_notice_acknowledged",
            Self::ShowChannelLogos => "show_channel_logos",
            Self::PlayerVolume => "player_volume",
            Self::PlayerMuted => "player_muted",
        }
    }

    pub fn from_db_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.db_key() == key)
    }

    /// `(min, max, message)` for integer settings; `None` for booleans.
    fn range(self) -> Option<(i32, i32, &'static str)> {
        match self {
            Self::CacheTtlHours => {
                Some((1, 168, "Check freshness must be between 1 and 168 hours."))
            }
            Self::MaxConcurrentChecks => {
                Some((1, 32, "Maximum concurrent checks must be between 1 and 32."))
            }
            Self::NetworkTimeoutSecs => {
                Some((2, 60, "Network timeout must be between 2 and 60 seconds."))
            }
            Self::PlayerVolume => Some((0, 100, "Volume must be between 0 and 100.")),
            Self::ScanOnStartup
            | Self::KeepPlaybackHistory
            | Self::ScanNoticeAcknowledged
            | Self::ShowChannelLogos
            | Self::PlayerMuted => None,
        }
    }

    /// Validate an integer value for this key.
    pub fn validate_int(self, value: i32) -> Result<(), AppError> {
        match self.range() {
            Some((min, max, _)) if (min..=max).contains(&value) => Ok(()),
            Some((_, _, msg)) => Err(AppError::validation(self, msg)),
            None => Err(AppError::validation(self, "This setting is not a number.")),
        }
    }

    pub fn is_bool(self) -> bool {
        self.range().is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Settings {
    pub scan_on_startup: bool,
    pub cache_ttl_hours: i32,
    pub max_concurrent_checks: i32,
    pub network_timeout_secs: i32,
    pub keep_playback_history: bool,
    pub scan_notice_acknowledged: bool,
    /// Off by default: no logo is downloaded until the user turns this on (FR-020).
    pub show_channel_logos: bool,
    /// Player volume, 0–100 (FR-007). Not shown on the Settings page.
    pub player_volume: i32,
    /// Player mute (FR-007). Not shown on the Settings page.
    pub player_muted: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scan_on_startup: true,
            cache_ttl_hours: 24,
            max_concurrent_checks: 8,
            network_timeout_secs: 10,
            keep_playback_history: true,
            scan_notice_acknowledged: false,
            show_channel_logos: false,
            player_volume: 100,
            player_muted: false,
        }
    }
}

/// Partial update: only present fields change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct SettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub scan_on_startup: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cache_ttl_hours: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub max_concurrent_checks: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub network_timeout_secs: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub keep_playback_history: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub scan_notice_acknowledged: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub show_channel_logos: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub player_volume: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub player_muted: Option<bool>,
}

/// A single setting value, used for per-key persistence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingValue {
    Bool(bool),
    Int(i32),
}

impl SettingValue {
    pub fn to_json(self) -> String {
        match self {
            Self::Bool(b) => b.to_string(),
            Self::Int(i) => i.to_string(),
        }
    }
}

impl Settings {
    pub fn get(&self, key: SettingKey) -> SettingValue {
        match key {
            SettingKey::ScanOnStartup => SettingValue::Bool(self.scan_on_startup),
            SettingKey::CacheTtlHours => SettingValue::Int(self.cache_ttl_hours),
            SettingKey::MaxConcurrentChecks => SettingValue::Int(self.max_concurrent_checks),
            SettingKey::NetworkTimeoutSecs => SettingValue::Int(self.network_timeout_secs),
            SettingKey::KeepPlaybackHistory => SettingValue::Bool(self.keep_playback_history),
            SettingKey::ScanNoticeAcknowledged => SettingValue::Bool(self.scan_notice_acknowledged),
            SettingKey::ShowChannelLogos => SettingValue::Bool(self.show_channel_logos),
            SettingKey::PlayerVolume => SettingValue::Int(self.player_volume),
            SettingKey::PlayerMuted => SettingValue::Bool(self.player_muted),
        }
    }

    /// Set `key` from a stored value if it has the right type and is in range.
    /// Returns `false` (leaving the current value) otherwise.
    pub fn set_if_valid(&mut self, key: SettingKey, value: SettingValue) -> bool {
        match (key, value) {
            (SettingKey::ScanOnStartup, SettingValue::Bool(b)) => self.scan_on_startup = b,
            (SettingKey::KeepPlaybackHistory, SettingValue::Bool(b)) => {
                self.keep_playback_history = b
            }
            (SettingKey::ScanNoticeAcknowledged, SettingValue::Bool(b)) => {
                self.scan_notice_acknowledged = b
            }
            (SettingKey::ShowChannelLogos, SettingValue::Bool(b)) => self.show_channel_logos = b,
            (SettingKey::PlayerMuted, SettingValue::Bool(b)) => self.player_muted = b,
            (k, SettingValue::Int(i)) if !k.is_bool() && k.validate_int(i).is_ok() => match k {
                SettingKey::CacheTtlHours => self.cache_ttl_hours = i,
                SettingKey::MaxConcurrentChecks => self.max_concurrent_checks = i,
                SettingKey::NetworkTimeoutSecs => self.network_timeout_secs = i,
                SettingKey::PlayerVolume => self.player_volume = i,
                _ => unreachable!("boolean keys handled above"),
            },
            _ => return false,
        }
        true
    }

    /// Apply `patch` over `self` without validating.
    pub fn merge(&self, patch: &SettingsPatch) -> Settings {
        Settings {
            scan_on_startup: patch.scan_on_startup.unwrap_or(self.scan_on_startup),
            cache_ttl_hours: patch.cache_ttl_hours.unwrap_or(self.cache_ttl_hours),
            max_concurrent_checks: patch
                .max_concurrent_checks
                .unwrap_or(self.max_concurrent_checks),
            network_timeout_secs: patch
                .network_timeout_secs
                .unwrap_or(self.network_timeout_secs),
            keep_playback_history: patch
                .keep_playback_history
                .unwrap_or(self.keep_playback_history),
            scan_notice_acknowledged: patch
                .scan_notice_acknowledged
                .unwrap_or(self.scan_notice_acknowledged),
            show_channel_logos: patch.show_channel_logos.unwrap_or(self.show_channel_logos),
            player_volume: patch.player_volume.unwrap_or(self.player_volume),
            player_muted: patch.player_muted.unwrap_or(self.player_muted),
        }
    }

    /// Validate every field; the first failure is returned with its `field`.
    pub fn validate(&self) -> Result<(), AppError> {
        for key in SettingKey::ALL {
            if let SettingValue::Int(i) = self.get(key) {
                key.validate_int(i)?;
            }
        }
        Ok(())
    }

    /// Keys whose value differs between `self` and `other`.
    pub fn changed_keys(&self, other: &Settings) -> Vec<SettingKey> {
        SettingKey::ALL
            .into_iter()
            .filter(|k| self.get(*k) != other.get(*k))
            .collect()
    }
}

// T029
#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::ErrorCode;

    #[test]
    fn defaults_match_data_model() {
        let d = Settings::default();
        assert!(d.scan_on_startup);
        assert_eq!(d.cache_ttl_hours, 24);
        assert_eq!(d.max_concurrent_checks, 8);
        assert_eq!(d.network_timeout_secs, 10);
        assert!(d.keep_playback_history);
        assert!(!d.scan_notice_acknowledged);
        assert!(!d.show_channel_logos);
        assert_eq!(d.player_volume, 100);
        assert!(!d.player_muted);
        assert!(d.validate().is_ok());
    }

    fn with(key: SettingKey, value: i32) -> Settings {
        let mut s = Settings::default();
        match key {
            SettingKey::CacheTtlHours => s.cache_ttl_hours = value,
            SettingKey::MaxConcurrentChecks => s.max_concurrent_checks = value,
            SettingKey::NetworkTimeoutSecs => s.network_timeout_secs = value,
            SettingKey::PlayerVolume => s.player_volume = value,
            _ => unreachable!(),
        }
        s
    }

    #[test]
    fn bounds_are_inclusive_and_neighbours_rejected() {
        for (key, min, max) in [
            (SettingKey::CacheTtlHours, 1, 168),
            (SettingKey::MaxConcurrentChecks, 1, 32),
            (SettingKey::NetworkTimeoutSecs, 2, 60),
            (SettingKey::PlayerVolume, 0, 100),
        ] {
            assert!(with(key, min).validate().is_ok(), "{key:?} min");
            assert!(with(key, max).validate().is_ok(), "{key:?} max");
            for bad in [min - 1, max + 1] {
                let err = with(key, bad).validate().unwrap_err();
                assert_eq!(err.code, ErrorCode::Validation);
                assert_eq!(err.field, Some(key));
                assert!(
                    err.message.contains(&min.to_string())
                        && err.message.contains(&max.to_string()),
                    "message must name the range: {}",
                    err.message
                );
            }
        }
    }

    #[test]
    fn merge_applies_only_present_fields() {
        let base = Settings::default();
        let patch = SettingsPatch {
            network_timeout_secs: Some(30),
            keep_playback_history: Some(false),
            ..Default::default()
        };
        let merged = base.merge(&patch);
        assert_eq!(merged.network_timeout_secs, 30);
        assert!(!merged.keep_playback_history);
        assert_eq!(merged.cache_ttl_hours, base.cache_ttl_hours);
        assert_eq!(
            base.changed_keys(&merged),
            vec![
                SettingKey::NetworkTimeoutSecs,
                SettingKey::KeepPlaybackHistory
            ]
        );
    }

    #[test]
    fn scan_notice_acknowledged_patches_and_round_trips() {
        let patch: SettingsPatch =
            serde_json::from_str(r#"{"scanNoticeAcknowledged": true}"#).unwrap();
        let merged = Settings::default().merge(&patch);
        assert!(merged.scan_notice_acknowledged);
        assert_eq!(
            Settings::default().changed_keys(&merged),
            vec![SettingKey::ScanNoticeAcknowledged]
        );
        assert!(SettingKey::ScanNoticeAcknowledged.is_bool());
    }

    #[test]
    fn patch_deserializes_from_partial_camel_case_json() {
        let patch: SettingsPatch = serde_json::from_str(r#"{"cacheTtlHours": 48}"#).unwrap();
        assert_eq!(patch.cache_ttl_hours, Some(48));
        assert_eq!(patch.scan_on_startup, None);
    }

    #[test]
    fn set_if_valid_rejects_wrong_type_and_out_of_range() {
        let mut s = Settings::default();
        assert!(!s.set_if_valid(SettingKey::ScanOnStartup, SettingValue::Int(1)));
        assert!(!s.set_if_valid(SettingKey::NetworkTimeoutSecs, SettingValue::Int(0)));
        assert!(!s.set_if_valid(SettingKey::CacheTtlHours, SettingValue::Bool(true)));
        assert_eq!(s, Settings::default());
        assert!(s.set_if_valid(SettingKey::NetworkTimeoutSecs, SettingValue::Int(5)));
        assert_eq!(s.network_timeout_secs, 5);
    }

    #[test]
    fn db_keys_round_trip() {
        for key in SettingKey::ALL {
            assert_eq!(SettingKey::from_db_key(key.db_key()), Some(key));
        }
        assert_eq!(SettingKey::from_db_key("unknown"), None);
    }
}

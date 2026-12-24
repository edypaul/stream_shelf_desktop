//! Scan status and event payloads (data-model.md → Scan, in-memory ScanStatus;
//! contracts/events.md). Event payloads carry `v: 1`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::channel::HealthStatus;
use super::health::{CannotPlay, FailureKind, HealthReason};

/// Event payload version (contracts/events.md).
pub const EVENT_VERSION: u8 = 1;

/// Tauri event names (contracts/events.md).
pub const SCAN_STATUS_EVENT: &str = "scan-status";
pub const CHANNEL_HEALTH_EVENT: &str = "channel-health-updated";

/// Most updates in one `channel-health-updated` event.
pub const MAX_UPDATES_PER_EVENT: usize = 200;

/// Notice after a scan that found nothing due (FR-014).
pub const NOTICE_NOTHING_DUE: &str = "All channels were checked recently.";
pub const NOTICE_OFFLINE: &str = "No internet connection — health was not changed.";
pub const NOTICE_STOPPED: &str = "Check stopped. Results so far were kept.";
pub const NOTICE_FAILED: &str = "The check could not finish. Try again later.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScanTrigger {
    Startup,
    Manual,
}

impl ScanTrigger {
    pub fn as_db(self) -> &'static str {
        match self {
            Self::Startup => "startup",
            Self::Manual => "manual",
        }
    }

    pub fn parse(s: &str) -> Self {
        if s == "startup" {
            Self::Startup
        } else {
            Self::Manual
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScanState {
    Idle,
    Running,
    Stopping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScanPhase {
    RefreshingCatalogs,
    Checking,
}

/// data-model.md `Scan.outcome`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScanOutcome {
    Running,
    Finished,
    Stopped,
    Offline,
    Failed,
}

impl ScanOutcome {
    pub const ALL: [ScanOutcome; 5] = [
        Self::Running,
        Self::Finished,
        Self::Stopped,
        Self::Offline,
        Self::Failed,
    ];

    pub fn as_db(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Finished => "finished",
            Self::Stopped => "stopped",
            Self::Offline => "offline",
            Self::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|o| o.as_db() == s)
            .unwrap_or(Self::Failed)
    }
}

/// One stored scan (data-model.md `Scan.*`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ScanSummary {
    pub started_at: String,
    pub ended_at: Option<String>,
    pub trigger: ScanTrigger,
    pub outcome: ScanOutcome,
    pub checked: u32,
    pub healthy: u32,
    pub degraded: u32,
    pub unavailable: u32,
    pub catalogs_refreshed: u32,
    pub catalogs_failed: u32,
}

/// Live scan snapshot (contracts/commands.md `ScanStatus`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ScanStatus {
    pub state: ScanState,
    pub trigger: Option<ScanTrigger>,
    pub phase: Option<ScanPhase>,
    pub started_at: Option<String>,
    /// Streams to check in this scan.
    pub due: u32,
    pub checked: u32,
    pub healthy: u32,
    pub degraded: u32,
    pub unavailable: u32,
    pub notice: Option<String>,
    pub last_scan: Option<ScanSummary>,
}

impl ScanStatus {
    pub fn idle(last_scan: Option<ScanSummary>) -> Self {
        Self {
            state: ScanState::Idle,
            trigger: None,
            phase: None,
            started_at: None,
            due: 0,
            checked: 0,
            healthy: 0,
            degraded: 0,
            unavailable: 0,
            notice: None,
            last_scan,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ScanStatusEvent {
    #[ts(type = "1")]
    pub v: u8,
    pub status: ScanStatus,
}

impl ScanStatusEvent {
    pub fn new(status: ScanStatus) -> Self {
        Self {
            v: EVENT_VERSION,
            status,
        }
    }
}

/// One channel's new health, or a transient `checking` marker (contracts/events.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChannelHealthUpdate {
    pub channel_id: String,
    pub health: HealthStatus,
    pub last_checked_at: Option<String>,
    pub reason: Option<HealthReason>,
    pub failure_kind: Option<FailureKind>,
    /// 010 research.md R10: why a channel whose check passed can't be played here.
    pub cannot_play: Option<CannotPlay>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ChannelHealthUpdatedEvent {
    #[ts(type = "1")]
    pub v: u8,
    pub updates: Vec<ChannelHealthUpdate>,
}

impl ChannelHealthUpdatedEvent {
    pub fn new(updates: Vec<ChannelHealthUpdate>) -> Self {
        Self {
            v: EVENT_VERSION,
            updates,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_carry_version_one_and_camel_case() {
        let json = serde_json::to_value(ScanStatusEvent::new(ScanStatus::idle(None))).unwrap();
        assert_eq!(json["v"], 1);
        assert_eq!(json["status"]["state"], "idle");
        assert!(json["status"].get("lastScan").is_some());

        let ev = ChannelHealthUpdatedEvent::new(vec![ChannelHealthUpdate {
            channel_id: "ch_1".into(),
            health: HealthStatus::Checking,
            last_checked_at: None,
            reason: None,
            failure_kind: Some(FailureKind::Temporary),
            cannot_play: Some(CannotPlay::VideoHevc),
        }]);
        let json = serde_json::to_value(ev).unwrap();
        assert_eq!(json["v"], 1);
        assert_eq!(json["updates"][0]["channelId"], "ch_1");
        assert_eq!(json["updates"][0]["health"], "checking");
        assert_eq!(json["updates"][0]["cannotPlay"], "video_hevc");
    }

    #[test]
    fn outcome_round_trips() {
        for o in ScanOutcome::ALL {
            assert_eq!(ScanOutcome::parse(o.as_db()), o);
        }
    }
}

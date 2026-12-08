//! Playback types shared with the webview (contracts/commands.md "Types"), exported with
//! ts-rs. No stream address appears in any of them (FR-015). No Tauri types here
//! (constitution Principle V).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::channel::HealthStatus;
use super::health::HealthReason;

/// data-model.md `PlaybackKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PlaybackKind {
    Hls,
    /// MP4 or WebM served by byte ranges.
    Progressive,
}

impl PlaybackKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hls => "hls",
            Self::Progressive => "progressive",
        }
    }
}

/// data-model.md `PlaybackFailure`: the fixed list of reasons (FR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PlaybackFailure {
    Unsupported,
    Protected,
    Refused,
    NotFound,
    BlockedAddress,
    /// The server's name wasn't found or it refused the connection (007 research.md R12).
    Unreachable,
    NoAnswer,
    StreamStopped,
    Offline,
}

impl PlaybackFailure {
    /// Code written to logs (research.md R13).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Protected => "protected",
            Self::Refused => "refused",
            Self::NotFound => "not_found",
            Self::BlockedAddress => "blocked_address",
            Self::Unreachable => "unreachable",
            Self::NoAnswer => "no_answer",
            Self::StreamStopped => "stream_stopped",
            Self::Offline => "offline",
        }
    }
}

/// The channel as the player shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlayerChannel {
    pub id: String,
    pub name: String,
    pub health_status: HealthStatus,
    pub last_checked_at: Option<String>,
    pub health_reason: Option<HealthReason>,
    pub has_logo: bool,
    /// 006: a playlist entry no turned-on source lists, played from its saved address
    /// (research.md R12). The player shows "Not in your sources" instead of health and offers
    /// no Check again or Add to playlist. False on every Phase 5 path.
    pub not_in_sources: bool,
}

/// Result of `start_playback`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum PlaybackStart {
    /// A session exists; `src` is the stream-scheme URL of resource 0.
    #[serde(rename_all = "camelCase")]
    Ready {
        /// 32 hex characters (data-model.md `PlaybackSession.id`).
        session_id: String,
        kind: PlaybackKind,
        src: String,
        channel: PlayerChannel,
    },
    /// No session remains.
    Failed {
        failure: PlaybackFailure,
        channel: PlayerChannel,
    },
}

/// One Recently Played row (data-model.md "Recently Played entry").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecentEntry {
    /// Opaque: `re_` + 32 hex characters, stable for a stream (007 research.md R13). The
    /// stream key itself never reaches the webview.
    pub id: String,
    /// `None`: no turned-on source lists the stream any more ("No longer available").
    pub channel_id: Option<String>,
    pub name: String,
    pub last_played_at: String,
    pub country_name: Option<String>,
    pub has_logo: bool,
    pub health_status: Option<HealthStatus>,
    pub last_checked_at: Option<String>,
    pub health_reason: Option<HealthReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecentPage {
    pub total: u32,
    pub offset: u32,
    pub items: Vec<RecentEntry>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_codes_match_serde_names() {
        for f in [
            PlaybackFailure::Unsupported,
            PlaybackFailure::Protected,
            PlaybackFailure::Refused,
            PlaybackFailure::NotFound,
            PlaybackFailure::BlockedAddress,
            PlaybackFailure::Unreachable,
            PlaybackFailure::NoAnswer,
            PlaybackFailure::StreamStopped,
            PlaybackFailure::Offline,
        ] {
            assert_eq!(
                serde_json::to_string(&f).unwrap(),
                format!("\"{}\"", f.as_str())
            );
        }
        for k in [PlaybackKind::Hls, PlaybackKind::Progressive] {
            assert_eq!(
                serde_json::to_string(&k).unwrap(),
                format!("\"{}\"", k.as_str())
            );
        }
    }

    #[test]
    fn start_result_is_tagged_by_status() {
        let channel = PlayerChannel {
            id: "c".into(),
            name: "N".into(),
            health_status: HealthStatus::Unknown,
            last_checked_at: None,
            health_reason: None,
            has_logo: false,
            not_in_sources: false,
        };
        let failed = PlaybackStart::Failed {
            failure: PlaybackFailure::NotFound,
            channel,
        };
        let json = serde_json::to_value(&failed).unwrap();
        assert_eq!(json["status"], "failed");
        assert_eq!(json["failure"], "not_found");
        assert_eq!(json["channel"]["healthStatus"], "unknown");
    }
}

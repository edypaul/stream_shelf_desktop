//! Health check types (data-model.md → Channel health fields, HealthCheck; research.md R4).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::channel::HealthStatus;

/// Whether a failure is likely to pass (data-model.md `Channel.failureKind`, FR-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FailureKind {
    Temporary,
    Confirmed,
}

impl FailureKind {
    pub fn as_db(self) -> &'static str {
        match self {
            Self::Temporary => "temporary",
            Self::Confirmed => "confirmed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "temporary" => Some(Self::Temporary),
            "confirmed" => Some(Self::Confirmed),
            _ => None,
        }
    }
}

/// The stage at which a check failed (research.md R3; data-model.md `HealthCheck.stage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CheckStage {
    Address,
    Safety,
    Response,
    Media,
    Sample,
}

impl CheckStage {
    pub const ALL: [CheckStage; 5] = [
        Self::Address,
        Self::Safety,
        Self::Response,
        Self::Media,
        Self::Sample,
    ];

    pub fn as_db(self) -> &'static str {
        match self {
            Self::Address => "address",
            Self::Safety => "safety",
            Self::Response => "response",
            Self::Media => "media",
            Self::Sample => "sample",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_db() == s)
    }
}

/// Reason code for a check result (research.md R4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HealthReason {
    NotFound,
    AccessDenied,
    HttpError,
    RateLimited,
    ServerError,
    Timeout,
    ConnectionFailed,
    DnsFailed,
    BlockedAddress,
    TooManyRedirects,
    InvalidAddress,
    NotMedia,
    UnsupportedFormat,
    Protected,
    Slow,
    RecentlyUnreachable,
}

impl HealthReason {
    pub const ALL: [HealthReason; 16] = [
        Self::NotFound,
        Self::AccessDenied,
        Self::HttpError,
        Self::RateLimited,
        Self::ServerError,
        Self::Timeout,
        Self::ConnectionFailed,
        Self::DnsFailed,
        Self::BlockedAddress,
        Self::TooManyRedirects,
        Self::InvalidAddress,
        Self::NotMedia,
        Self::UnsupportedFormat,
        Self::Protected,
        Self::Slow,
        Self::RecentlyUnreachable,
    ];

    pub fn as_db(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::AccessDenied => "access_denied",
            Self::HttpError => "http_error",
            Self::RateLimited => "rate_limited",
            Self::ServerError => "server_error",
            Self::Timeout => "timeout",
            Self::ConnectionFailed => "connection_failed",
            Self::DnsFailed => "dns_failed",
            Self::BlockedAddress => "blocked_address",
            Self::TooManyRedirects => "too_many_redirects",
            Self::InvalidAddress => "invalid_address",
            Self::NotMedia => "not_media",
            Self::UnsupportedFormat => "unsupported_format",
            Self::Protected => "protected",
            Self::Slow => "slow",
            Self::RecentlyUnreachable => "recently_unreachable",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_db() == s)
    }

    /// Plain-language text (research.md R4 "User text").
    pub fn user_text(self) -> &'static str {
        match self {
            Self::NotFound => "Stream not found",
            Self::AccessDenied => "Access denied (may be region-restricted)",
            Self::HttpError => "The server refused the request",
            Self::RateLimited => "The server is busy",
            Self::ServerError => "Server error",
            Self::Timeout => "Timed out",
            Self::ConnectionFailed => "Couldn't connect",
            Self::DnsFailed => "Server not found",
            Self::BlockedAddress => "Blocked: local network address",
            Self::TooManyRedirects => "Too many redirects",
            Self::InvalidAddress => "Invalid stream address",
            Self::NotMedia => "Not a video stream",
            Self::UnsupportedFormat => "Unsupported stream format",
            Self::Protected => "Protected stream",
            Self::Slow => "Slow to respond",
            Self::RecentlyUnreachable => "Recently unreachable",
        }
    }

    /// Failure kind, or `None` for the Unstable reasons (research.md R4 "Kind").
    pub fn kind(self) -> Option<FailureKind> {
        match self {
            Self::RateLimited
            | Self::ServerError
            | Self::Timeout
            | Self::ConnectionFailed
            | Self::DnsFailed => Some(FailureKind::Temporary),
            Self::Slow | Self::RecentlyUnreachable => None,
            _ => Some(FailureKind::Confirmed),
        }
    }
}

/// 010 data-model.md `CannotPlay`: why a channel whose check passed can't be played in the
/// built-in player (research.md R8, R10). Health is computed as before; this only labels it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CannotPlay {
    Dash,
    Flv,
    VideoHevc,
    VideoMpeg2,
    VideoMpeg4,
    VideoOther,
    Protected,
}

impl CannotPlay {
    pub const ALL: [CannotPlay; 7] = [
        Self::Dash,
        Self::Flv,
        Self::VideoHevc,
        Self::VideoMpeg2,
        Self::VideoMpeg4,
        Self::VideoOther,
        Self::Protected,
    ];

    pub fn as_db(self) -> &'static str {
        match self {
            Self::Dash => "dash",
            Self::Flv => "flv",
            Self::VideoHevc => "video_hevc",
            Self::VideoMpeg2 => "video_mpeg2",
            Self::VideoMpeg4 => "video_mpeg4",
            Self::VideoOther => "video_other",
            Self::Protected => "protected",
        }
    }

    /// `None` for unknown codes, which count as playable.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_db() == s)
    }

    /// The stored column value (NULL or a code).
    pub fn from_db(value: Option<String>) -> Option<Self> {
        value.as_deref().and_then(Self::parse)
    }

    /// The reason line in channel details (research.md R10).
    pub fn user_text(self) -> &'static str {
        match self {
            Self::Dash => "DASH stream",
            Self::Flv => "FLV stream",
            Self::VideoHevc => "Uses H.265 (HEVC) video",
            Self::VideoMpeg2 => "Uses MPEG-2 video",
            Self::VideoMpeg4 => "Uses MPEG-4 video",
            Self::VideoOther => "Uses a video format StreamShelf can't play",
            Self::Protected => "Protected stream",
        }
    }
}

/// Which channels a list shows (contracts/commands.md `HealthFilter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HealthFilter {
    /// Working and Unstable that can be played here.
    #[default]
    Playable,
    All,
    Unavailable,
    Unknown,
    /// 010 research.md R9: Working and Unstable that can't be played here.
    CannotPlay,
}

impl HealthFilter {
    /// SQL condition on `c.health_status` (and `c.cannot_play`), or `None` for every channel.
    pub fn sql(self) -> Option<&'static str> {
        match self {
            Self::Playable => {
                Some("c.health_status IN ('healthy', 'degraded') AND c.cannot_play IS NULL")
            }
            Self::CannotPlay => {
                Some("c.health_status IN ('healthy', 'degraded') AND c.cannot_play IS NOT NULL")
            }
            Self::All => None,
            Self::Unavailable => Some("c.health_status = 'unavailable'"),
            Self::Unknown => Some("c.health_status IN ('unknown', 'checking')"),
        }
    }
}

/// One stored check (data-model.md `HealthCheck.*`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HealthCheckEntry {
    pub checked_at: String,
    pub status: HealthStatus,
    pub stage: Option<CheckStage>,
    pub reason: Option<HealthReason>,
    pub failure_kind: Option<FailureKind>,
    pub duration_ms: u32,
}

/// Channel counts per health for one source (data-model.md `Source.healthTotals`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HealthTotals {
    pub healthy: u32,
    pub degraded: u32,
    pub unavailable: u32,
    pub unknown: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_has_text_and_the_r4_kind() {
        use HealthReason::*;
        let temporary = [
            RateLimited,
            ServerError,
            Timeout,
            ConnectionFailed,
            DnsFailed,
        ];
        let unstable = [Slow, RecentlyUnreachable];
        for r in HealthReason::ALL {
            assert!(!r.user_text().is_empty(), "{r:?}");
            assert_eq!(HealthReason::parse(r.as_db()), Some(r));
            let expected = if temporary.contains(&r) {
                Some(FailureKind::Temporary)
            } else if unstable.contains(&r) {
                None
            } else {
                Some(FailureKind::Confirmed)
            };
            assert_eq!(r.kind(), expected, "{r:?}");
            assert_eq!(serde_json::to_value(r).unwrap(), r.as_db());
        }
    }

    #[test]
    fn wording_never_promises_too_much() {
        for r in HealthReason::ALL {
            let t = r.user_text().to_lowercase();
            for word in ["guaranteed", "live", "online"] {
                assert!(!t.contains(word), "{r:?}: {t}");
            }
        }
    }

    #[test]
    fn stage_and_kind_round_trip() {
        for s in CheckStage::ALL {
            assert_eq!(CheckStage::parse(s.as_db()), Some(s));
        }
        for k in [FailureKind::Temporary, FailureKind::Confirmed] {
            assert_eq!(FailureKind::parse(k.as_db()), Some(k));
        }
    }

    /// 010 T006: playability codes match their serde names, round-trip, and have text.
    #[test]
    fn cannot_play_codes_round_trip_and_have_text() {
        for c in CannotPlay::ALL {
            assert_eq!(serde_json::to_value(c).unwrap(), c.as_db());
            assert_eq!(CannotPlay::parse(c.as_db()), Some(c));
            assert!(!c.user_text().is_empty());
        }
        assert_eq!(CannotPlay::parse("something_new"), None);
        assert_eq!(CannotPlay::VideoHevc.user_text(), "Uses H.265 (HEVC) video");
    }
}

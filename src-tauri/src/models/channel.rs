//! Channel types (data-model.md → Channel; contracts/commands.md).
//!
//! Phase 2 never sends `streamUrl` or `logoUrl` to the webview (contracts security notes).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::health::{CannotPlay, FailureKind, HealthCheckEntry, HealthReason};

/// Fixed genre set (data-model.md `channel_genres.genre`; product spec §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Genre {
    News,
    Sports,
    Movies,
    Entertainment,
    Kids,
    Music,
    Documentary,
    General,
    Other,
}

impl Genre {
    pub const ALL: [Genre; 9] = [
        Self::News,
        Self::Sports,
        Self::Movies,
        Self::Entertainment,
        Self::Kids,
        Self::Music,
        Self::Documentary,
        Self::General,
        Self::Other,
    ];

    /// English display label, as the webview shows it; part of the search text.
    pub fn label(self) -> &'static str {
        match self {
            Self::News => "News",
            Self::Sports => "Sports",
            Self::Movies => "Movies",
            Self::Entertainment => "Entertainment",
            Self::Kids => "Kids",
            Self::Music => "Music",
            Self::Documentary => "Documentary",
            Self::General => "General",
            Self::Other => "Other",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::News => "news",
            Self::Sports => "sports",
            Self::Movies => "movies",
            Self::Entertainment => "entertainment",
            Self::Kids => "kids",
            Self::Music => "music",
            Self::Documentary => "documentary",
            Self::General => "general",
            Self::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.as_str() == s)
    }
}

/// data-model.md `Channel.healthStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HealthStatus {
    Unknown,
    Checking,
    Healthy,
    Degraded,
    Unavailable,
}

impl HealthStatus {
    pub fn parse(s: &str) -> Self {
        match s {
            "checking" => Self::Checking,
            "healthy" => Self::Healthy,
            "degraded" => Self::Degraded,
            "unavailable" => Self::Unavailable,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Language {
    /// ISO 639-1 code, or ISO 639-2/T where no 639-1 code exists.
    pub code: String,
    /// English name.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChannelSummary {
    pub id: String,
    /// Cleaned display name (data-model.md `Channel.name`).
    pub name: String,
    /// Quality badge, e.g. "HD" (data-model.md `Channel.quality`).
    pub quality: Option<String>,
    /// Known notes, e.g. "Geo-blocked" (data-model.md `Channel.notes`).
    pub notes: Vec<String>,
    pub country_code: Option<String>,
    pub country_name: Option<String>,
    pub languages: Vec<Language>,
    pub genres: Vec<Genre>,
    pub health_status: HealthStatus,
    /// data-model.md `Channel.lastCheckedAt`.
    pub last_checked_at: Option<String>,
    /// data-model.md `Channel.healthReason` (stored in `last_error`).
    pub health_reason: Option<HealthReason>,
    /// data-model.md `Channel.failureKind`.
    pub failure_kind: Option<FailureKind>,
    /// 010 research.md R10: why a channel whose check passed can't be played here.
    pub cannot_play: Option<CannotPlay>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChannelDetail {
    #[serde(flatten)]
    #[ts(flatten)]
    pub summary: ChannelSummary,
    pub original_name: String,
    pub group_title: Option<String>,
    pub epg_id: Option<String>,
    /// `scheme://host` only, never the full URL (FR-028).
    pub stream_host: String,
    pub source_id: String,
    pub source_name: String,
    /// Other sources holding the same stream (FR-019).
    pub same_stream_source_count: u32,
    pub created_at: String,
    pub updated_at: String,
    /// data-model.md `Channel.nextCheckAt`: computed, `None` when the source is off.
    pub next_check_at: Option<String>,
    /// Newest first, at most 5 (data-model.md `HealthCheck`).
    pub recent_checks: Vec<HealthCheckEntry>,
    /// 004: every turned-on source holding the stream, the primary's source first, then by
    /// source name (contracts/commands.md `get_channel`).
    pub sources: Vec<ChannelSourceRef>,
    /// 004: a logo address is stored (the address itself is never sent).
    pub has_logo: bool,
}

/// One source that holds a channel's stream (004 contracts/commands.md `ChannelSourceRef`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChannelSourceRef {
    pub source_id: String,
    pub source_name: String,
    /// e.g. "User-provided", "Imported from news.m3u".
    pub attribution: String,
    pub user_provided: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChannelPage {
    pub total: u32,
    pub offset: u32,
    pub items: Vec<ChannelSummary>,
    /// The source's channels not matched by the filter (FR-022).
    pub hidden_count: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genre_round_trips_through_text() {
        for g in Genre::ALL {
            assert_eq!(Genre::parse(g.as_str()), Some(g));
        }
        assert_eq!(Genre::parse("bogus"), None);
    }

    #[test]
    fn detail_flattens_summary_and_has_no_url_fields() {
        let detail = ChannelDetail {
            summary: ChannelSummary {
                id: "ch_1".into(),
                name: "CNN".into(),
                quality: Some("HD".into()),
                notes: vec![],
                country_code: Some("US".into()),
                country_name: Some("United States".into()),
                languages: vec![],
                genres: vec![Genre::News],
                health_status: HealthStatus::Unknown,
                last_checked_at: None,
                health_reason: None,
                failure_kind: None,
                cannot_play: None,
            },
            original_name: "CNN HD".into(),
            group_title: None,
            epg_id: None,
            stream_host: "https://live.example.com".into(),
            source_id: "src_1".into(),
            source_name: "news".into(),
            same_stream_source_count: 0,
            created_at: "t".into(),
            updated_at: "t".into(),
            next_check_at: None,
            recent_checks: vec![],
            sources: vec![ChannelSourceRef {
                source_id: "src_1".into(),
                source_name: "news".into(),
                attribution: "User-provided".into(),
                user_provided: true,
            }],
            has_logo: true,
        };
        let json = serde_json::to_value(&detail).unwrap();
        assert_eq!(json["hasLogo"], true);
        assert_eq!(json["sources"][0]["userProvided"], true);
        assert_eq!(json["name"], "CNN");
        assert_eq!(json["healthStatus"], "unknown");
        assert!(json.get("lastCheckedAt").is_some());
        assert!(json.get("recentChecks").is_some());
        assert!(json.get("streamUrl").is_none());
        assert!(json.get("logoUrl").is_none());
    }
}

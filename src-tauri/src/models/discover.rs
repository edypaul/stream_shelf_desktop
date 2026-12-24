//! Discover types shared with the webview (contracts/commands.md "Types"), exported with
//! ts-rs. No Tauri types here (constitution Principle V).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::channel::{Genre, HealthStatus};
use super::health::{CannotPlay, FailureKind, HealthFilter, HealthReason};
use crate::errors::AppError;

/// Characters of search text used; the rest is ignored (FR-005).
pub const MAX_TEXT_CHARS: usize = 200;
/// Most values in the country, language and source filters.
pub const MAX_FILTER_VALUES: usize = 50;
/// Longest accepted filter value, in characters (codes and source IDs are far shorter).
pub const MAX_VALUE_CHARS: usize = 64;

/// Result order (FR-012).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DiscoverSort {
    #[default]
    Name,
    Country,
    RecentlyAdded,
    Reliability,
}

/// One Discover request (data-model.md `DiscoverQuery`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DiscoverQuery {
    /// data-model.md `DiscoverQuery.text`: cut at 200 characters, folded and split in Rust.
    pub text: String,
    /// data-model.md `DiscoverQuery.countries`: ISO alpha-2 codes or `"unknown"`.
    pub countries: Vec<String>,
    /// data-model.md `DiscoverQuery.languages`: stored language codes or `"unknown"`.
    pub languages: Vec<String>,
    /// data-model.md `DiscoverQuery.genres`.
    pub genres: Vec<Genre>,
    /// data-model.md `DiscoverQuery.sources`: source IDs.
    pub sources: Vec<String>,
    /// data-model.md `DiscoverQuery.health`.
    pub health: HealthFilter,
    /// data-model.md `DiscoverQuery.sort`.
    pub sort: DiscoverSort,
}

impl DiscoverQuery {
    /// Reject over-long filter lists and values (data-model.md `DiscoverQuery` limits).
    /// Over-long text is not an error; it is cut when the query is built.
    pub fn validate(&self) -> Result<(), AppError> {
        for (name, values) in [
            ("countries", &self.countries),
            ("languages", &self.languages),
            ("sources", &self.sources),
        ] {
            if values.len() > MAX_FILTER_VALUES {
                return Err(AppError::invalid(format!(
                    "Too many {name} chosen (at most {MAX_FILTER_VALUES})."
                )));
            }
            if values.iter().any(|v| v.chars().count() > MAX_VALUE_CHARS) {
                return Err(AppError::invalid(format!(
                    "A {name} filter value is too long."
                )));
            }
        }
        if self.genres.len() > Genre::ALL.len() {
            return Err(AppError::invalid("Too many genres chosen."));
        }
        Ok(())
    }
}

/// One card in the Discover grid. The stream and logo addresses are never sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChannelCard {
    pub id: String,
    pub name: String,
    pub country_code: Option<String>,
    pub country_name: Option<String>,
    pub quality: Option<String>,
    pub health_status: HealthStatus,
    pub last_checked_at: Option<String>,
    pub health_reason: Option<HealthReason>,
    pub failure_kind: Option<FailureKind>,
    /// 010 research.md R10: why a channel whose check passed can't be played here.
    pub cannot_play: Option<CannotPlay>,
    /// A logo address is stored (the address itself is never sent).
    pub has_logo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiscoverPage {
    /// Matches with the chosen health.
    pub total: u32,
    pub offset: u32,
    pub items: Vec<ChannelCard>,
    /// Matches the health choice hides (0 for `all`).
    pub hidden_by_health: u32,
}

/// One filter value with its count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FacetValue {
    /// Code, genre, source ID or `"unknown"`.
    pub value: String,
    pub label: String,
    pub count: u32,
}

/// Count for each health choice, given the search and every filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HealthCounts {
    pub playable: u32,
    pub all: u32,
    pub unavailable: u32,
    pub unknown: u32,
    /// 010: Working or Unstable channels that can't be played here.
    pub cannot_play: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiscoverFacets {
    /// Sorted by label, "Unknown" last.
    pub countries: Vec<FacetValue>,
    pub languages: Vec<FacetValue>,
    pub genres: Vec<FacetValue>,
    /// Turned-on sources only.
    pub sources: Vec<FacetValue>,
    pub health: HealthCounts,
}

/// Which browse page (FR-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BrowseKind {
    Country,
    Language,
    Genre,
}

/// One entry on a browse page: the number of Working and Unstable primaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowseEntry {
    pub value: String,
    pub label: String,
    pub count: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::ErrorCode;

    #[test]
    fn default_query_is_name_sort_with_playable_health() {
        let q: DiscoverQuery = serde_json::from_str("{}").unwrap();
        assert_eq!(q, DiscoverQuery::default());
        assert_eq!(q.sort, DiscoverSort::Name);
        assert_eq!(q.health, HealthFilter::Playable);
        assert!(q.validate().is_ok());
    }

    #[test]
    fn deserializes_camel_case_and_rejects_unknown_genres() {
        let q: DiscoverQuery = serde_json::from_str(
            r#"{"text":"news","countries":["ES"],"genres":["news"],"health":"all","sort":"recently_added"}"#,
        )
        .unwrap();
        assert_eq!(q.sort, DiscoverSort::RecentlyAdded);
        assert_eq!(q.genres, vec![Genre::News]);
        assert!(serde_json::from_str::<DiscoverQuery>(r#"{"genres":["cooking"]}"#).is_err());
    }

    #[test]
    fn limits_are_enforced() {
        let many = |n: usize| (0..n).map(|i| format!("v{i}")).collect::<Vec<_>>();
        let ok = DiscoverQuery {
            countries: many(50),
            languages: many(50),
            sources: many(50),
            genres: Genre::ALL.to_vec(),
            text: "x".repeat(500),
            ..DiscoverQuery::default()
        };
        assert!(ok.validate().is_ok(), "long text is cut, not refused");
        for q in [
            DiscoverQuery {
                countries: many(51),
                ..DiscoverQuery::default()
            },
            DiscoverQuery {
                languages: many(51),
                ..DiscoverQuery::default()
            },
            DiscoverQuery {
                sources: many(51),
                ..DiscoverQuery::default()
            },
            DiscoverQuery {
                genres: [Genre::ALL.to_vec(), vec![Genre::News]].concat(),
                ..DiscoverQuery::default()
            },
            DiscoverQuery {
                sources: vec!["s".repeat(65)],
                ..DiscoverQuery::default()
            },
        ] {
            assert_eq!(q.validate().unwrap_err().code, ErrorCode::Validation);
        }
    }
}

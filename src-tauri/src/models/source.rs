//! Source types (data-model.md → Source; contracts/commands.md).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::health::{HealthReason, HealthTotals};
use super::import::{ImportRejectReason, ImportReport};

/// data-model.md `Source.format`: `user_m3u` for playlist files, `m3u` for web catalogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceFormat {
    UserM3u,
    M3u,
}

impl SourceFormat {
    pub fn as_db(self) -> &'static str {
        match self {
            Self::UserM3u => "user_m3u",
            Self::M3u => "m3u",
        }
    }

    pub fn parse(s: &str) -> Self {
        if s == "m3u" { Self::M3u } else { Self::UserM3u }
    }

    pub fn kind(self) -> SourceKind {
        match self {
            Self::UserM3u => SourceKind::File,
            Self::M3u => SourceKind::Web,
        }
    }
}

/// data-model.md `Source.kind`, derived from `format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceKind {
    File,
    Web,
}

/// The import guard was taken when a refresh was due.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BusyReason {
    Busy,
}

/// Why the latest refresh failed (data-model.md `Source.lastRefreshError`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum RefreshErrorReason {
    Health(HealthReason),
    Import(ImportRejectReason),
    Busy(BusyReason),
}

impl RefreshErrorReason {
    pub fn as_db(self) -> String {
        match self {
            Self::Health(r) => r.as_db().to_owned(),
            Self::Import(r) => serde_json::to_value(r)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default(),
            Self::Busy(_) => "busy".to_owned(),
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        if s == "busy" {
            return Some(Self::Busy(BusyReason::Busy));
        }
        if let Some(r) = HealthReason::parse(s) {
            return Some(Self::Health(r));
        }
        serde_json::from_value::<ImportRejectReason>(serde_json::Value::String(s.to_owned()))
            .ok()
            .map(Self::Import)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RefreshError {
    pub reason: RefreshErrorReason,
    pub at: String,
}

/// A playlist's guide address offered for adding (009 data-model.md
/// `SourceSummary.guideOffer`): host + path only, the address stays in Rust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GuideOffer {
    pub display: String,
}

/// A source as listed in Settings → Sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceSummary {
    pub id: String,
    pub display_name: String,
    /// File sources: the original file name only, never a folder path. Web sources: the
    /// last segment of the address path (data-model.md `Source.fileName`).
    pub file_name: String,
    pub format: SourceFormat,
    pub kind: SourceKind,
    /// Web only: host + path, with no query, fragment or credentials
    /// (data-model.md `Source.catalogDisplay`).
    pub catalog_display: Option<String>,
    pub enabled: bool,
    /// Derived: number of stored channels (data-model.md `Source.channelCount`).
    pub channel_count: u32,
    pub created_at: String,
    pub last_imported_at: Option<String>,
    pub last_report: Option<ImportReport>,
    /// Web only: last successful download or "not modified".
    pub last_refresh_at: Option<String>,
    pub last_refresh_error: Option<RefreshError>,
    pub health_totals: HealthTotals,
    /// Credit for the source's provider, trimmed; `None` for a source the user added, which
    /// the row shows as "Added by you" (007 data-model.md `SourceSummary.attribution`).
    pub attribution: Option<String>,
    /// The source has an http(s) terms page; its address stays in Rust (007 research.md R16).
    pub has_terms: bool,
    /// Host of the terms page, for the Terms button's accessible name.
    pub terms_host: Option<String>,
    /// The playlist names a guide that has not been added yet (009 research.md R10).
    pub guide_offer: Option<GuideOffer>,
}

/// Result of `add_source_from_file` / `update_source_from_file` / `add_source_from_url`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
// Returned once per import; boxing the large variant would buy nothing.
#[allow(clippy::large_enum_variant)]
pub enum ImportOutcome {
    /// The file picker was closed without choosing a file.
    Cancelled,
    Imported {
        source: SourceSummary,
        report: ImportReport,
    },
}

/// Result of `refresh_source` (contracts/commands.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
#[allow(clippy::large_enum_variant)]
pub enum RefreshOutcome {
    Updated {
        source: SourceSummary,
        report: ImportReport,
    },
    NotModified {
        source: SourceSummary,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_outcome_is_tagged() {
        let json = serde_json::to_value(ImportOutcome::Cancelled).unwrap();
        assert_eq!(json, serde_json::json!({ "status": "cancelled" }));
    }

    #[test]
    fn formats_serialize_and_derive_kinds() {
        assert_eq!(
            serde_json::to_value(SourceFormat::UserM3u).unwrap(),
            "user_m3u"
        );
        assert_eq!(SourceFormat::UserM3u.as_db(), "user_m3u");
        assert_eq!(SourceFormat::parse("m3u"), SourceFormat::M3u);
        assert_eq!(SourceFormat::M3u.kind(), SourceKind::Web);
        assert_eq!(SourceFormat::UserM3u.kind(), SourceKind::File);
    }

    #[test]
    fn refresh_error_reasons_round_trip_as_plain_codes() {
        for r in [
            RefreshErrorReason::Health(HealthReason::ServerError),
            RefreshErrorReason::Import(ImportRejectReason::NotAPlaylist),
            RefreshErrorReason::Busy(BusyReason::Busy),
        ] {
            assert_eq!(RefreshErrorReason::parse(&r.as_db()), Some(r));
            assert_eq!(serde_json::to_value(r).unwrap(), r.as_db().as_str());
        }
    }
}

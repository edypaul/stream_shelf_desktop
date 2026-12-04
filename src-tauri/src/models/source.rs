//! Source types (data-model.md → Source; contracts/commands.md).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::import::ImportReport;

/// data-model.md `Source.format`. Only user-imported files exist in Phase 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceFormat {
    UserM3u,
}

impl SourceFormat {
    pub fn as_db(self) -> &'static str {
        match self {
            Self::UserM3u => "user_m3u",
        }
    }
}

/// A source as listed in Settings → Sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceSummary {
    pub id: String,
    pub display_name: String,
    /// Original file name only, never a folder path (data-model.md `Source.fileName`).
    pub file_name: String,
    pub format: SourceFormat,
    pub enabled: bool,
    /// Derived: number of stored channels (data-model.md `Source.channelCount`).
    pub channel_count: u32,
    pub created_at: String,
    pub last_imported_at: Option<String>,
    pub last_report: Option<ImportReport>,
}

/// Result of `add_source_from_file` / `update_source_from_file`.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_outcome_is_tagged() {
        let json = serde_json::to_value(ImportOutcome::Cancelled).unwrap();
        assert_eq!(json, serde_json::json!({ "status": "cancelled" }));
    }

    #[test]
    fn format_serializes_as_user_m3u() {
        assert_eq!(
            serde_json::to_value(SourceFormat::UserM3u).unwrap(),
            "user_m3u"
        );
        assert_eq!(SourceFormat::UserM3u.as_db(), "user_m3u");
    }
}

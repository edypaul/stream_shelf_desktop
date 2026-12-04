//! Import outcome types (data-model.md → ImportReport, SkipReason; contracts/commands.md).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why one playlist entry was skipped (data-model.md `SkipReason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SkipReason {
    MissingStreamUrl,
    UnsupportedScheme,
    InvalidUrl,
    UrlHasCredentials,
    FieldTooLong,
}

impl SkipReason {
    pub const ALL: [SkipReason; 5] = [
        Self::MissingStreamUrl,
        Self::UnsupportedScheme,
        Self::InvalidUrl,
        Self::UrlHasCredentials,
        Self::FieldTooLong,
    ];
}

/// Why a whole file was rejected (contracts/commands.md `ImportRejectReason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ImportRejectReason {
    FileTooLarge,
    TooManyEntries,
    NotAPlaylist,
    NoValidEntries,
    ReadFailed,
    /// A web catalog at this address already exists (003).
    AlreadyAdded,
    /// The address points at a local or private network (003, research.md R2).
    BlockedAddress,
    /// The catalog could not be downloaded (003).
    DownloadFailed,
}

impl ImportRejectReason {
    /// Plain-language message shown to the user (research.md R13).
    pub fn message(self) -> &'static str {
        match self {
            Self::FileTooLarge => "This file is larger than 20 MB, so it was not imported.",
            Self::TooManyEntries => {
                "This file has more than 50,000 entries, so it was not imported."
            }
            Self::NotAPlaylist => "This file is not an M3U playlist, so it was not imported.",
            Self::NoValidEntries => "This playlist has no valid channels, so nothing was imported.",
            Self::ReadFailed => "The file could not be read. Check that it still exists.",
            Self::AlreadyAdded => "This catalog has already been added.",
            Self::BlockedAddress => {
                "This address points to your own computer or local network, so it can't be used."
            }
            Self::DownloadFailed => {
                "The catalog couldn't be downloaded. Check the address and try again."
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkipCount {
    pub reason: SkipReason,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkippedEntry {
    /// 1-based line number in the file.
    pub line: u32,
    pub reason: SkipReason,
}

/// Outcome of one import or update (data-model.md `ImportReport`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportReport {
    pub imported_at: String,
    pub file_name: String,
    pub total_entries: u32,
    pub added: u32,
    pub updated: u32,
    pub unchanged: u32,
    pub removed: u32,
    pub duplicates_combined: u32,
    /// Totals per reason; reasons with a count of 0 are omitted.
    pub skipped: Vec<SkipCount>,
    /// First 200 skipped entries in file order.
    pub skipped_entries: Vec<SkippedEntry>,
    pub skipped_entries_truncated: bool,
    pub replaced_characters: u32,
}

/// Most skipped-entry details kept in a report (data-model.md `ImportReport.skippedEntries`).
pub const MAX_SKIPPED_DETAILS: usize = 200;

impl ImportReport {
    pub fn skipped_total(&self) -> u32 {
        self.skipped.iter().map(|s| s.count).sum()
    }

    /// data-model.md invariant:
    /// `totalEntries = added + updated + unchanged + Σ skipped.count + duplicatesCombined`.
    pub fn is_consistent(&self) -> bool {
        self.total_entries
            == self.added
                + self.updated
                + self.unchanged
                + self.skipped_total()
                + self.duplicates_combined
            && self.skipped_entries.len() <= MAX_SKIPPED_DETAILS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> ImportReport {
        ImportReport {
            imported_at: "2026-12-03T00:00:00Z".into(),
            file_name: "news.m3u".into(),
            total_entries: 10,
            added: 5,
            updated: 1,
            unchanged: 1,
            removed: 4,
            duplicates_combined: 1,
            skipped: vec![SkipCount {
                reason: SkipReason::InvalidUrl,
                count: 2,
            }],
            skipped_entries: vec![
                SkippedEntry {
                    line: 3,
                    reason: SkipReason::InvalidUrl,
                },
                SkippedEntry {
                    line: 9,
                    reason: SkipReason::InvalidUrl,
                },
            ],
            skipped_entries_truncated: false,
            replaced_characters: 0,
        }
    }

    #[test]
    fn invariant_holds_and_removed_is_not_counted() {
        assert!(report().is_consistent());
        let mut bad = report();
        bad.added += 1;
        assert!(!bad.is_consistent());
    }

    #[test]
    fn serializes_camel_case_and_snake_case_reasons() {
        let json = serde_json::to_value(report()).unwrap();
        assert_eq!(json["duplicatesCombined"], 1);
        assert_eq!(json["skipped"][0]["reason"], "invalid_url");
        assert_eq!(json["skippedEntriesTruncated"], false);
        let back: ImportReport = serde_json::from_value(json).unwrap();
        assert_eq!(back, report());
    }

    #[test]
    fn every_reject_reason_has_a_plain_message() {
        use ImportRejectReason::*;
        for r in [
            FileTooLarge,
            TooManyEntries,
            NotAPlaylist,
            NoValidEntries,
            ReadFailed,
            AlreadyAdded,
            BlockedAddress,
            DownloadFailed,
        ] {
            assert!(r.message().ends_with('.'));
            assert!(!r.message().contains("://"));
        }
        assert!(FileTooLarge.message().contains("20 MB"));
    }
}

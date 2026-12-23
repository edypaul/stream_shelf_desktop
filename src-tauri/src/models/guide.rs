//! TV guide types (specs/009-tv-guide data-model.md "Types sent to the interface"). A guide's
//! web address never appears here: only its host and path (`display`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// data-model.md `guide_sources.kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GuideKind {
    File,
    Web,
}

impl GuideKind {
    pub fn as_db(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Web => "web",
        }
    }

    pub fn parse(s: &str) -> Self {
        if s == "web" { Self::Web } else { Self::File }
    }
}

/// data-model.md "GuideError": why a guide was refused or a refresh failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GuideError {
    TooLarge,
    TooLargeUnpacked,
    TooManyChannels,
    TooManyProgrammes,
    NotXmltv,
    UnsafeXml,
    UnsupportedEncoding,
    Damaged,
    BlockedAddress,
    DownloadFailed,
    AlreadyAdded,
}

impl GuideError {
    /// Code written to the database and logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::TooLargeUnpacked => "too_large_unpacked",
            Self::TooManyChannels => "too_many_channels",
            Self::TooManyProgrammes => "too_many_programmes",
            Self::NotXmltv => "not_xmltv",
            Self::UnsafeXml => "unsafe_xml",
            Self::UnsupportedEncoding => "unsupported_encoding",
            Self::Damaged => "damaged",
            Self::BlockedAddress => "blocked_address",
            Self::DownloadFailed => "download_failed",
            Self::AlreadyAdded => "already_added",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::TooLarge,
            Self::TooLargeUnpacked,
            Self::TooManyChannels,
            Self::TooManyProgrammes,
            Self::NotXmltv,
            Self::UnsafeXml,
            Self::UnsupportedEncoding,
            Self::Damaged,
            Self::BlockedAddress,
            Self::DownloadFailed,
            Self::AlreadyAdded,
        ]
        .into_iter()
        .find(|e| e.as_str() == s)
    }

    /// The plain sentence shown to the user.
    pub fn message(self) -> &'static str {
        match self {
            Self::TooLarge => "The guide is larger than 100 MB.",
            Self::TooLargeUnpacked => "The guide is larger than 500 MB when unpacked.",
            Self::TooManyChannels => "The guide lists more than 20,000 channels.",
            Self::TooManyProgrammes => "The guide lists more than 1,000,000 programmes.",
            Self::NotXmltv => "This isn't an XMLTV guide.",
            Self::UnsafeXml => {
                "The guide uses XML features StreamShelf doesn't accept (a document type \
                 declaration or custom entities)."
            }
            Self::UnsupportedEncoding => "The guide uses a text encoding other than UTF-8.",
            Self::Damaged => "The guide file is damaged or incomplete.",
            Self::BlockedAddress => {
                "Addresses on this computer or your local network can't be used."
            }
            Self::DownloadFailed => "The guide couldn't be downloaded.",
            Self::AlreadyAdded => "This guide has already been added.",
        }
    }
}

/// data-model.md "GuideReport": counts from one read.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GuideReport {
    pub guide_channels: u32,
    pub programmes_kept: u32,
    pub outside_window: u32,
    /// The user's primary channels matched by ID or name when the guide was read.
    pub matched_channels: u32,
    pub without_offset: u32,
    pub skipped: Vec<GuideSkipCount>,
}

/// Why programmes were left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GuideSkipReason {
    InvalidTime,
    EndsBeforeStart,
    UnknownChannel,
    Duplicate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GuideSkipCount {
    pub reason: GuideSkipReason,
    pub count: u32,
}

/// The last failed refresh of a guide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GuideLastError {
    pub reason: GuideError,
    pub at: String,
}

/// data-model.md "GuideSummary".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GuideSummary {
    pub id: String,
    pub name: String,
    pub kind: GuideKind,
    /// The file name, or the address's host and path; never the full address.
    pub display: String,
    /// The provider credit from the file; `None` shows "Added by you".
    pub attribution: Option<String>,
    pub enabled: bool,
    pub added_at: String,
    pub last_read_at: Option<String>,
    pub last_report: Option<GuideReport>,
    pub last_error: Option<GuideLastError>,
}

/// Result of adding, updating or refreshing a guide (contracts/commands.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
#[allow(clippy::large_enum_variant)]
pub enum GuideOutcome {
    /// The file picker was closed.
    Cancelled,
    Read {
        guide: GuideSummary,
        report: GuideReport,
    },
    NotModified {
        guide: GuideSummary,
    },
    Refused {
        reason: GuideError,
        message: String,
    },
}

/// How a channel found its guide channel (spec FR-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GuideMatch {
    Id,
    Name,
    None,
}

/// One programme as the interface shows it. Times are UTC; the interface formats them in
/// local time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Programme {
    pub title: String,
    pub description: Option<String>,
    pub start_at: String,
    pub end_at: Option<String>,
}

/// data-model.md "NowNext" (contracts/commands.md `get_now_next`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NowNext {
    #[serde(rename = "match")]
    #[ts(rename = "match")]
    pub matched: GuideMatch,
    pub guide_name: Option<String>,
    pub now: Option<Programme>,
    pub next: Option<Programme>,
}

impl NowNext {
    pub fn unmatched() -> Self {
        Self {
            matched: GuideMatch::None,
            guide_name: None,
            now: None,
            next: None,
        }
    }
}

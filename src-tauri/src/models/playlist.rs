//! Playlist, import and export types shared with the webview (specs/006 contracts/commands.md
//! "Types"), exported with ts-rs. No stream address, stream key or file path appears in any of
//! them (research.md R2). No Tauri types here (constitution Principle V).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::channel::HealthStatus;
use super::health::{CannotPlay, HealthReason};

/// One playlist as My Playlists lists it (data-model.md `Playlist`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistSummary {
    /// `pl_` + 32 hex characters.
    pub id: String,
    pub name: String,
    pub description: String,
    pub entry_count: u32,
    pub created_at: String,
    pub updated_at: String,
}

/// One entry of a playlist (data-model.md `PlaylistEntry`, "Connection").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistEntry {
    /// `pe_` + 32 hex characters.
    pub entry_id: String,
    /// 0-based.
    pub position: u32,
    /// The channel's current name when connected, else the saved name.
    pub name: String,
    /// The primary channel when connected; `None` = Not in your sources.
    pub channel_id: Option<String>,
    pub country_name: Option<String>,
    /// Only when connected: logos of unconnected entries are never fetched (research.md R12).
    pub has_logo: bool,
    /// `None` when not connected.
    pub health_status: Option<HealthStatus>,
    pub last_checked_at: Option<String>,
    pub health_reason: Option<HealthReason>,
    /// 010 research.md R10: why a channel whose check passed can't be played here.
    pub cannot_play: Option<CannotPlay>,
    pub source_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistEntryPage {
    pub total: u32,
    pub offset: u32,
    pub items: Vec<PlaylistEntry>,
}

/// One row of the Add to playlist menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistMembership {
    pub id: String,
    pub name: String,
    /// The playlist already holds the channel's stream.
    pub contains: bool,
    /// The playlist has 5,000 entries.
    pub full: bool,
}

/// Result of `add_to_playlist`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum AddToPlaylistResult {
    Added { playlist: PlaylistSummary },
    AlreadyThere { playlist: PlaylistSummary },
}

/// Result of `move_playlist_entry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MoveResult {
    /// The final 0-based position.
    pub position: u32,
    pub total: u32,
}

/// Result of `export_playlists` and `export_playlist_m3u`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum ExportOutcome {
    Cancelled,
    #[serde(rename_all = "camelCase")]
    Saved {
        /// The file name only, never the folder.
        file_name: String,
        playlists: u32,
        entries: u32,
        /// Entries without a usable address, left out of an M3U file.
        left_out: u32,
    },
}

/// Why a channel in an imported file was skipped (contracts/playlist-file.md "Fields").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ImportSkipReason {
    MissingName,
    MissingUrl,
    InvalidUrl,
    UnsupportedScheme,
    UrlHasCredentials,
    FieldTooLong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportSkipCount {
    pub reason: ImportSkipReason,
    pub count: u32,
}

/// An existing playlist an imported one matches by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportMatch {
    pub playlist_id: String,
    pub name: String,
    pub entry_count: u32,
}

/// One playlist of the import preview (data-model.md "Import preview").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportPreviewPlaylist {
    /// Position in the file.
    pub index: u32,
    /// The cleaned name.
    pub name: String,
    /// Channels that will be imported.
    pub total: u32,
    /// Matched to a channel a turned-on source lists.
    pub in_sources: u32,
    /// `total - in_sources`.
    pub new_to_you: u32,
    pub skipped: Vec<ImportSkipCount>,
    /// The same stream twice in this playlist; the first is kept.
    pub duplicates: u32,
    /// Fields cut to their limits.
    pub trimmed: u32,
    #[serde(rename = "match")]
    #[ts(rename = "match")]
    pub matched: Option<ImportMatch>,
    /// With a match: channels the existing playlist already holds.
    pub already_there: u32,
}

/// Result of `preview_playlist_import`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum ImportPreview {
    Cancelled,
    #[serde(rename_all = "camelCase")]
    Ready {
        /// 32 hex characters.
        token: String,
        /// The file name only, never the folder.
        file_name: String,
        exported_at: Option<String>,
        playlists: Vec<ImportPreviewPlaylist>,
        /// Set when applying would exceed the limits (FR-010); the import is refused.
        limit_problem: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ImportMode {
    /// Add the channels the existing playlist lacks, at the end.
    Merge,
    /// A separate playlist with a free name such as "Name (2)".
    New,
}

/// The user's choice for one previewed playlist; `merge` only applies when it has a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportChoice {
    pub index: u32,
    pub mode: ImportMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MergedPlaylist {
    pub playlist: PlaylistSummary,
    pub added: u32,
}

/// Result of `apply_playlist_import`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportResult {
    pub created: Vec<PlaylistSummary>,
    pub merged: Vec<MergedPlaylist>,
    pub skipped: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_names_follow_the_contract() {
        let saved = ExportOutcome::Saved {
            file_name: "a.streamshelf.json".into(),
            playlists: 1,
            entries: 2,
            left_out: 0,
        };
        let json = serde_json::to_value(&saved).unwrap();
        assert_eq!(json["status"], "saved");
        assert_eq!(json["fileName"], "a.streamshelf.json");
        assert_eq!(json["leftOut"], 0);

        let row = ImportPreviewPlaylist {
            index: 0,
            name: "N".into(),
            total: 1,
            in_sources: 1,
            new_to_you: 0,
            skipped: vec![ImportSkipCount {
                reason: ImportSkipReason::UrlHasCredentials,
                count: 2,
            }],
            duplicates: 0,
            trimmed: 0,
            matched: None,
            already_there: 0,
        };
        let json = serde_json::to_value(&row).unwrap();
        assert!(json.get("match").is_some(), "the field is named `match`");
        assert_eq!(json["inSources"], 1);
        assert_eq!(json["skipped"][0]["reason"], "url_has_credentials");

        let choice: ImportChoice =
            serde_json::from_value(serde_json::json!({ "index": 2, "mode": "new" })).unwrap();
        assert_eq!(choice.mode, ImportMode::New);
        assert_eq!(
            serde_json::to_value(AddToPlaylistResult::AlreadyThere {
                playlist: PlaylistSummary {
                    id: "pl_1".into(),
                    name: "N".into(),
                    description: String::new(),
                    entry_count: 0,
                    created_at: "t".into(),
                    updated_at: "t".into(),
                },
            })
            .unwrap()["status"],
            "already_there"
        );
    }
}

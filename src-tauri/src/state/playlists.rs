//! Playlist methods of [`AppState`] (specs/006 contracts/commands.md "Playlists", "Entries")
//! and the in-memory store of recent removals behind Undo.
//!
//! Log lines carry counts only: never a playlist name, channel name or address (FR-032).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{AppState, start_timeout};
use crate::db;
use crate::db::playlists::{ExportPlaylist, StoredEntry};
use crate::errors::AppError;
use crate::models::channel::HealthStatus;
use crate::models::playback::{PlaybackStart, PlayerChannel};
use crate::models::playlist::{
    AddToPlaylistResult, ExportOutcome, ImportChoice, ImportPreview, ImportResult, MoveResult,
    PlaylistEntryPage, PlaylistMembership, PlaylistSummary,
};
use crate::playback::StartRequest;
use crate::portability::import::{self, CleanFile};
use crate::portability::{export, m3u_export, write};

/// How many removals Undo remembers, across all playlists.
pub const REMOVALS_KEPT: usize = 20;
/// How long a removal can be undone.
pub const REMOVAL_TTL: Duration = Duration::from_secs(10 * 60);

/// The most recent removed entries, newest last, each with when it was removed.
#[derive(Debug, Default)]
pub struct Removals(VecDeque<(Instant, StoredEntry)>);

impl Removals {
    /// Remember `entry`, dropping the oldest beyond [`REMOVALS_KEPT`].
    pub fn push(&mut self, entry: StoredEntry, at: Instant) {
        self.0.push_back((at, entry));
        while self.0.len() > REMOVALS_KEPT {
            self.0.pop_front();
        }
    }

    /// Take the newest removal of `entry_id` from `playlist_id` made within
    /// [`REMOVAL_TTL`] of `now`; expired ones are forgotten.
    pub fn take(&mut self, playlist_id: &str, entry_id: &str, now: Instant) -> Option<StoredEntry> {
        self.0
            .retain(|(at, _)| now.saturating_duration_since(*at) <= REMOVAL_TTL);
        let index = self
            .0
            .iter()
            .rposition(|(_, e)| e.playlist_id == playlist_id && e.entry_id == entry_id)?;
        self.0.remove(index).map(|(_, e)| e)
    }
}

impl AppState {
    fn remember_removal(&self, removed: Option<StoredEntry>) {
        if let Some(entry) = removed {
            log::debug!("playlist entry removed");
            self.removals
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(entry, Instant::now());
        }
    }

    pub fn list_playlists(&self) -> Result<Vec<PlaylistSummary>, AppError> {
        self.with_db(|conn| db::playlists::list(conn))
    }

    pub fn get_playlist(&self, id: &str) -> Result<PlaylistSummary, AppError> {
        self.with_db(|conn| db::playlists::get(conn, id))
    }

    pub fn create_playlist(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<PlaylistSummary, AppError> {
        let playlist = self.with_db(|conn| db::playlists::create(conn, name, description))?;
        log::info!("playlist created entries=0");
        Ok(playlist)
    }

    pub fn update_playlist(
        &self,
        id: &str,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<PlaylistSummary, AppError> {
        let playlist = self.with_db(|conn| db::playlists::update(conn, id, name, description))?;
        if name.is_some() {
            log::info!("playlist renamed");
        }
        Ok(playlist)
    }

    pub fn delete_playlist(&self, id: &str) -> Result<(), AppError> {
        let entries = self.with_db(|conn| db::playlists::delete(conn, id))?;
        log::info!("playlist deleted entries={entries}");
        Ok(())
    }

    pub fn list_playlist_entries(
        &self,
        id: &str,
        offset: u32,
        limit: u32,
    ) -> Result<PlaylistEntryPage, AppError> {
        self.with_db(|conn| db::playlists::entries_page(conn, id, offset, limit))
    }

    pub fn playlists_for_channel(
        &self,
        channel_id: &str,
    ) -> Result<Vec<PlaylistMembership>, AppError> {
        self.with_db(|conn| db::playlists::membership(conn, channel_id))
    }

    pub fn add_to_playlist(
        &self,
        playlist_id: &str,
        channel_id: &str,
    ) -> Result<AddToPlaylistResult, AppError> {
        let result =
            self.with_db(|conn| db::playlists::add_channel(conn, playlist_id, channel_id))?;
        if matches!(result, AddToPlaylistResult::Added { .. }) {
            log::debug!("playlist entry added");
        }
        Ok(result)
    }

    pub fn create_playlist_with_channel(
        &self,
        name: &str,
        channel_id: &str,
    ) -> Result<PlaylistSummary, AppError> {
        let playlist =
            self.with_db(|conn| db::playlists::create_with_channel(conn, name, channel_id))?;
        log::info!("playlist created entries=1");
        Ok(playlist)
    }

    pub fn remove_from_playlist(
        &self,
        playlist_id: &str,
        entry_id: &str,
    ) -> Result<PlaylistSummary, AppError> {
        let (playlist, removed) =
            self.with_db(|conn| db::playlists::remove(conn, playlist_id, entry_id))?;
        self.remember_removal(removed);
        Ok(playlist)
    }

    pub fn remove_channel_from_playlist(
        &self,
        playlist_id: &str,
        channel_id: &str,
    ) -> Result<PlaylistSummary, AppError> {
        let (playlist, removed) =
            self.with_db(|conn| db::playlists::remove_channel(conn, playlist_id, channel_id))?;
        self.remember_removal(removed);
        Ok(playlist)
    }

    pub fn move_playlist_entry(
        &self,
        playlist_id: &str,
        entry_id: &str,
        to_position: u32,
    ) -> Result<MoveResult, AppError> {
        let moved = self
            .with_db(|conn| db::playlists::move_entry(conn, playlist_id, entry_id, to_position))?;
        log::debug!("playlist entry moved");
        Ok(moved)
    }

    /// Put back the entry removed last (contracts/commands.md `undo_remove_from_playlist`).
    pub fn undo_remove_from_playlist(
        &self,
        playlist_id: &str,
        entry_id: &str,
    ) -> Result<PlaylistSummary, AppError> {
        let entry = self
            .removals
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take(playlist_id, entry_id, Instant::now())
            .ok_or_else(|| AppError::invalid("This can no longer be undone."))?;
        let playlist = self.with_db(|conn| db::playlists::restore_removed(conn, &entry))?;
        log::debug!("playlist entry restored");
        Ok(playlist)
    }

    /// Play an entry (research.md R12). Connected entries play their primary channel exactly
    /// like `start_playback`; others play from their saved address through the same session
    /// and network rules, named by the entry.
    pub async fn play_playlist_entry(
        &self,
        playlist_id: &str,
        entry_id: &str,
    ) -> Result<PlaybackStart, AppError> {
        let target =
            self.with_db(|conn| db::playlists::entry_target(conn, playlist_id, entry_id))?;
        match target.channel_id {
            Some(channel_id) => self.start_playback(&channel_id).await,
            None => {
                let settings = self.with_db(|conn| db::settings::load(conn))?;
                let request = StartRequest {
                    channel_id: entry_id.to_owned(),
                    stream_key: target.stream_key,
                    saved_name: Some(target.name.clone()),
                    address: target.stream_url,
                    timeout: start_timeout(&settings),
                };
                let channel = PlayerChannel {
                    id: entry_id.to_owned(),
                    name: target.name,
                    health_status: HealthStatus::Unknown,
                    last_checked_at: None,
                    health_reason: None,
                    cannot_play: None,
                    has_logo: false,
                    not_in_sources: true,
                };
                self.run_start(request, channel).await
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Export (specs/006 research.md R11). Rows are read before the save dialog opens, so a missing
// playlist fails without a dialog; the file is written atomically after it.

/// A JSON export ready to be written: snapshots refreshed, rows read.
#[derive(Debug, Clone)]
pub struct JsonExport {
    playlists: Vec<ExportPlaylist>,
    all: bool,
}

/// An M3U export ready to be written.
#[derive(Debug, Clone)]
pub struct M3uExport {
    playlist: ExportPlaylist,
}

impl JsonExport {
    /// `<playlist name>.streamshelf.json`, or `StreamShelf playlists <date>.streamshelf.json`.
    pub fn suggested_file_name(&self) -> String {
        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        export::json_file_name(&self.playlists, self.all, &date)
    }
}

impl M3uExport {
    pub fn suggested_file_name(&self) -> String {
        export::m3u_file_name(&self.playlist.summary.name)
    }
}

/// `path` with the export's extension added when the chosen name has none that fits.
fn target_path(path: &Path, m3u: bool) -> (PathBuf, String) {
    let typed = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file_name = export::with_extension(&typed, m3u);
    (path.with_file_name(&file_name), file_name)
}

fn save(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    write::write_atomic(path, bytes).map_err(|err| {
        log::warn!("playlist export failed kind={:?}", err.kind());
        AppError::save_failed(write::reason(&err))
    })
}

impl AppState {
    /// Read the playlists for a JSON export (`None` = all, in list order).
    pub fn prepare_json_export(&self, ids: Option<&[String]>) -> Result<JsonExport, AppError> {
        let playlists = self.with_db(|conn| db::playlists::export_rows(conn, ids))?;
        Ok(JsonExport {
            playlists,
            all: ids.is_none(),
        })
    }

    /// Write `export` to `path` as a version 1 file.
    pub fn write_json_export(
        &self,
        export: &JsonExport,
        path: &Path,
    ) -> Result<ExportOutcome, AppError> {
        let (path, file_name) = target_path(path, false);
        let text = export::document(&export.playlists, &db::now()).to_json();
        save(&path, text.as_bytes())?;
        let playlists = export.playlists.len() as u32;
        let entries = export
            .playlists
            .iter()
            .map(|p| p.entries.len() as u32)
            .sum();
        log::info!(
            "playlists exported format=json playlists={playlists} entries={entries} file={file_name}"
        );
        Ok(ExportOutcome::Saved {
            file_name,
            playlists,
            entries,
            left_out: 0,
        })
    }

    /// Read one playlist for an M3U export.
    pub fn prepare_m3u_export(&self, playlist_id: &str) -> Result<M3uExport, AppError> {
        let ids = [playlist_id.to_owned()];
        let mut rows = self.with_db(|conn| db::playlists::export_rows(conn, Some(&ids)))?;
        let playlist = rows.pop().ok_or_else(db::playlists::playlist_gone)?;
        Ok(M3uExport { playlist })
    }

    /// Write `export` to `path` as M3U; entries without a usable address are left out.
    pub fn write_m3u_export(
        &self,
        export: &M3uExport,
        path: &Path,
    ) -> Result<ExportOutcome, AppError> {
        let (path, file_name) = target_path(path, true);
        let out = m3u_export::m3u(&export.playlist.entries);
        save(&path, out.text.as_bytes())?;
        log::info!(
            "playlists exported format=m3u playlists=1 entries={} left_out={} file={file_name}",
            out.written,
            out.left_out
        );
        Ok(ExportOutcome::Saved {
            file_name,
            playlists: 1,
            entries: out.written,
            left_out: out.left_out,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Import (specs/006 research.md R9): parse once, preview, then apply what was previewed.

/// How long a preview can be applied.
pub const PREVIEW_TTL: Duration = Duration::from_secs(30 * 60);

/// The cleaned file behind the current preview.
#[derive(Debug)]
pub struct PendingImport {
    token: String,
    at: Instant,
    file: CleanFile,
}

fn expired() -> AppError {
    AppError::invalid("This preview has expired. Choose the file again.")
}

impl AppState {
    /// Read, check and clean `path`, keep it under a new token (replacing any earlier preview)
    /// and return the preview. Refused files are logged by reason only.
    pub fn preview_import_from(&self, path: &Path) -> Result<ImportPreview, AppError> {
        let doc = import::read_file(path).map_err(|refusal| {
            log::info!("playlist import refused reason={}", refusal.log_reason());
            AppError::file_refused(refusal.message())
        })?;
        let file = import::clean(&doc);
        let (playlists, limit_problem) = self.with_db(|conn| import::preview(conn, &file))?;
        log::info!(
            "playlist import previewed playlists={} channels={} skipped={}",
            file.playlists.len(),
            file.channel_count(),
            file.skipped_total()
        );
        let token = uuid::Uuid::new_v4().simple().to_string();
        let exported_at = file.exported_at.clone();
        *self
            .pending_import
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(PendingImport {
            token: token.clone(),
            at: Instant::now(),
            file,
        });
        Ok(ImportPreview::Ready {
            token,
            file_name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            exported_at,
            playlists,
            limit_problem,
        })
    }

    /// Apply the preview named by `token` in one transaction; the preview is dropped on
    /// success and kept on failure.
    pub fn apply_import(
        &self,
        token: &str,
        choices: &[ImportChoice],
    ) -> Result<ImportResult, AppError> {
        let mut slot = self
            .pending_import
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|p| p.at.elapsed() >= PREVIEW_TTL) {
            *slot = None;
        }
        let Some(pending) = slot.as_ref().filter(|p| p.token == token) else {
            return Err(expired());
        };
        let result =
            self.with_db(|conn| db::playlists::apply_import(conn, &pending.file, choices))?;
        *slot = None;
        let added: u32 = result.created.iter().map(|p| p.entry_count).sum::<u32>()
            + result.merged.iter().map(|m| m.added).sum::<u32>();
        log::info!(
            "playlist import applied created={} merged={} added={added}",
            result.created.len(),
            result.merged.len()
        );
        Ok(result)
    }

    /// Drop the preview named by `token`; other tokens are ignored.
    pub fn cancel_import(&self, token: &str) {
        let mut slot = self
            .pending_import
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|p| p.token == token) {
            *slot = None;
        }
    }

    /// Tests: make the current preview `by` older.
    #[doc(hidden)]
    pub fn age_import_preview(&self, by: Duration) {
        if let Some(p) = self
            .pending_import
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
        {
            p.at = p.at.checked_sub(by).unwrap_or(p.at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(playlist: &str, id: &str) -> StoredEntry {
        StoredEntry {
            playlist_id: playlist.into(),
            stream_key: id.into(),
            entry_id: id.into(),
            position: 0,
            name: "N".into(),
            stream_url: "http://x.test/".into(),
            logo_url: None,
            country_code: None,
            languages: "[]".into(),
            genres: "[]".into(),
            source_name: None,
            channel_id: None,
            added_at: "t".into(),
        }
    }

    #[test]
    fn removals_keep_the_newest_twenty_for_ten_minutes() {
        let start = Instant::now();
        let mut store = Removals::default();
        for i in 0..=REMOVALS_KEPT {
            store.push(entry("p", &format!("e{i}")), start);
        }
        assert!(
            store.take("p", "e0", start).is_none(),
            "the 21st push dropped the oldest"
        );
        assert!(
            store.take("other", "e1", start).is_none(),
            "another playlist's"
        );
        assert_eq!(store.take("p", "e1", start).unwrap().entry_id, "e1");
        assert!(store.take("p", "e1", start).is_none(), "taken once");
        let late = start + REMOVAL_TTL + Duration::from_secs(1);
        assert!(store.take("p", "e2", late).is_none(), "expired");
    }
}

//! Playlist methods of [`AppState`] (specs/006 contracts/commands.md "Playlists", "Entries")
//! and the in-memory store of recent removals behind Undo.
//!
//! Log lines carry counts only: never a playlist name, channel name or address (FR-032).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::{AppState, start_timeout};
use crate::db;
use crate::db::playlists::StoredEntry;
use crate::errors::AppError;
use crate::models::channel::HealthStatus;
use crate::models::playback::{PlaybackStart, PlayerChannel};
use crate::models::playlist::{
    AddToPlaylistResult, MoveResult, PlaylistEntryPage, PlaylistMembership, PlaylistSummary,
};
use crate::playback::StartRequest;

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
                    has_logo: false,
                    not_in_sources: true,
                };
                self.run_start(request, channel).await
            }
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

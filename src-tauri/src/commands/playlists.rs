//! Thin Tauri handlers for playlists and their entries (specs/006 contracts/commands.md).

use tauri::{AppHandle, Manager};

use crate::errors::AppError;
use crate::models::playback::PlaybackStart;
use crate::models::playlist::{
    AddToPlaylistResult, MoveResult, PlaylistEntryPage, PlaylistMembership, PlaylistSummary,
};
use crate::state::AppState;

type State<'a> = tauri::State<'a, AppState>;

#[tauri::command]
pub fn list_playlists(state: State<'_>) -> Result<Vec<PlaylistSummary>, AppError> {
    state.list_playlists()
}

#[tauri::command]
pub fn create_playlist(
    state: State<'_>,
    name: String,
    description: Option<String>,
) -> Result<PlaylistSummary, AppError> {
    state.create_playlist(&name, description.as_deref())
}

#[tauri::command]
pub fn update_playlist(
    state: State<'_>,
    playlist_id: String,
    name: Option<String>,
    description: Option<String>,
) -> Result<PlaylistSummary, AppError> {
    state.update_playlist(&playlist_id, name.as_deref(), description.as_deref())
}

#[tauri::command]
pub fn delete_playlist(state: State<'_>, playlist_id: String) -> Result<(), AppError> {
    state.delete_playlist(&playlist_id)
}

#[tauri::command]
pub fn get_playlist(state: State<'_>, playlist_id: String) -> Result<PlaylistSummary, AppError> {
    state.get_playlist(&playlist_id)
}

#[tauri::command]
pub fn list_playlist_entries(
    state: State<'_>,
    playlist_id: String,
    offset: u32,
    limit: u32,
) -> Result<PlaylistEntryPage, AppError> {
    state.list_playlist_entries(&playlist_id, offset, limit)
}

#[tauri::command]
pub fn playlists_for_channel(
    state: State<'_>,
    channel_id: String,
) -> Result<Vec<PlaylistMembership>, AppError> {
    state.playlists_for_channel(&channel_id)
}

#[tauri::command]
pub fn add_to_playlist(
    state: State<'_>,
    playlist_id: String,
    channel_id: String,
) -> Result<AddToPlaylistResult, AppError> {
    state.add_to_playlist(&playlist_id, &channel_id)
}

#[tauri::command]
pub fn create_playlist_with_channel(
    state: State<'_>,
    name: String,
    channel_id: String,
) -> Result<PlaylistSummary, AppError> {
    state.create_playlist_with_channel(&name, &channel_id)
}

#[tauri::command]
pub fn remove_from_playlist(
    state: State<'_>,
    playlist_id: String,
    entry_id: String,
) -> Result<PlaylistSummary, AppError> {
    state.remove_from_playlist(&playlist_id, &entry_id)
}

#[tauri::command]
pub fn undo_remove_from_playlist(
    state: State<'_>,
    playlist_id: String,
    entry_id: String,
) -> Result<PlaylistSummary, AppError> {
    state.undo_remove_from_playlist(&playlist_id, &entry_id)
}

#[tauri::command]
pub fn remove_channel_from_playlist(
    state: State<'_>,
    playlist_id: String,
    channel_id: String,
) -> Result<PlaylistSummary, AppError> {
    state.remove_channel_from_playlist(&playlist_id, &channel_id)
}

#[tauri::command]
pub fn move_playlist_entry(
    state: State<'_>,
    playlist_id: String,
    entry_id: String,
    to_position: u32,
) -> Result<MoveResult, AppError> {
    state.move_playlist_entry(&playlist_id, &entry_id, to_position)
}

#[tauri::command]
pub async fn play_playlist_entry(
    app: AppHandle,
    playlist_id: String,
    entry_id: String,
) -> Result<PlaybackStart, AppError> {
    app.state::<AppState>()
        .play_playlist_entry(&playlist_id, &entry_id)
        .await
}

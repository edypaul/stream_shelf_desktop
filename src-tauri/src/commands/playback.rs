//! Thin Tauri handlers for playback and Recently Played (contracts/commands.md).

use tauri::{AppHandle, Manager, WebviewWindow};

use crate::errors::AppError;
use crate::models::playback::{PlaybackFailure, PlaybackStart};
use crate::state::AppState;

#[tauri::command]
pub async fn start_playback(app: AppHandle, channel_id: String) -> Result<PlaybackStart, AppError> {
    app.state::<AppState>().start_playback(&channel_id).await
}

/// `None` stops whatever plays or is starting (a Close while "Starting…").
#[tauri::command]
pub fn stop_playback(state: tauri::State<'_, AppState>, session_id: Option<String>) {
    match session_id {
        Some(id) => state.stop_playback_session(&id),
        None => state.stop_playback(),
    }
}

/// The gateway's recorded reason for a session that stopped playing (research.md R8).
#[tauri::command]
pub fn playback_failure(
    state: tauri::State<'_, AppState>,
    session_id: String,
) -> Option<PlaybackFailure> {
    state.playback_failure(&session_id)
}

/// Full screen from Rust (research.md R10), so the webview needs no window permission.
#[tauri::command]
pub fn set_player_fullscreen(window: WebviewWindow, on: bool) -> Result<(), AppError> {
    window.set_fullscreen(on).map_err(AppError::internal)
}

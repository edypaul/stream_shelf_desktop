//! Thin Tauri handlers for export and import (specs/006 contracts/commands.md "Export and
//! import"). The native save and open dialogs are opened here, in Rust: the webview never
//! supplies a path and gets no dialog or filesystem capability (research.md R11).

use std::path::PathBuf;

use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::errors::AppError;
use crate::models::playlist::{ExportOutcome, ImportChoice, ImportPreview, ImportResult};
use crate::portability::file::EXTENSION;
use crate::state::AppState;

/// Blocks until the user picks where to save or closes the dialog.
fn pick_save(app: &AppHandle, filter: &str, extensions: &[&str], name: &str) -> Option<PathBuf> {
    app.dialog()
        .file()
        .add_filter(filter, extensions)
        .set_file_name(name)
        .blocking_save_file()
        .and_then(|file| file.into_path().ok())
}

/// Run `f` off the main thread under the file-dialog guard.
pub(crate) async fn with_dialog<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&AppHandle, &AppState) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _guard = state
            .try_begin_file_dialog()
            .ok_or_else(AppError::dialog_busy)?;
        f(&app, &state)
    })
    .await
    .map_err(AppError::internal)?
}

/// One, several or (with `null`) every playlist to a version 1 file.
#[tauri::command]
pub async fn export_playlists(
    app: AppHandle,
    playlist_ids: Option<Vec<String>>,
) -> Result<ExportOutcome, AppError> {
    with_dialog(app, move |app, state| {
        let export = state.prepare_json_export(playlist_ids.as_deref())?;
        let Some(path) = pick_save(
            app,
            "StreamShelf playlists",
            &[EXTENSION],
            &export.suggested_file_name(),
        ) else {
            return Ok(ExportOutcome::Cancelled);
        };
        state.write_json_export(&export, &path)
    })
    .await
}

/// One playlist as M3U.
#[tauri::command]
pub async fn export_playlist_m3u(
    app: AppHandle,
    playlist_id: String,
) -> Result<ExportOutcome, AppError> {
    with_dialog(app, move |app, state| {
        let export = state.prepare_m3u_export(&playlist_id)?;
        let Some(path) = pick_save(app, "M3U playlist", &["m3u"], &export.suggested_file_name())
        else {
            return Ok(ExportOutcome::Cancelled);
        };
        state.write_m3u_export(&export, &path)
    })
    .await
}

/// Blocks until the user picks a file or closes the dialog.
fn pick_open(app: &AppHandle) -> Option<PathBuf> {
    app.dialog()
        .file()
        .add_filter("StreamShelf playlists", &[EXTENSION, "json"])
        .blocking_pick_file()
        .and_then(|file| file.into_path().ok())
}

/// Choose a playlist file and preview it; nothing is written (FR-022).
#[tauri::command]
pub async fn preview_playlist_import(app: AppHandle) -> Result<ImportPreview, AppError> {
    with_dialog(app, |app, state| {
        let Some(path) = pick_open(app) else {
            return Ok(ImportPreview::Cancelled);
        };
        state.preview_import_from(&path)
    })
    .await
}

/// Apply the previewed import in one transaction (FR-030).
#[tauri::command]
pub async fn apply_playlist_import(
    app: AppHandle,
    token: String,
    choices: Vec<ImportChoice>,
) -> Result<ImportResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>().apply_import(&token, &choices)
    })
    .await
    .map_err(AppError::internal)?
}

/// Drop the preview; unknown tokens are ignored.
#[tauri::command]
pub fn cancel_playlist_import(state: tauri::State<'_, AppState>, token: String) {
    state.cancel_import(&token);
}

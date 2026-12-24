//! Thin Tauri handlers for TV guides (specs/009-tv-guide contracts/commands.md). The file
//! picker opens here, in Rust: the webview never supplies a path.

use std::path::PathBuf;

use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tokio_util::sync::CancellationToken;

use crate::errors::AppError;
use crate::guide_fetch;
use crate::models::guide::{GuideOutcome, GuideSummary, NowNext};
use crate::state::{AppState, GuideTarget};

/// Blocks until the user picks a guide file or closes the picker.
fn pick_guide(app: &AppHandle) -> Option<PathBuf> {
    app.dialog()
        .file()
        .add_filter("TV guide", &["xml", "xmltv", "gz"])
        .blocking_pick_file()
        .and_then(|file| file.into_path().ok())
}

/// Take the busy guard, show the picker, then read, all off the main thread.
async fn pick_and_read(app: AppHandle, target: GuideTarget) -> Result<GuideOutcome, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let guard = state.try_begin_import().ok_or_else(AppError::busy)?;
        let Some(path) = pick_guide(&app) else {
            return Ok(GuideOutcome::Cancelled);
        };
        state.read_guide_file(&guard, &path, target)
    })
    .await
    .map_err(AppError::internal)?
}

fn net(state: &AppState) -> Result<std::sync::Arc<crate::net::Net>, AppError> {
    state
        .net()
        .cloned()
        .ok_or_else(|| AppError::internal("network client unavailable"))
}

#[tauri::command]
pub fn list_guides(state: tauri::State<'_, AppState>) -> Result<Vec<GuideSummary>, AppError> {
    state.list_guides()
}

#[tauri::command]
pub async fn add_guide_from_file(
    app: AppHandle,
    name: Option<String>,
) -> Result<GuideOutcome, AppError> {
    pick_and_read(app, GuideTarget::New { name }).await
}

#[tauri::command]
pub async fn update_guide_from_file(
    app: AppHandle,
    guide_id: String,
) -> Result<GuideOutcome, AppError> {
    pick_and_read(app, GuideTarget::Existing { guide_id }).await
}

#[tauri::command]
pub async fn add_guide_from_url(
    app: AppHandle,
    url: String,
    name: Option<String>,
) -> Result<GuideOutcome, AppError> {
    let state = app.state::<AppState>();
    let net = net(&state)?;
    guide_fetch::add_from_url(state.db(), &net, state.imports(), &url, name).await
}

#[tauri::command]
pub async fn add_guide_from_source(
    app: AppHandle,
    source_id: String,
) -> Result<GuideOutcome, AppError> {
    let state = app.state::<AppState>();
    let net = net(&state)?;
    guide_fetch::add_from_source(state.db(), &net, state.imports(), &source_id).await
}

#[tauri::command]
pub async fn refresh_guide(app: AppHandle, guide_id: String) -> Result<GuideOutcome, AppError> {
    let state = app.state::<AppState>();
    let net = net(&state)?;
    guide_fetch::refresh(
        state.db(),
        &net,
        state.imports(),
        &guide_id,
        &CancellationToken::new(),
    )
    .await
}

#[tauri::command]
pub fn rename_guide(
    state: tauri::State<'_, AppState>,
    guide_id: String,
    name: String,
) -> Result<GuideSummary, AppError> {
    state.rename_guide(&guide_id, &name)
}

#[tauri::command]
pub fn set_guide_enabled(
    state: tauri::State<'_, AppState>,
    guide_id: String,
    enabled: bool,
) -> Result<GuideSummary, AppError> {
    state.set_guide_enabled(&guide_id, enabled)
}

#[tauri::command]
pub fn remove_guide(state: tauri::State<'_, AppState>, guide_id: String) -> Result<(), AppError> {
    state.remove_guide(&guide_id)
}

/// Read-only; contacts nothing (contracts/commands.md `get_now_next`).
#[tauri::command]
pub fn get_now_next(
    state: tauri::State<'_, AppState>,
    channel_id: String,
) -> Result<NowNext, AppError> {
    state.now_next(&channel_id)
}

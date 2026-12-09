//! contracts/commands.md → list_sources, add_source_from_file, update_source_from_file,
//! rename_source, set_source_enabled, remove_source; 003: add_source_from_url,
//! refresh_source.
//!
//! The native picker is opened here, in Rust: the webview never supplies a path and gets
//! no dialog or filesystem capability (research.md R2).

use std::path::PathBuf;

use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use tokio_util::sync::CancellationToken;

use crate::catalog_fetch;
use crate::db::sources;
use crate::errors::AppError;
use crate::ingest::{self, ImportTarget};
use crate::models::source::{ImportOutcome, RefreshOutcome, SourceFormat, SourceSummary};
use crate::state::AppState;

/// Blocks until the user picks a file or closes the picker.
fn pick_playlist(app: &AppHandle) -> Option<PathBuf> {
    app.dialog()
        .file()
        .add_filter("Playlist", &["m3u", "m3u8"])
        .blocking_pick_file()
        .and_then(|file| file.into_path().ok())
}

/// Take the busy guard, show the picker, then import — all off the main thread.
async fn pick_and_import(app: AppHandle, target: ImportTarget) -> Result<ImportOutcome, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let guard = state.try_begin_import().ok_or_else(AppError::busy)?;
        let Some(path) = pick_playlist(&app) else {
            return Ok(ImportOutcome::Cancelled);
        };
        let outcome = ingest::import_from_path(&state, &guard, &path, target)?;
        state.scans().sources_changed();
        Ok(outcome)
    })
    .await
    .map_err(AppError::internal)?
}

#[tauri::command]
pub fn list_sources(state: tauri::State<'_, AppState>) -> Result<Vec<SourceSummary>, AppError> {
    state.with_db(|conn| sources::list(conn))
}

#[tauri::command]
pub async fn add_source_from_file(
    app: AppHandle,
    display_name: Option<String>,
) -> Result<ImportOutcome, AppError> {
    let display_name = match display_name {
        Some(name) if !name.trim().is_empty() => Some(sources::validate_display_name(&name)?),
        _ => None,
    };
    pick_and_import(app, ImportTarget::New { display_name }).await
}

#[tauri::command]
pub async fn update_source_from_file(
    app: AppHandle,
    source_id: String,
) -> Result<ImportOutcome, AppError> {
    let format = app
        .state::<AppState>()
        .with_db(|conn| sources::format_of(conn, &source_id))?;
    match format {
        None => return Err(AppError::not_found("source")),
        Some(SourceFormat::M3u) => {
            return Err(AppError::invalid(
                "This source is a web catalog. Use Refresh now instead.",
            ));
        }
        Some(SourceFormat::UserM3u) => {}
    }
    pick_and_import(app, ImportTarget::Existing { source_id }).await
}

/// Download and import a catalog from a web address (FR-030, FR-031).
#[tauri::command]
pub async fn add_source_from_url(
    app: AppHandle,
    url: String,
    display_name: Option<String>,
) -> Result<ImportOutcome, AppError> {
    let state = app.state::<AppState>();
    let net = state
        .net()
        .cloned()
        .ok_or_else(|| AppError::internal("network client unavailable"))?;
    let outcome =
        catalog_fetch::add_from_url(state.db(), &net, state.imports(), &url, display_name).await?;
    state.scans().sources_changed();
    Ok(outcome)
}

/// Refresh one web catalog now (FR-032).
#[tauri::command]
pub async fn refresh_source(app: AppHandle, source_id: String) -> Result<RefreshOutcome, AppError> {
    let state = app.state::<AppState>();
    let net = state
        .net()
        .cloned()
        .ok_or_else(|| AppError::internal("network client unavailable"))?;
    let outcome = catalog_fetch::refresh_source(
        state.db(),
        &net,
        state.imports(),
        &source_id,
        &CancellationToken::new(),
    )
    .await?;
    state.scans().sources_changed();
    Ok(outcome)
}

#[tauri::command]
pub fn rename_source(
    state: tauri::State<'_, AppState>,
    source_id: String,
    display_name: String,
) -> Result<SourceSummary, AppError> {
    state.with_db(|conn| sources::rename(conn, &source_id, &display_name))
}

#[tauri::command]
pub fn set_source_enabled(
    state: tauri::State<'_, AppState>,
    source_id: String,
    enabled: bool,
) -> Result<SourceSummary, AppError> {
    let source = state.with_db(|conn| sources::set_enabled(conn, &source_id, enabled))?;
    state.scans().sources_changed();
    Ok(source)
}

/// 007 contracts/commands.md → open_source_terms: the stored terms page, opened from Rust.
#[tauri::command]
pub async fn open_source_terms(app: AppHandle, source_id: String) -> Result<(), AppError> {
    let url = app
        .state::<AppState>()
        .with_db(|conn| sources::terms_url(conn, &source_id))?;
    let host = super::shell::open_web_page_off_main(app, url.to_string()).await?;
    log::info!("source terms opened host={host}");
    Ok(())
}

#[tauri::command]
pub fn remove_source(state: tauri::State<'_, AppState>, source_id: String) -> Result<(), AppError> {
    if state.is_importing() {
        return Err(AppError::busy());
    }
    state.with_db(|conn| sources::remove(conn, &source_id))?;
    state.scans().sources_changed();
    Ok(())
}

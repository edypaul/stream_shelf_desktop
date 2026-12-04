//! contracts/commands.md → get_settings, update_settings, reset_settings.

use crate::db::settings as repo;
use crate::errors::AppError;
use crate::models::settings::{Settings, SettingsPatch};
use crate::state::AppState;

#[tauri::command]
pub fn get_settings(state: tauri::State<'_, AppState>) -> Result<Settings, AppError> {
    state.with_db(|conn| repo::load(conn))
}

#[tauri::command]
pub fn update_settings(
    state: tauri::State<'_, AppState>,
    patch: SettingsPatch,
) -> Result<Settings, AppError> {
    state.with_db(|conn| repo::update(conn, &patch))
}

#[tauri::command]
pub fn reset_settings(state: tauri::State<'_, AppState>) -> Result<Settings, AppError> {
    state.with_db(repo::reset)
}

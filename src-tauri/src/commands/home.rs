//! Thin Tauri handler for the Home screen (specs/008-home-screen contracts/commands.md).

use crate::errors::AppError;
use crate::models::home::HomeView;
use crate::state::AppState;

/// The Home view: library state, hero and rows. Read-only; contacts nothing.
#[tauri::command]
pub fn get_home(state: tauri::State<'_, AppState>) -> Result<HomeView, AppError> {
    state.home()
}

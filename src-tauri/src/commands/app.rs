use crate::models::app_status::AppStatus;
use crate::state::AppState;

/// contracts/commands.md → get_app_status. Never fails: data-store problems are
/// reported inside `dataStore` so the UI can show the error screen.
#[tauri::command]
pub fn get_app_status(state: tauri::State<'_, AppState>) -> AppStatus {
    state.status().clone()
}

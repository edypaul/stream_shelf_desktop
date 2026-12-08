use std::path::PathBuf;

use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::commands::portability::with_dialog;
use crate::commands::shell;
use crate::db::recovery;
use crate::errors::AppError;
use crate::models::app_status::{
    AppStatus, DataStoreErrorCode, DataStoreState, DiagnosticsSaveOutcome, RecoveryAction,
};
use crate::state::{AppState, diagnostics_file_name};

/// contracts/commands.md → get_app_status. Never fails: data-store problems are
/// reported inside `dataStore` so the UI can show the recovery screen.
#[tauri::command]
pub fn get_app_status(state: tauri::State<'_, AppState>) -> AppStatus {
    state.status().clone()
}

/// 007 contracts/commands.md → recover_data_store. Allowed only while the store is damaged.
/// Moves the damaged file aside (and copies in the newest readable backup for a restore),
/// then restarts the app. Logs the action and the backup's version, never a path.
#[tauri::command]
pub async fn recover_data_store(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    action: RecoveryAction,
) -> Result<(), AppError> {
    let status = state.status();
    let DataStoreState::Error {
        code: DataStoreErrorCode::DataStoreCorrupt,
        ..
    } = status.data_store
    else {
        return Err(AppError::invalid("There is nothing to recover."));
    };
    let data_dir = PathBuf::from(&status.data_dir);
    let at = chrono::Local::now().naive_local();
    let outcome = tauri::async_runtime::spawn_blocking(move || match action {
        RecoveryAction::RestoreLatest => {
            recovery::restore_latest(&data_dir, at).map(|r| Some(r.backup_version))
        }
        RecoveryAction::StartEmpty => recovery::start_empty(&data_dir, at).map(|_| None),
    })
    .await
    .map_err(AppError::internal)?;
    match outcome {
        Ok(backup) => {
            match backup {
                Some(v) => log::info!("data store recovery action={} backup=v{v}", action.as_str()),
                None => log::info!("data store recovery action={}", action.as_str()),
            }
            app.restart()
        }
        Err(err) => {
            log::warn!(
                "data store recovery action={} failed: {}",
                action.as_str(),
                err.detail()
            );
            Err(AppError::invalid(err.user_message()))
        }
    }
}

/// 007 contracts/commands.md → open_data_folder. Works in the ready and error states.
#[tauri::command]
pub async fn open_data_folder(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), AppError> {
    let dir = PathBuf::from(&state.status().data_dir);
    shell::open_folder_off_main(app, dir, "data").await
}

/// The folder the log plugin writes to.
fn log_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    app.path().app_log_dir().map_err(AppError::internal)
}

/// 007 contracts/commands.md → open_log_folder. Works in the ready and error states.
#[tauri::command]
pub async fn open_log_folder(app: AppHandle) -> Result<(), AppError> {
    let dir = log_dir(&app)?;
    shell::open_folder_off_main(app, dir, "log").await
}

/// 007 contracts/commands.md → save_diagnostics_report. The save dialog opens here, in Rust,
/// under the file-dialog guard; the report is built and written on the same worker thread.
/// The log records the number of log lines, never the file name the user typed.
#[tauri::command]
pub async fn save_diagnostics_report(app: AppHandle) -> Result<DiagnosticsSaveOutcome, AppError> {
    with_dialog(app, |app, state| {
        let mut dialog = app
            .dialog()
            .file()
            .add_filter("Text file", &["txt"])
            .set_file_name(diagnostics_file_name());
        if let Ok(documents) = app.path().document_dir() {
            dialog = dialog.set_directory(documents);
        }
        let Some(path) = dialog
            .blocking_save_file()
            .and_then(|file| file.into_path().ok())
        else {
            return Ok(DiagnosticsSaveOutcome::Cancelled);
        };
        state.save_diagnostics_report(&path, &log_dir(app)?)?;
        Ok(DiagnosticsSaveOutcome::Saved)
    })
    .await
}

/// 007 contracts/commands.md → quit_app. Used by the recovery screen.
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    log::info!("quit requested from the recovery screen");
    app.exit(0);
}

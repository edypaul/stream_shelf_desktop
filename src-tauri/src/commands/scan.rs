//! contracts/commands.md → start_scan, cancel_scan, get_scan_status, check_channel; and the
//! Tauri event reporter for contracts/events.md. Commands only ever use the strict
//! network policy held in `AppState`.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};

use crate::errors::AppError;
use crate::models::channel::ChannelDetail;
use crate::models::scan::{
    CHANNEL_HEALTH_EVENT, ChannelHealthUpdate, ChannelHealthUpdatedEvent, SCAN_STATUS_EVENT,
    ScanStatus, ScanStatusEvent, ScanTrigger,
};
use crate::scan::ScanReporter;
use crate::state::AppState;

/// Sends scan progress to the webview as Tauri events.
pub struct TauriReporter {
    app: AppHandle,
}

impl TauriReporter {
    pub fn new(app: AppHandle) -> Arc<Self> {
        Arc::new(Self { app })
    }
}

impl ScanReporter for TauriReporter {
    fn status(&self, status: &ScanStatus) {
        if let Err(err) = self
            .app
            .emit(SCAN_STATUS_EVENT, ScanStatusEvent::new(status.clone()))
        {
            log::warn!("emitting scan status failed: {err}");
        }
    }

    fn health(&self, updates: &[ChannelHealthUpdate]) {
        if updates.is_empty() {
            return;
        }
        if let Err(err) = self.app.emit(
            CHANNEL_HEALTH_EVENT,
            ChannelHealthUpdatedEvent::new(updates.to_vec()),
        ) {
            log::warn!("emitting health updates failed: {err}");
        }
    }
}

#[tauri::command]
pub async fn start_scan(
    app: AppHandle,
    trigger: ScanTrigger,
    force: bool,
) -> Result<ScanStatus, AppError> {
    let state = app.state::<AppState>();
    if !state.status().data_store.is_ready() {
        return Err(AppError::data_store_unavailable());
    }
    state
        .scans()
        .start(trigger, force, TauriReporter::new(app.clone()))
}

#[tauri::command]
pub async fn cancel_scan(app: AppHandle) -> Result<ScanStatus, AppError> {
    let reporter = TauriReporter::new(app.clone());
    Ok(app.state::<AppState>().scans().cancel(reporter.as_ref()))
}

#[tauri::command]
pub fn get_scan_status(state: tauri::State<'_, AppState>) -> ScanStatus {
    state.scans().status()
}

#[tauri::command]
pub async fn check_channel(app: AppHandle, channel_id: String) -> Result<ChannelDetail, AppError> {
    let reporter = TauriReporter::new(app.clone());
    app.state::<AppState>()
        .scans()
        .check_channel(&channel_id, reporter.as_ref())
        .await
}

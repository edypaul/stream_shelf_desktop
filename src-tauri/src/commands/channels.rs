//! contracts/commands.md → list_source_channels, get_channel.

use crate::db::channels;
use crate::errors::AppError;
use crate::models::channel::{ChannelDetail, ChannelPage};
use crate::models::health::HealthFilter;
use crate::state::AppState;

#[tauri::command]
pub fn list_source_channels(
    state: tauri::State<'_, AppState>,
    source_id: String,
    offset: u32,
    limit: u32,
    filter: Option<HealthFilter>,
) -> Result<ChannelPage, AppError> {
    let filter = filter.unwrap_or_default();
    state.with_db(|conn| channels::page(conn, &source_id, offset, limit, filter))
}

#[tauri::command]
pub fn get_channel(
    state: tauri::State<'_, AppState>,
    channel_id: String,
) -> Result<ChannelDetail, AppError> {
    state.with_db(|conn| channels::detail(conn, &channel_id))
}

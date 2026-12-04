//! Thin Tauri handlers for Discover and the browse pages (contracts/commands.md).

use crate::db::discover;
use crate::errors::AppError;
use crate::models::discover::{DiscoverPage, DiscoverQuery};
use crate::state::AppState;

/// One page of primary channels matching the search, filters and health choice.
#[tauri::command]
pub fn discover_channels(
    state: tauri::State<'_, AppState>,
    query: DiscoverQuery,
    offset: u32,
    limit: u32,
) -> Result<DiscoverPage, AppError> {
    query.validate()?;
    state.with_db(|conn| discover::page(conn, &query, offset, limit))
}

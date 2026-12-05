//! Thin Tauri handlers for Discover and the browse pages (contracts/commands.md).

use crate::db::discover;
use crate::errors::AppError;
use crate::models::discover::{
    BrowseEntry, BrowseKind, DiscoverFacets, DiscoverPage, DiscoverQuery,
};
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

/// Counts for every filter value and health choice, given the rest of the query.
#[tauri::command]
pub fn discover_facets(
    state: tauri::State<'_, AppState>,
    query: DiscoverQuery,
) -> Result<DiscoverFacets, AppError> {
    query.validate()?;
    state.with_db(|conn| discover::facets(conn, &query))
}

/// Entries of a browse page (Countries, Languages or Genres) with working counts.
#[tauri::command]
pub fn list_browse_entries(
    state: tauri::State<'_, AppState>,
    kind: BrowseKind,
) -> Result<Vec<BrowseEntry>, AppError> {
    state.with_db(|conn| discover::browse(conn, kind))
}

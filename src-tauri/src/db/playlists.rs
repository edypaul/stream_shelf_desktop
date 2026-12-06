//! Playlists and their entries (specs/006 research.md R3–R5, R10; data-model.md `Playlist`,
//! `PlaylistEntry`). No Tauri types here (constitution Principle V).

use rusqlite::{Connection, params};

use crate::portability::entry_id;

/// Migration 0006 hook (data-model.md "Migration `0006_playlists`", step 5): set
/// `PlaylistEntry.entryId` from `PlaylistEntry.streamKey` for every row.
pub fn fill_entry_ids(conn: &Connection) -> rusqlite::Result<()> {
    let rows: Vec<(String, String)> = conn
        .prepare("SELECT playlist_id, stream_key FROM playlist_entries")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut update = conn.prepare(
        "UPDATE playlist_entries SET entry_id = ?3 WHERE playlist_id = ?1 AND stream_key = ?2",
    )?;
    for (playlist_id, stream_key) in rows {
        update.execute(params![playlist_id, stream_key, entry_id(&stream_key)])?;
    }
    Ok(())
}

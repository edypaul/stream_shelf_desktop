//! Playlists and their entries (specs/006 research.md R3–R5, R10; data-model.md `Playlist`,
//! `PlaylistEntry`). No Tauri types here (constitution Principle V).
//!
//! Functions that change more than one row take `&mut Connection` and run in one transaction.
//! Every user change sets `Playlist.updatedAt`; positions stay dense `0..n` (research.md R5).

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::discovery::normalize::country::lookup_code;
use crate::errors::AppError;
use crate::models::channel::HealthStatus;
use crate::models::health::{CannotPlay, HealthReason};
use crate::models::playlist::{
    AddToPlaylistResult, ImportChoice, ImportMode, ImportResult, MergedPlaylist, MoveResult,
    PlaylistEntry, PlaylistEntryPage, PlaylistMembership, PlaylistSummary,
};
use crate::portability::import::{CleanEntry, CleanFile, CleanPlaylist, Plan, limit_problem};
use crate::portability::{
    CHANNEL_NAME_MAX, DESCRIPTION_MAX, MAX_ENTRIES, MAX_PLAYLISTS, NAME_MAX, SOURCE_NAME_MAX,
    clean_line, clean_text, cut, entry_id, name_key,
};

/// Largest page of `entries_page` (contracts/commands.md `list_playlist_entries`).
pub const PAGE_MAX: u32 = 200;
/// Shown for a channel whose name is blank after cleaning.
const UNNAMED: &str = "Unnamed channel";

/// "This playlist no longer exists." (contracts/commands.md `get_playlist`).
pub fn playlist_gone() -> AppError {
    AppError::gone("This playlist no longer exists.")
}

fn full() -> AppError {
    AppError::invalid("This playlist is full (5,000 channels).")
}

/// One stored entry with every column, as removed (for Undo) or exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredEntry {
    pub playlist_id: String,
    pub stream_key: String,
    pub entry_id: String,
    pub position: u32,
    pub name: String,
    pub stream_url: String,
    pub logo_url: Option<String>,
    pub country_code: Option<String>,
    /// JSON array text.
    pub languages: String,
    /// JSON array text.
    pub genres: String,
    pub source_name: Option<String>,
    pub channel_id: Option<String>,
    pub added_at: String,
}

const STORED_COLUMNS: &str = "playlist_id, stream_key, entry_id, position, name, stream_url,
    logo_url, country_code, languages, genres, source_name, channel_id, added_at";

fn stored_from(r: &Row<'_>) -> rusqlite::Result<StoredEntry> {
    Ok(StoredEntry {
        playlist_id: r.get(0)?,
        stream_key: r.get(1)?,
        entry_id: r.get(2)?,
        position: r.get(3)?,
        name: r.get(4)?,
        stream_url: r.get(5)?,
        logo_url: r.get(6)?,
        country_code: r.get(7)?,
        languages: r.get(8)?,
        genres: r.get(9)?,
        source_name: r.get(10)?,
        channel_id: r.get(11)?,
        added_at: r.get(12)?,
    })
}

fn insert_stored(conn: &Connection, e: &StoredEntry) -> rusqlite::Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO playlist_entries ({STORED_COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"
        ),
        params![
            e.playlist_id,
            e.stream_key,
            e.entry_id,
            e.position,
            e.name,
            e.stream_url,
            e.logo_url,
            e.country_code,
            e.languages,
            e.genres,
            e.source_name,
            e.channel_id,
            e.added_at
        ],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Playlists

/// A cleaned, checked name and its key (data-model.md `Playlist.name`, `Playlist.nameKey`).
fn checked_name(name: &str) -> Result<(String, String), AppError> {
    let name = clean_line(name);
    if name.is_empty() {
        return Err(AppError::invalid("Enter a playlist name."));
    }
    if name.chars().count() > NAME_MAX {
        return Err(AppError::invalid(
            "Playlist names can be up to 100 characters.",
        ));
    }
    let key = name_key(&name);
    Ok((name, key))
}

/// A cleaned, checked description (data-model.md `Playlist.description`).
fn checked_description(description: &str) -> Result<String, AppError> {
    let description = clean_text(description);
    if description.chars().count() > DESCRIPTION_MAX {
        return Err(AppError::invalid(
            "Descriptions can be up to 500 characters.",
        ));
    }
    Ok(description)
}

/// Refuse `key` when another playlist than `except` has it.
fn check_free(conn: &Connection, key: &str, except: Option<&str>) -> Result<(), AppError> {
    let taken: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM playlists WHERE name_key = ?1 AND id IS NOT ?2)",
        params![key, except],
        |r| r.get(0),
    )?;
    if taken {
        return Err(AppError::invalid(
            "A playlist with this name already exists.",
        ));
    }
    Ok(())
}

const SUMMARY_SELECT: &str = "SELECT p.id, p.name, p.description,
        (SELECT count(*) FROM playlist_entries e WHERE e.playlist_id = p.id),
        p.created_at, p.updated_at
    FROM playlists p";

fn summary_from(r: &Row<'_>) -> rusqlite::Result<PlaylistSummary> {
    Ok(PlaylistSummary {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        entry_count: r.get(3)?,
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
    })
}

/// One playlist; "This playlist no longer exists." when it is gone.
pub fn get(conn: &Connection, id: &str) -> Result<PlaylistSummary, AppError> {
    conn.query_row(
        &format!("{SUMMARY_SELECT} WHERE p.id = ?1"),
        [id],
        summary_from,
    )
    .optional()?
    .ok_or_else(playlist_gone)
}

/// Every playlist, by name A–Z ignoring case (data-model.md "Order shown").
pub fn list(conn: &Connection) -> Result<Vec<PlaylistSummary>, AppError> {
    let mut stmt = conn.prepare(&format!("{SUMMARY_SELECT} ORDER BY p.name_key, p.id"))?;
    let rows = stmt
        .query_map([], summary_from)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// The `limit` playlists changed most recently, and how many there are in all (specs/008
/// research.md R6: Home's My Playlists row). Ties go by name, ignoring case.
pub fn recent(conn: &Connection, limit: usize) -> Result<(Vec<PlaylistSummary>, u32), AppError> {
    let mut stmt = conn.prepare(&format!(
        "{SUMMARY_SELECT} ORDER BY p.updated_at DESC, p.name_key, p.id LIMIT ?1"
    ))?;
    let items = stmt
        .query_map([i64::try_from(limit).unwrap_or(i64::MAX)], summary_from)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let total = u32::try_from(count_all(conn)?).unwrap_or(u32::MAX);
    Ok((items, total))
}

/// How many playlists there are.
pub fn count_all(conn: &Connection) -> Result<usize, AppError> {
    let n: i64 = conn.query_row("SELECT count(*) FROM playlists", [], |r| r.get(0))?;
    Ok(usize::try_from(n).unwrap_or(usize::MAX))
}

fn new_playlist_id() -> String {
    format!("pl_{}", uuid::Uuid::new_v4().simple())
}

/// Insert a playlist with a checked name; no transaction of its own.
fn insert_playlist(
    conn: &Connection,
    name: &str,
    description: &str,
) -> Result<PlaylistSummary, AppError> {
    let (name, key) = checked_name(name)?;
    let description = checked_description(description)?;
    check_free(conn, &key, None)?;
    if count_all(conn)? >= MAX_PLAYLISTS {
        return Err(AppError::invalid("You can have up to 500 playlists."));
    }
    let id = new_playlist_id();
    let now = super::now();
    conn.execute(
        "INSERT INTO playlists (id, name, name_key, description, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, name, key, description, now],
    )?;
    get(conn, &id)
}

/// Create a playlist (contracts/commands.md `create_playlist`).
pub fn create(
    conn: &Connection,
    name: &str,
    description: Option<&str>,
) -> Result<PlaylistSummary, AppError> {
    insert_playlist(conn, name, description.unwrap_or(""))
}

/// Rename and/or describe (contracts/commands.md `update_playlist`); sets `updatedAt`.
pub fn update(
    conn: &Connection,
    id: &str,
    name: Option<&str>,
    description: Option<&str>,
) -> Result<PlaylistSummary, AppError> {
    let current = get(conn, id)?;
    let (name, key) = match name {
        Some(name) => checked_name(name)?,
        None => (current.name.clone(), name_key(&current.name)),
    };
    let description = match description {
        Some(d) => checked_description(d)?,
        None => current.description.clone(),
    };
    check_free(conn, &key, Some(id))?;
    conn.execute(
        "UPDATE playlists SET name = ?2, name_key = ?3, description = ?4, updated_at = ?5
         WHERE id = ?1",
        params![id, name, key, description, super::now()],
    )?;
    get(conn, id)
}

/// Delete a playlist and, by cascade, its entries; nothing else (FR-003). Returns how many
/// entries it had.
pub fn delete(conn: &Connection, id: &str) -> Result<u32, AppError> {
    let entries = get(conn, id)?.entry_count;
    conn.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
    Ok(entries)
}

fn touch(conn: &Connection, id: &str) -> Result<(), AppError> {
    conn.execute(
        "UPDATE playlists SET updated_at = ?2 WHERE id = ?1",
        params![id, super::now()],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Snapshots (research.md R4)

/// A channel's details as saved in an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    channel_id: String,
    stream_key: String,
    name: String,
    stream_url: String,
    logo_url: Option<String>,
    country_code: Option<String>,
    languages: String,
    genres: String,
    source_name: Option<String>,
}

/// Columns read by [`snapshot_from`], for a channel `c` joined to its source `s`.
const SNAPSHOT_COLUMNS: &str = "c.id, c.stream_key, c.name, c.stream_url, c.logo_url,
    c.country_code,
    (SELECT json_group_array(language)
       FROM (SELECT language FROM channel_languages WHERE channel_id = c.id ORDER BY language)),
    (SELECT json_group_array(genre)
       FROM (SELECT genre FROM channel_genres WHERE channel_id = c.id ORDER BY genre)),
    s.display_name";

fn snapshot_from(r: &Row<'_>) -> rusqlite::Result<Snapshot> {
    let name = cut(&clean_line(&r.get::<_, String>(2)?), CHANNEL_NAME_MAX).0;
    let source_name: Option<String> = r.get(8)?;
    Ok(Snapshot {
        channel_id: r.get(0)?,
        stream_key: r.get(1)?,
        name: if name.is_empty() {
            UNNAMED.to_owned()
        } else {
            name
        },
        stream_url: r.get(3)?,
        logo_url: r.get(4)?,
        country_code: r.get(5)?,
        languages: r.get(6)?,
        genres: r.get(7)?,
        source_name: source_name
            .map(|s| cut(&clean_line(&s), SOURCE_NAME_MAX).0)
            .filter(|s| !s.is_empty()),
    })
}

/// The snapshot to save for `channel_id`: from the primary channel of its stream when there
/// is one, else from the channel itself. `channel` not found when it is gone.
fn snapshot_for_channel(conn: &Connection, channel_id: &str) -> Result<Snapshot, AppError> {
    conn.query_row(
        &format!(
            "SELECT {SNAPSHOT_COLUMNS}
             FROM channels c JOIN sources s ON s.id = c.source_id
             WHERE c.stream_key = (SELECT stream_key FROM channels WHERE id = ?1)
             ORDER BY c.is_primary DESC, c.id = ?1 DESC, c.id
             LIMIT 1"
        ),
        [channel_id],
        snapshot_from,
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("channel"))
}

fn stream_key_of(conn: &Connection, channel_id: &str) -> Result<String, AppError> {
    conn.query_row(
        "SELECT stream_key FROM channels WHERE id = ?1",
        [channel_id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("channel"))
}

/// Set the snapshot of connected entries of `playlist_id` from their primary channel where
/// anything differs, for the rows at `offset..offset+limit` in position order (`limit` -1 =
/// all). `updatedAt` is not changed (research.md R4).
pub fn refresh_snapshots(
    conn: &Connection,
    playlist_id: &str,
    offset: u32,
    limit: i64,
) -> Result<(), AppError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SNAPSHOT_COLUMNS}, e.name, e.stream_url, e.logo_url, e.country_code,
                e.languages, e.genres, e.source_name, e.channel_id
         FROM playlist_entries e
         JOIN channels c ON c.stream_key = e.stream_key AND +c.is_primary = 1
         JOIN sources s ON s.id = c.source_id
         WHERE e.playlist_id = ?1
         ORDER BY e.position
         LIMIT ?2 OFFSET ?3"
    ))?;
    let stale: Vec<Snapshot> = stmt
        .query_map(params![playlist_id, limit, offset], |r| {
            let now = snapshot_from(r)?;
            let saved = Snapshot {
                channel_id: r.get::<_, Option<String>>(16)?.unwrap_or_default(),
                stream_key: now.stream_key.clone(),
                name: r.get(9)?,
                stream_url: r.get(10)?,
                logo_url: r.get(11)?,
                country_code: r.get(12)?,
                languages: r.get(13)?,
                genres: r.get(14)?,
                source_name: r.get(15)?,
            };
            Ok((now != saved).then_some(now))
        })?
        .filter_map(Result::transpose)
        .collect::<rusqlite::Result<_>>()?;
    if stale.is_empty() {
        return Ok(());
    }
    // One savepoint for all rows: outside a transaction each UPDATE would otherwise commit
    // (and flush to disk) on its own. A savepoint also nests inside a caller's transaction.
    conn.execute_batch("SAVEPOINT refresh_snapshots")?;
    let result = (|| -> Result<(), AppError> {
        let mut update = conn.prepare_cached(
            "UPDATE playlist_entries
             SET name = ?3, stream_url = ?4, logo_url = ?5, country_code = ?6, languages = ?7,
                 genres = ?8, source_name = ?9, channel_id = ?10
             WHERE playlist_id = ?1 AND stream_key = ?2",
        )?;
        for s in stale {
            update.execute(params![
                playlist_id,
                s.stream_key,
                s.name,
                s.stream_url,
                s.logo_url,
                s.country_code,
                s.languages,
                s.genres,
                s.source_name,
                s.channel_id
            ])?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => conn.execute_batch("RELEASE refresh_snapshots")?,
        Err(_) => conn.execute_batch("ROLLBACK TO refresh_snapshots; RELEASE refresh_snapshots")?,
    }
    result
}

// ---------------------------------------------------------------------------------------------
// Entries

fn count_entries(conn: &Connection, playlist_id: &str) -> Result<u32, AppError> {
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM playlist_entries WHERE playlist_id = ?1",
        [playlist_id],
        |r| r.get(0),
    )?;
    Ok(u32::try_from(n).unwrap_or(u32::MAX))
}

fn holds_stream(conn: &Connection, playlist_id: &str, stream_key: &str) -> Result<bool, AppError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM playlist_entries
                        WHERE playlist_id = ?1 AND stream_key = ?2)",
        params![playlist_id, stream_key],
        |r| r.get(0),
    )?)
}

/// Append `channel_id`'s stream; no transaction of its own.
fn append_channel(
    conn: &Connection,
    playlist_id: &str,
    channel_id: &str,
) -> Result<AddToPlaylistResult, AppError> {
    get(conn, playlist_id)?;
    let snap = snapshot_for_channel(conn, channel_id)?;
    if holds_stream(conn, playlist_id, &snap.stream_key)? {
        return Ok(AddToPlaylistResult::AlreadyThere {
            playlist: get(conn, playlist_id)?,
        });
    }
    let position = count_entries(conn, playlist_id)?;
    if position as usize >= MAX_ENTRIES {
        return Err(full());
    }
    insert_stored(
        conn,
        &StoredEntry {
            playlist_id: playlist_id.to_owned(),
            entry_id: entry_id(&snap.stream_key),
            stream_key: snap.stream_key,
            position,
            name: snap.name,
            stream_url: snap.stream_url,
            logo_url: snap.logo_url,
            country_code: snap.country_code,
            languages: snap.languages,
            genres: snap.genres,
            source_name: snap.source_name,
            channel_id: Some(snap.channel_id),
            added_at: super::now(),
        },
    )?;
    touch(conn, playlist_id)?;
    Ok(AddToPlaylistResult::Added {
        playlist: get(conn, playlist_id)?,
    })
}

/// Add a channel at the end (contracts/commands.md `add_to_playlist`). A stream the playlist
/// already holds, through any source, is `already_there` and changes nothing (FR-006).
pub fn add_channel(
    conn: &mut Connection,
    playlist_id: &str,
    channel_id: &str,
) -> Result<AddToPlaylistResult, AppError> {
    let tx = conn.transaction()?;
    let result = append_channel(&tx, playlist_id, channel_id)?;
    tx.commit()?;
    Ok(result)
}

/// Create a playlist holding one channel, all or nothing (contracts/commands.md
/// `create_playlist_with_channel`).
pub fn create_with_channel(
    conn: &mut Connection,
    name: &str,
    channel_id: &str,
) -> Result<PlaylistSummary, AppError> {
    let tx = conn.transaction()?;
    let playlist = insert_playlist(&tx, name, "")?;
    append_channel(&tx, &playlist.id, channel_id)?;
    let playlist = get(&tx, &playlist.id)?;
    tx.commit()?;
    Ok(playlist)
}

/// Delete the entry for `stream_key` and close the gap; `None` when there is none.
fn take_entry(
    conn: &Connection,
    playlist_id: &str,
    stream_key: &str,
) -> Result<Option<StoredEntry>, AppError> {
    let Some(entry) = conn
        .query_row(
            &format!(
                "SELECT {STORED_COLUMNS} FROM playlist_entries
                 WHERE playlist_id = ?1 AND stream_key = ?2"
            ),
            params![playlist_id, stream_key],
            stored_from,
        )
        .optional()?
    else {
        return Ok(None);
    };
    conn.execute(
        "DELETE FROM playlist_entries WHERE playlist_id = ?1 AND stream_key = ?2",
        params![playlist_id, stream_key],
    )?;
    conn.execute(
        "UPDATE playlist_entries SET position = position - 1
         WHERE playlist_id = ?1 AND position > ?2",
        params![playlist_id, entry.position],
    )?;
    touch(conn, playlist_id)?;
    Ok(Some(entry))
}

/// Remove entry `entry_id` (contracts/commands.md `remove_from_playlist`). Returns the
/// playlist and the removed row (for Undo); `None` when the entry was already gone.
pub fn remove(
    conn: &mut Connection,
    playlist_id: &str,
    entry_id: &str,
) -> Result<(PlaylistSummary, Option<StoredEntry>), AppError> {
    let tx = conn.transaction()?;
    get(&tx, playlist_id)?;
    let key: Option<String> = tx
        .query_row(
            "SELECT stream_key FROM playlist_entries WHERE playlist_id = ?1 AND entry_id = ?2",
            params![playlist_id, entry_id],
            |r| r.get(0),
        )
        .optional()?;
    let removed = match key {
        Some(key) => take_entry(&tx, playlist_id, &key)?,
        None => None,
    };
    let playlist = get(&tx, playlist_id)?;
    tx.commit()?;
    Ok((playlist, removed))
}

/// Remove `channel_id`'s stream (contracts/commands.md `remove_channel_from_playlist`).
pub fn remove_channel(
    conn: &mut Connection,
    playlist_id: &str,
    channel_id: &str,
) -> Result<(PlaylistSummary, Option<StoredEntry>), AppError> {
    let tx = conn.transaction()?;
    get(&tx, playlist_id)?;
    let key = stream_key_of(&tx, channel_id)?;
    let removed = take_entry(&tx, playlist_id, &key)?;
    let playlist = get(&tx, playlist_id)?;
    tx.commit()?;
    Ok((playlist, removed))
}

/// Put a removed entry back at its old position, clamped to the end (contracts/commands.md
/// `undo_remove_from_playlist`). Nothing changes when the stream was added again meanwhile.
pub fn restore_removed(
    conn: &mut Connection,
    entry: &StoredEntry,
) -> Result<PlaylistSummary, AppError> {
    let tx = conn.transaction()?;
    get(&tx, &entry.playlist_id)?;
    if !holds_stream(&tx, &entry.playlist_id, &entry.stream_key)? {
        let total = count_entries(&tx, &entry.playlist_id)?;
        if total as usize >= MAX_ENTRIES {
            return Err(full());
        }
        let position = entry.position.min(total);
        tx.execute(
            "UPDATE playlist_entries SET position = position + 1
             WHERE playlist_id = ?1 AND position >= ?2",
            params![entry.playlist_id, position],
        )?;
        insert_stored(
            &tx,
            &StoredEntry {
                position,
                ..entry.clone()
            },
        )?;
        touch(&tx, &entry.playlist_id)?;
    }
    let playlist = get(&tx, &entry.playlist_id)?;
    tx.commit()?;
    Ok(playlist)
}

/// Move entry `entry_id` to `to`, clamped to `0..total-1` (contracts/commands.md
/// `move_playlist_entry`; research.md R5): the rows between shift by one. Sets `updatedAt`
/// unless the entry is already there.
pub fn move_entry(
    conn: &mut Connection,
    playlist_id: &str,
    entry_id: &str,
    to: u32,
) -> Result<MoveResult, AppError> {
    let tx = conn.transaction()?;
    get(&tx, playlist_id)?;
    let from: u32 = tx
        .query_row(
            "SELECT position FROM playlist_entries WHERE playlist_id = ?1 AND entry_id = ?2",
            params![playlist_id, entry_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::gone("This channel is no longer in this playlist."))?;
    let total = count_entries(&tx, playlist_id)?;
    let to = to.min(total.saturating_sub(1));
    if to != from {
        if from < to {
            tx.execute(
                "UPDATE playlist_entries SET position = position - 1
                 WHERE playlist_id = ?1 AND position > ?2 AND position <= ?3",
                params![playlist_id, from, to],
            )?;
        } else {
            tx.execute(
                "UPDATE playlist_entries SET position = position + 1
                 WHERE playlist_id = ?1 AND position >= ?3 AND position < ?2",
                params![playlist_id, from, to],
            )?;
        }
        tx.execute(
            "UPDATE playlist_entries SET position = ?3 WHERE playlist_id = ?1 AND entry_id = ?2",
            params![playlist_id, entry_id, to],
        )?;
        touch(&tx, playlist_id)?;
    }
    tx.commit()?;
    Ok(MoveResult {
        position: to,
        total,
    })
}

/// Every playlist with whether it holds `channel_id`'s stream and whether it is full, A–Z
/// (contracts/commands.md `playlists_for_channel`).
pub fn membership(
    conn: &Connection,
    channel_id: &str,
) -> Result<Vec<PlaylistMembership>, AppError> {
    let key = stream_key_of(conn, channel_id)?;
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name,
                EXISTS (SELECT 1 FROM playlist_entries e
                        WHERE e.playlist_id = p.id AND e.stream_key = ?1),
                (SELECT count(*) FROM playlist_entries e WHERE e.playlist_id = p.id) >= ?2
         FROM playlists p
         ORDER BY p.name_key, p.id",
    )?;
    let rows = stmt
        .query_map(params![key, MAX_ENTRIES as i64], |r| {
            Ok(PlaylistMembership {
                id: r.get(0)?,
                name: r.get(1)?,
                contains: r.get(2)?,
                full: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// One page of entries in position order, with their connection (research.md R3) and the
/// snapshots of the returned connected rows refreshed first (R4). `limit` is clamped to
/// 1–200.
pub fn entries_page(
    conn: &Connection,
    playlist_id: &str,
    offset: u32,
    limit: u32,
) -> Result<PlaylistEntryPage, AppError> {
    let limit = limit.clamp(1, PAGE_MAX);
    get(conn, playlist_id)?;
    refresh_snapshots(conn, playlist_id, offset, i64::from(limit))?;
    let total = count_entries(conn, playlist_id)?;
    // `is_primary` is set only on channels of turned-on sources, one per stream. The unary `+`
    // keeps SQLite on `idx_channels_stream_key` instead of scanning an `is_primary` index for
    // every entry (006 T064).
    let mut stmt = conn.prepare(
        "SELECT e.entry_id, e.position, e.name, c.id, c.country_name, e.country_code,
                c.logo_url IS NOT NULL, c.health_status, c.last_checked_at, c.last_error,
                e.source_name, c.cannot_play
         FROM playlist_entries e
         LEFT JOIN channels c ON c.stream_key = e.stream_key AND +c.is_primary = 1
         WHERE e.playlist_id = ?1
         ORDER BY e.position
         LIMIT ?2 OFFSET ?3",
    )?;
    let items = stmt
        .query_map(params![playlist_id, limit, offset], |r| {
            let channel_id: Option<String> = r.get(3)?;
            let connected = channel_id.is_some();
            let country_name: Option<String> = if connected {
                r.get(4)?
            } else {
                r.get::<_, Option<String>>(5)?
                    .as_deref()
                    .and_then(lookup_code)
                    .map(|c| c.name.to_owned())
            };
            Ok(PlaylistEntry {
                entry_id: r.get(0)?,
                position: r.get(1)?,
                name: r.get(2)?,
                channel_id,
                country_name,
                has_logo: r.get::<_, Option<bool>>(6)?.unwrap_or(false),
                health_status: r
                    .get::<_, Option<String>>(7)?
                    .map(|s| HealthStatus::parse(&s)),
                last_checked_at: r.get(8)?,
                health_reason: r
                    .get::<_, Option<String>>(9)?
                    .as_deref()
                    .and_then(HealthReason::parse),
                cannot_play: CannotPlay::from_db(r.get(11)?),
                source_name: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(PlaylistEntryPage {
        total,
        offset,
        items,
    })
}

/// What `play_playlist_entry` needs (research.md R12): the primary channel when connected,
/// else the saved name and address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryTarget {
    pub channel_id: Option<String>,
    pub stream_key: String,
    pub stream_url: String,
    pub name: String,
}

/// The play target of entry `entry_id`; "This channel is no longer in this playlist." when
/// the entry is gone.
pub fn entry_target(
    conn: &Connection,
    playlist_id: &str,
    entry_id: &str,
) -> Result<EntryTarget, AppError> {
    get(conn, playlist_id)?;
    conn.query_row(
        "SELECT c.id, e.stream_key, e.stream_url, e.name
         FROM playlist_entries e
         LEFT JOIN channels c ON c.stream_key = e.stream_key AND +c.is_primary = 1
         WHERE e.playlist_id = ?1 AND e.entry_id = ?2",
        params![playlist_id, entry_id],
        |r| {
            Ok(EntryTarget {
                channel_id: r.get(0)?,
                stream_key: r.get(1)?,
                stream_url: r.get(2)?,
                name: r.get(3)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::gone("This channel is no longer in this playlist."))
}

/// One playlist with every stored entry in position order, as export writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportPlaylist {
    pub summary: PlaylistSummary,
    pub entries: Vec<StoredEntry>,
}

/// The playlists to export, with their snapshots refreshed first (research.md R4): `None` =
/// every playlist, else the given ones; both in list order (name A–Z). A missing ID gives
/// "This playlist no longer exists.".
pub fn export_rows(
    conn: &mut Connection,
    ids: Option<&[String]>,
) -> Result<Vec<ExportPlaylist>, AppError> {
    let tx = conn.transaction()?;
    let mut summaries = list(&tx)?;
    if let Some(ids) = ids {
        if ids.iter().any(|id| !summaries.iter().any(|s| &s.id == id)) {
            return Err(playlist_gone());
        }
        summaries.retain(|s| ids.contains(&s.id));
    }
    let mut out = Vec::with_capacity(summaries.len());
    for summary in summaries {
        refresh_snapshots(&tx, &summary.id, 0, -1)?;
        let entries = tx
            .prepare(&format!(
                "SELECT {STORED_COLUMNS} FROM playlist_entries WHERE playlist_id = ?1
                 ORDER BY position"
            ))?
            .query_map([&summary.id], stored_from)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        out.push(ExportPlaylist { summary, entries });
    }
    tx.commit()?;
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Import (research.md R9, R10)

/// Where one cleaned entry goes: its own stream, or the stream of the channel its saved
/// `channelId` names when its address matches no channel (the fallback).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportTarget {
    /// Index into `CleanPlaylist.entries`.
    pub index: usize,
    pub stream_key: String,
    /// A primary channel has this stream.
    pub connected: bool,
    /// Set when the fallback matched: that channel supplies the saved details.
    pub via_channel: Option<String>,
}

/// The targets of one playlist, one per stream, with how many more entries the fallback
/// turned into duplicates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportTargets {
    pub targets: Vec<ImportTarget>,
    pub duplicates: u32,
}

impl ImportTargets {
    pub fn len(&self) -> usize {
        self.targets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }

    pub fn connected(&self) -> u32 {
        self.targets.iter().filter(|t| t.connected).count() as u32
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.targets.iter().map(|t| t.stream_key.as_str())
    }
}

/// Match each entry of `p` against primary channels: by stream key, then by `channelId`.
pub fn import_targets(conn: &Connection, p: &CleanPlaylist) -> Result<ImportTargets, AppError> {
    let mut by_key = conn.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM channels WHERE stream_key = ?1 AND +is_primary = 1)",
    )?;
    let mut by_id = conn.prepare_cached(
        "SELECT p.id, p.stream_key FROM channels c
         JOIN channels p ON p.stream_key = c.stream_key AND +p.is_primary = 1
         WHERE c.id = ?1",
    )?;
    let mut out = ImportTargets::default();
    let mut seen = std::collections::HashSet::new();
    for (index, e) in p.entries.iter().enumerate() {
        let target = if by_key.query_row([&e.stream_key], |r| r.get::<_, bool>(0))? {
            ImportTarget {
                index,
                stream_key: e.stream_key.clone(),
                connected: true,
                via_channel: None,
            }
        } else {
            let fallback: Option<(String, String)> = match &e.channel_id {
                Some(id) => by_id
                    .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?,
                None => None,
            };
            match fallback {
                Some((channel, key)) => ImportTarget {
                    index,
                    stream_key: key,
                    connected: true,
                    via_channel: Some(channel),
                },
                None => ImportTarget {
                    index,
                    stream_key: e.stream_key.clone(),
                    connected: false,
                    via_channel: None,
                },
            }
        };
        if seen.insert(target.stream_key.clone()) {
            out.targets.push(target);
        } else {
            out.duplicates += 1;
        }
    }
    Ok(out)
}

/// The playlist whose `name_key` is `key`.
pub fn find_by_name_key(conn: &Connection, key: &str) -> Result<Option<PlaylistSummary>, AppError> {
    Ok(conn
        .query_row(
            &format!("{SUMMARY_SELECT} WHERE p.name_key = ?1"),
            [key],
            summary_from,
        )
        .optional()?)
}

/// How many of `keys` the playlist holds.
pub fn held_count<'a>(
    conn: &Connection,
    playlist_id: &str,
    keys: impl Iterator<Item = &'a str>,
) -> Result<u32, AppError> {
    let mut stmt = conn.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM playlist_entries WHERE playlist_id = ?1 AND stream_key = ?2)",
    )?;
    let mut n = 0;
    for key in keys {
        if stmt.query_row(params![playlist_id, key], |r| r.get::<_, bool>(0))? {
            n += 1;
        }
    }
    Ok(n)
}

fn name_taken(conn: &Connection, key: &str) -> Result<bool, AppError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM playlists WHERE name_key = ?1)",
        [key],
        |r| r.get(0),
    )?)
}

/// `name`, or the first free "Name (2)", "Name (3)", … with the base cut so the result stays
/// within 100 characters (research.md R10).
fn free_name(conn: &Connection, name: &str) -> Result<String, AppError> {
    if !name_taken(conn, &name_key(name))? {
        return Ok(name.to_owned());
    }
    for n in 2.. {
        let suffix = format!(" ({n})");
        let (base, _) = cut(name, NAME_MAX - suffix.chars().count());
        let candidate = format!("{base}{suffix}");
        if !name_taken(conn, &name_key(&candidate))? {
            return Ok(candidate);
        }
    }
    unreachable!("some suffix is free")
}

fn json_list<T: serde::Serialize>(items: &[T]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".to_owned())
}

/// The row to save for one target.
fn imported_row(
    conn: &Connection,
    playlist_id: &str,
    position: u32,
    target: &ImportTarget,
    e: &CleanEntry,
    now: &str,
) -> Result<StoredEntry, AppError> {
    if let Some(channel) = &target.via_channel {
        let snap = snapshot_for_channel(conn, channel)?;
        return Ok(StoredEntry {
            playlist_id: playlist_id.to_owned(),
            entry_id: entry_id(&snap.stream_key),
            stream_key: snap.stream_key,
            position,
            name: snap.name,
            stream_url: snap.stream_url,
            logo_url: snap.logo_url,
            country_code: snap.country_code,
            languages: snap.languages,
            genres: snap.genres,
            source_name: snap.source_name,
            channel_id: Some(snap.channel_id),
            added_at: now.to_owned(),
        });
    }
    Ok(StoredEntry {
        playlist_id: playlist_id.to_owned(),
        entry_id: entry_id(&e.stream_key),
        stream_key: e.stream_key.clone(),
        position,
        name: e.name.clone(),
        stream_url: e.stream_url.clone(),
        logo_url: e.logo_url.clone(),
        country_code: e.country_code.clone(),
        languages: json_list(&e.languages),
        genres: json_list(&e.genres),
        source_name: e.source_name.clone(),
        channel_id: e.channel_id.clone(),
        added_at: now.to_owned(),
    })
}

/// Apply a previewed import in one transaction (contracts/commands.md `apply_playlist_import`).
/// A missing choice means merge when the playlist matches one by name, else new. Merge adds
/// the streams the playlist lacks, at the end in file order; new creates a playlist with a
/// free name and the file's times. Any error leaves everything unchanged (FR-030).
pub fn apply_import(
    conn: &mut Connection,
    file: &CleanFile,
    choices: &[ImportChoice],
) -> Result<ImportResult, AppError> {
    let tx = conn.transaction()?;

    // Plan against the database as it is now, then check the limits once.
    let mut work = Vec::with_capacity(file.playlists.len());
    let mut plans = Vec::with_capacity(file.playlists.len());
    for (index, p) in file.playlists.iter().enumerate() {
        let targets = import_targets(&tx, p)?;
        let matched = find_by_name_key(&tx, &name_key(&p.name))?;
        let chosen = choices
            .iter()
            .find(|c| c.index as usize == index)
            .map(|c| c.mode);
        let merge_into = match (matched, chosen) {
            (Some(m), None | Some(ImportMode::Merge)) => Some(m),
            _ => None,
        };
        let (existing, adds) = match &merge_into {
            Some(m) => (
                m.entry_count,
                targets.len() as u32 - held_count(&tx, &m.id, targets.keys())?,
            ),
            None => (0, targets.len() as u32),
        };
        plans.push(Plan {
            name: p.name.clone(),
            new: merge_into.is_none(),
            existing,
            adds,
        });
        work.push((p, targets, merge_into));
    }
    if let Some(problem) = limit_problem(file.playlists.len(), count_all(&tx)?, &plans) {
        return Err(AppError::invalid(problem));
    }

    let now = super::now();
    let mut result = ImportResult {
        created: Vec::new(),
        merged: Vec::new(),
        skipped: file.skipped_total(),
    };
    for (p, targets, merge_into) in work {
        match merge_into {
            Some(m) => {
                let mut position = count_entries(&tx, &m.id)?;
                let mut added = 0;
                for t in &targets.targets {
                    if holds_stream(&tx, &m.id, &t.stream_key)? {
                        continue;
                    }
                    let row = imported_row(&tx, &m.id, position, t, &p.entries[t.index], &now)?;
                    insert_stored(&tx, &row)?;
                    position += 1;
                    added += 1;
                }
                if added > 0 {
                    touch(&tx, &m.id)?;
                }
                result.merged.push(MergedPlaylist {
                    playlist: get(&tx, &m.id)?,
                    added,
                });
            }
            None => {
                let name = free_name(&tx, &p.name)?;
                let created = insert_playlist(&tx, &name, &p.description)?;
                let created_at = p.created_at.clone().unwrap_or_else(|| now.clone());
                let updated_at = p.updated_at.clone().unwrap_or_else(|| now.clone());
                tx.execute(
                    "UPDATE playlists SET created_at = ?2, updated_at = ?3 WHERE id = ?1",
                    params![created.id, created_at, updated_at],
                )?;
                for (position, t) in targets.targets.iter().enumerate() {
                    let row = imported_row(
                        &tx,
                        &created.id,
                        position as u32,
                        t,
                        &p.entries[t.index],
                        &now,
                    )?;
                    insert_stored(&tx, &row)?;
                }
                result.created.push(get(&tx, &created.id)?);
            }
        }
    }
    tx.commit()?;
    Ok(result)
}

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

// 006 T011 (playlists) and T012 (entries).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::ErrorCode;

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&mut conn, Vec::new()).unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for (id, enabled) in [("on", 1), ("on2", 1), ("off", 0)] {
            conn.execute(
                "INSERT INTO sources (id, display_name, location, format, enabled, created_at,
                                      updated_at)
                 VALUES (?1, 'Source ' || ?1, ?1, 'user_m3u', ?2, 't', 't')",
                params![id, enabled],
            )
            .unwrap();
        }
        conn
    }

    /// Channel `source:key` for stream `key`; primary when `primary`.
    fn channel(conn: &Connection, source: &str, key: &str, name: &str, primary: bool) -> String {
        let id = format!("{source}:{key}");
        conn.execute(
            "INSERT INTO channels (id, name, original_name, stream_url, stream_key, source_id,
                                   country_code, country_name, logo_url, health_status,
                                   last_checked_at, last_error, is_primary, created_at,
                                   updated_at)
             VALUES (?1, ?2, ?2, 'http://' || ?3 || '.test/live.m3u8', ?3, ?4, 'FR', 'France',
                     'http://l.test/x.png', 'unavailable', '2026-12-01T00:00:00.000Z',
                     'timeout', ?5, 't', 't')",
            params![id, name, key, source, primary],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO channel_languages (channel_id, language) VALUES (?1, 'fr'), (?1, 'en')",
            [&id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO channel_genres (channel_id, genre) VALUES (?1, 'news')",
            [&id],
        )
        .unwrap();
        id
    }

    fn message(err: AppError) -> String {
        err.message
    }

    fn names(conn: &Connection, playlist: &str) -> Vec<String> {
        entries_page(conn, playlist, 0, 200)
            .unwrap()
            .items
            .into_iter()
            .map(|e| e.name)
            .collect()
    }

    fn positions(conn: &Connection, playlist: &str) -> Vec<u32> {
        conn.prepare(
            "SELECT position FROM playlist_entries WHERE playlist_id = ?1 ORDER BY position",
        )
        .unwrap()
        .query_map([playlist], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    fn age(conn: &Connection, playlist: &str) {
        conn.execute(
            "UPDATE playlists SET updated_at = '2000-01-01T00:00:00.000Z' WHERE id = ?1",
            [playlist],
        )
        .unwrap();
    }

    // ---- T011: playlists

    #[test]
    fn create_stores_a_playlist() {
        let conn = db();
        let p = create(&conn, "  Morning\tNews ", Some(" Daily\r\nshows ")).unwrap();
        assert!(p.id.starts_with("pl_"));
        assert_eq!(p.id.len(), 35);
        assert!(p.id[3..].chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(p.name, "Morning News");
        assert_eq!(p.description, "Daily\nshows");
        assert_eq!(p.entry_count, 0);
        assert_eq!(p.created_at, p.updated_at);
        assert!(p.created_at.ends_with('Z'));
        let key: String = conn
            .query_row(
                "SELECT name_key FROM playlists WHERE id = ?1",
                [&p.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(key, "morning news");
        assert_eq!(get(&conn, &p.id).unwrap(), p);
    }

    #[test]
    fn names_are_checked() {
        let conn = db();
        assert_eq!(
            message(create(&conn, " \t ", None).unwrap_err()),
            "Enter a playlist name."
        );
        assert_eq!(
            message(create(&conn, &"a".repeat(101), None).unwrap_err()),
            "Playlist names can be up to 100 characters."
        );
        create(&conn, &"é".repeat(100), None).unwrap();
        create(&conn, "École", None).unwrap();
        assert_eq!(
            message(create(&conn, " éCOLE ", None).unwrap_err()),
            "A playlist with this name already exists."
        );
        assert_eq!(
            message(create(&conn, "x", Some(&"d".repeat(501))).unwrap_err()),
            "Descriptions can be up to 500 characters."
        );
        create(&conn, "y", Some(&"d".repeat(500))).unwrap();
    }

    #[test]
    fn rename_and_describe_set_updated_at() {
        let conn = db();
        let p = create(&conn, "One", None).unwrap();
        let other = create(&conn, "Two", None).unwrap();
        age(&conn, &p.id);
        let renamed = update(&conn, &p.id, Some("Uno"), None).unwrap();
        assert_eq!(renamed.name, "Uno");
        assert_ne!(renamed.updated_at, "2000-01-01T00:00:00.000Z");
        age(&conn, &p.id);
        let described = update(&conn, &p.id, None, Some("About")).unwrap();
        assert_eq!(
            (described.name.as_str(), described.description.as_str()),
            ("Uno", "About")
        );
        assert_ne!(described.updated_at, "2000-01-01T00:00:00.000Z");
        // Changing only the case of its own name is allowed; taking another's is not.
        update(&conn, &p.id, Some("UNO"), None).unwrap();
        assert_eq!(
            message(update(&conn, &p.id, Some("two"), None).unwrap_err()),
            "A playlist with this name already exists."
        );
        assert_eq!(get(&conn, &other.id).unwrap().name, "Two");
        let gone = update(&conn, "pl_missing", Some("Z"), None).unwrap_err();
        assert_eq!(gone.code, ErrorCode::NotFound);
        assert_eq!(gone.message, "This playlist no longer exists.");
    }

    #[test]
    fn list_is_a_to_z_ignoring_case_with_counts() {
        let mut conn = db();
        let a = channel(&conn, "on", "a", "A", true);
        create(&conn, "beta", None).unwrap();
        let alpha = create(&conn, "Alpha", None).unwrap();
        create(&conn, "Gamma", None).unwrap();
        add_channel(&mut conn, &alpha.id, &a).unwrap();
        let rows = list(&conn).unwrap();
        let shown: Vec<(&str, u32)> = rows
            .iter()
            .map(|p| (p.name.as_str(), p.entry_count))
            .collect();
        assert_eq!(shown, [("Alpha", 1), ("beta", 0), ("Gamma", 0)]);
    }

    #[test]
    fn delete_removes_the_playlist_and_its_entries_only() {
        let mut conn = db();
        let a = channel(&conn, "on", "a", "A", true);
        let one = create(&conn, "One", None).unwrap();
        let two = create(&conn, "Two", None).unwrap();
        add_channel(&mut conn, &one.id, &a).unwrap();
        add_channel(&mut conn, &two.id, &a).unwrap();
        assert_eq!(delete(&conn, &one.id).unwrap(), 1);
        assert_eq!(get(&conn, &one.id).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(get(&conn, &two.id).unwrap().entry_count, 1);
        let channels: i64 = conn
            .query_row("SELECT count(*) FROM channels", [], |r| r.get(0))
            .unwrap();
        assert_eq!(channels, 1);
        let orphans: i64 = conn
            .query_row(
                "SELECT count(*) FROM playlist_entries WHERE playlist_id = ?1",
                [&one.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(orphans, 0);
    }

    // 006 T042: export_rows.
    #[test]
    fn export_rows_are_in_list_order_with_entries_in_position_order() {
        let mut conn = db();
        let a = channel(&conn, "on", "a", "A", true);
        let b = channel(&conn, "on", "b", "B", true);
        let zed = create(&conn, "zed", None).unwrap();
        let alpha = create(&conn, "Alpha", None).unwrap();
        add_channel(&mut conn, &zed.id, &b).unwrap();
        add_channel(&mut conn, &zed.id, &a).unwrap();
        let all = export_rows(&mut conn, None).unwrap();
        let names: Vec<_> = all.iter().map(|p| p.summary.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "zed"]);
        let entries: Vec<_> = all[1].entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(entries, ["B", "A"]);

        let ids = [zed.id.clone(), alpha.id.clone()];
        let chosen = export_rows(&mut conn, Some(&ids)).unwrap();
        assert_eq!(chosen.len(), 2);
        assert_eq!(
            chosen[0].summary.id, alpha.id,
            "list order, not argument order"
        );

        let gone = ["pl_missing".to_owned()];
        assert_eq!(
            message(export_rows(&mut conn, Some(&gone)).unwrap_err()),
            "This playlist no longer exists."
        );
    }

    // ---- 006 T056: apply_import

    fn import_file(playlists: &[(&str, &[(&str, &str)])]) -> CleanFile {
        use crate::portability::file::{FileChannel, FilePlaylist, PlaylistFile};
        crate::portability::import::clean(&PlaylistFile::new(
            "2026-12-06T12:00:00.000Z".to_owned(),
            "test".to_owned(),
            playlists
                .iter()
                .map(|(name, channels)| FilePlaylist {
                    name: (*name).to_owned(),
                    description: "From a file".to_owned(),
                    created_at: Some("2026-01-02T03:04:05.000Z".to_owned()),
                    updated_at: Some("2026-02-03T04:05:06.000Z".to_owned()),
                    channels: channels
                        .iter()
                        .map(|(n, key)| FileChannel {
                            name: Some((*n).to_owned()),
                            stream_url: Some(format!("http://{key}.test/live.m3u8")),
                            logo_url: Some("http://l.test/logo.png".to_owned()),
                            country_code: Some("de".to_owned()),
                            languages: vec!["de".to_owned()],
                            genres: vec!["music".to_owned()],
                            source_name: Some("Old list".to_owned()),
                            channel_id: None,
                        })
                        .collect(),
                })
                .collect(),
        ))
    }

    fn merge(index: u32) -> ImportChoice {
        ImportChoice {
            index,
            mode: ImportMode::Merge,
        }
    }

    fn as_new(index: u32) -> ImportChoice {
        ImportChoice {
            index,
            mode: ImportMode::New,
        }
    }

    #[test]
    fn merge_appends_only_missing_streams_in_file_order() {
        let mut conn = db();
        let a = channel(&conn, "on", "http://a.test/live.m3u8", "A", true);
        let b = channel(&conn, "on", "http://b.test/live.m3u8", "B", true);
        let mix = create(&conn, "Mix", None).unwrap();
        add_channel(&mut conn, &mix.id, &b).unwrap();
        add_channel(&mut conn, &mix.id, &a).unwrap();
        age(&conn, &mix.id);
        let file = import_file(&[("mix", &[("Zed", "z"), ("A again", "a"), ("Yo", "y")])]);

        let result = apply_import(&mut conn, &file, &[merge(0)]).unwrap();
        assert!(result.created.is_empty());
        assert_eq!(result.merged.len(), 1);
        assert_eq!(result.merged[0].added, 2);
        assert_eq!(result.merged[0].playlist.entry_count, 4);
        assert_eq!(names(&conn, &mix.id), ["B", "A", "Zed", "Yo"]);
        assert_eq!(positions(&conn, &mix.id), [0, 1, 2, 3]);
        assert_ne!(
            get(&conn, &mix.id).unwrap().updated_at,
            "2000-01-01T00:00:00.000Z"
        );

        // The default for a match is merge; merging again adds nothing.
        let again = apply_import(&mut conn, &file, &[]).unwrap();
        assert_eq!(again.merged[0].added, 0);
        assert_eq!(count_all(&conn).unwrap(), 1);
    }

    #[test]
    fn new_picks_a_free_name_and_keeps_the_file_times() {
        let mut conn = db();
        create(&conn, "News", None).unwrap();
        create(&conn, "news (2)", None).unwrap();
        let file = import_file(&[("News", &[("Zed", "z")]), ("Fresh", &[("Yo", "y")])]);
        let result = apply_import(&mut conn, &file, &[as_new(0)]).unwrap();
        let created: Vec<_> = result.created.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(created, ["News (3)", "Fresh"]);
        let fresh = &result.created[1];
        assert_eq!(fresh.created_at, "2026-01-02T03:04:05.000Z");
        assert_eq!(fresh.updated_at, "2026-02-03T04:05:06.000Z");
        assert_eq!(fresh.description, "From a file");

        let long = "L".repeat(100);
        create(&conn, &long, None).unwrap();
        let file = import_file(&[(&long, &[])]);
        let result = apply_import(&mut conn, &file, &[as_new(0)]).unwrap();
        let name = &result.created[0].name;
        assert_eq!(name.chars().count(), 100);
        assert!(name.ends_with("L (2)"));
    }

    #[test]
    fn imported_entries_fill_every_saved_field() {
        let mut conn = db();
        let file = import_file(&[("Saved", &[("Zed", "z")])]);
        let result = apply_import(&mut conn, &file, &[]).unwrap();
        let id = &result.created[0].id;
        let row: StoredEntry = conn
            .query_row(
                &format!("SELECT {STORED_COLUMNS} FROM playlist_entries WHERE playlist_id = ?1"),
                [id],
                stored_from,
            )
            .unwrap();
        assert_eq!(row.stream_key, "http://z.test/live.m3u8");
        assert_eq!(row.entry_id, entry_id("http://z.test/live.m3u8"));
        assert_eq!(row.position, 0);
        assert_eq!(row.name, "Zed");
        assert_eq!(row.stream_url, "http://z.test/live.m3u8");
        assert_eq!(row.logo_url.as_deref(), Some("http://l.test/logo.png"));
        assert_eq!(row.country_code.as_deref(), Some("DE"));
        assert_eq!(row.languages, r#"["de"]"#);
        assert_eq!(row.genres, r#"["music"]"#);
        assert_eq!(row.source_name.as_deref(), Some("Old list"));
        assert_eq!(row.channel_id, None);
        assert!(!row.added_at.is_empty());
    }

    #[test]
    fn a_failure_midway_changes_nothing() {
        let mut conn = db();
        let a = channel(&conn, "on", "a", "A", true);
        let mix = create(&conn, "Mix", None).unwrap();
        add_channel(&mut conn, &mix.id, &a).unwrap();
        conn.execute_batch(
            "CREATE TEMP TRIGGER boom BEFORE INSERT ON playlist_entries
             WHEN NEW.name = 'Boom' BEGIN SELECT RAISE(ABORT, 'forced'); END;",
        )
        .unwrap();
        let before_lists = list(&conn).unwrap();
        let file = import_file(&[
            ("Mix", &[("Fine", "f")]),
            ("Other", &[("Ok", "o"), ("Boom", "b")]),
        ]);
        assert!(apply_import(&mut conn, &file, &[]).is_err());
        assert_eq!(list(&conn).unwrap(), before_lists);
        assert_eq!(names(&conn, &mix.id), ["A"]);
    }

    #[test]
    fn apply_refuses_what_would_exceed_the_limits() {
        let mut conn = db();
        for i in 0..MAX_PLAYLISTS {
            create(&conn, &format!("P{i}"), None).unwrap();
        }
        let file = import_file(&[("P0", &[]), ("Brand new", &[])]);
        assert!(
            message(apply_import(&mut conn, &file, &[]).unwrap_err())
                .starts_with("Importing would make more than 500 playlists.")
        );
        // A file whose only playlist matches merges without making a new one.
        let file = import_file(&[("P0", &[("Zed", "z")])]);
        assert_eq!(
            apply_import(&mut conn, &file, &[]).unwrap().merged[0].added,
            1
        );
    }

    #[test]
    fn the_501st_playlist_is_refused() {
        let conn = db();
        for i in 0..MAX_PLAYLISTS {
            create(&conn, &format!("P{i}"), None).unwrap();
        }
        assert_eq!(
            message(create(&conn, "One more", None).unwrap_err()),
            "You can have up to 500 playlists."
        );
    }

    // ---- T012: entries

    #[test]
    fn add_appends_with_a_snapshot_from_the_primary_channel() {
        let mut conn = db();
        let other = channel(&conn, "on2", "s", "Other copy", false);
        let primary = channel(&conn, "on", "s", "  Shared\tNews ", true);
        let b = channel(&conn, "on", "b", "B", true);
        let p = create(&conn, "P", None).unwrap();
        age(&conn, &p.id);
        add_channel(&mut conn, &p.id, &b).unwrap();
        // Added through the non-primary copy: the primary's details are saved.
        let added = add_channel(&mut conn, &p.id, &other).unwrap();
        let AddToPlaylistResult::Added { playlist } = added else {
            panic!("expected added")
        };
        assert_eq!(playlist.entry_count, 2);
        assert_ne!(playlist.updated_at, "2000-01-01T00:00:00.000Z");
        let row = conn
            .query_row(
                &format!(
                    "SELECT {STORED_COLUMNS} FROM playlist_entries
                     WHERE playlist_id = ?1 AND stream_key = 's'"
                ),
                [&p.id],
                stored_from,
            )
            .unwrap();
        assert_eq!(row.position, 1);
        assert_eq!(row.entry_id, entry_id("s"));
        assert_eq!(row.name, "Shared News");
        assert_eq!(row.stream_url, "http://s.test/live.m3u8");
        assert_eq!(row.logo_url.as_deref(), Some("http://l.test/x.png"));
        assert_eq!(row.country_code.as_deref(), Some("FR"));
        assert_eq!(row.languages, r#"["en","fr"]"#);
        assert_eq!(row.genres, r#"["news"]"#);
        assert_eq!(row.source_name.as_deref(), Some("Source on"));
        assert_eq!(row.channel_id.as_deref(), Some(primary.as_str()));
        assert!(row.added_at.ends_with('Z'));
    }

    #[test]
    fn the_same_stream_is_there_once_whatever_the_source() {
        let mut conn = db();
        let first = channel(&conn, "on", "s", "S", true);
        let copy = channel(&conn, "on2", "s", "S copy", false);
        let p = create(&conn, "P", None).unwrap();
        add_channel(&mut conn, &p.id, &first).unwrap();
        age(&conn, &p.id);
        for id in [&first, &copy] {
            let again = add_channel(&mut conn, &p.id, id).unwrap();
            let AddToPlaylistResult::AlreadyThere { playlist } = again else {
                panic!("expected already_there")
            };
            assert_eq!(playlist.entry_count, 1);
            assert_eq!(
                playlist.updated_at, "2000-01-01T00:00:00.000Z",
                "nothing changed"
            );
        }
    }

    #[test]
    fn remove_closes_the_gap_and_undo_restores_the_row() {
        let mut conn = db();
        let ids: Vec<String> = ["a", "b", "c", "d"]
            .iter()
            .map(|k| channel(&conn, "on", k, &k.to_uppercase(), true))
            .collect();
        let p = create(&conn, "P", None).unwrap();
        for id in &ids {
            add_channel(&mut conn, &p.id, id).unwrap();
        }
        age(&conn, &p.id);
        let (summary, removed) = remove(&mut conn, &p.id, &entry_id("b")).unwrap();
        let removed = removed.unwrap();
        assert_eq!(summary.entry_count, 3);
        assert_ne!(summary.updated_at, "2000-01-01T00:00:00.000Z");
        assert_eq!(removed.position, 1);
        assert_eq!(names(&conn, &p.id), ["A", "C", "D"]);
        assert_eq!(positions(&conn, &p.id), [0, 1, 2]);
        // Removing it again is a no-op.
        assert!(
            remove(&mut conn, &p.id, &entry_id("b"))
                .unwrap()
                .1
                .is_none()
        );

        let restored = restore_removed(&mut conn, &removed).unwrap();
        assert_eq!(restored.entry_count, 4);
        assert_eq!(names(&conn, &p.id), ["A", "B", "C", "D"]);
        assert_eq!(positions(&conn, &p.id), [0, 1, 2, 3]);
        let row = conn
            .query_row(
                &format!(
                    "SELECT {STORED_COLUMNS} FROM playlist_entries
                     WHERE playlist_id = ?1 AND stream_key = 'b'"
                ),
                [&p.id],
                stored_from,
            )
            .unwrap();
        assert_eq!(row, removed, "every saved detail is back");

        // An old position past the end is clamped.
        let (_, last) = remove(&mut conn, &p.id, &entry_id("d")).unwrap();
        remove(&mut conn, &p.id, &entry_id("c")).unwrap();
        restore_removed(&mut conn, &last.unwrap()).unwrap();
        assert_eq!(names(&conn, &p.id), ["A", "B", "D"]);
        assert_eq!(positions(&conn, &p.id), [0, 1, 2]);
    }

    #[test]
    fn remove_channel_removes_its_stream() {
        let mut conn = db();
        let s = channel(&conn, "on", "s", "S", true);
        let copy = channel(&conn, "on2", "s", "S copy", false);
        let p = create(&conn, "P", None).unwrap();
        add_channel(&mut conn, &p.id, &s).unwrap();
        let (summary, removed) = remove_channel(&mut conn, &p.id, &copy).unwrap();
        assert_eq!(summary.entry_count, 0);
        assert_eq!(removed.unwrap().stream_key, "s");
    }

    #[test]
    fn the_5001st_entry_is_refused() {
        let mut conn = db();
        let p = create(&conn, "P", None).unwrap();
        {
            let tx = conn.transaction().unwrap();
            for i in 0..MAX_ENTRIES {
                let key = format!("k{i}");
                tx.execute(
                    "INSERT INTO playlist_entries (playlist_id, stream_key, entry_id, position,
                                                   name, stream_url, added_at)
                     VALUES (?1, ?2, ?3, ?4, 'N', 'http://x.test/', 't')",
                    params![p.id, key, entry_id(&key), i as i64],
                )
                .unwrap();
            }
            tx.commit().unwrap();
        }
        let one = channel(&conn, "on", "one", "One", true);
        assert_eq!(
            message(add_channel(&mut conn, &p.id, &one).unwrap_err()),
            "This playlist is full (5,000 channels)."
        );
        let rows = membership(&conn, &one).unwrap();
        assert!(rows[0].full);
        assert!(!rows[0].contains);
    }

    #[test]
    fn entries_page_returns_connection_fields_in_order() {
        let mut conn = db();
        let a = channel(&conn, "on", "a", "Alpha", true);
        let b = channel(&conn, "on", "b", "Beta", true);
        let p = create(&conn, "P", None).unwrap();
        add_channel(&mut conn, &p.id, &a).unwrap();
        add_channel(&mut conn, &p.id, &b).unwrap();
        // Beta leaves every turned-on source: not in your sources, with its saved details.
        conn.execute(
            "UPDATE channels SET is_primary = 0, source_id = 'off' WHERE id = ?1",
            [&b],
        )
        .unwrap();
        // Alpha is renamed by its source: the page shows (and saves) the new name.
        conn.execute("UPDATE channels SET name = 'Alpha HD' WHERE id = ?1", [&a])
            .unwrap();

        let page = entries_page(&conn, &p.id, 0, 0).unwrap();
        assert_eq!(
            (page.total, page.offset, page.items.len()),
            (2, 0, 1),
            "limit clamped to 1"
        );
        let page = entries_page(&conn, &p.id, 0, 10_000).unwrap();
        assert_eq!(page.items.len(), 2);
        let [first, second] = &page.items[..] else {
            panic!()
        };
        assert_eq!(first.entry_id, entry_id("a"));
        assert_eq!(first.position, 0);
        assert_eq!(first.name, "Alpha HD");
        assert_eq!(first.channel_id.as_deref(), Some(a.as_str()));
        assert_eq!(first.country_name.as_deref(), Some("France"));
        assert!(first.has_logo);
        assert_eq!(first.health_status, Some(HealthStatus::Unavailable));
        assert_eq!(
            first.last_checked_at.as_deref(),
            Some("2026-12-01T00:00:00.000Z")
        );
        assert_eq!(first.health_reason, Some(HealthReason::Timeout));
        assert_eq!(first.source_name.as_deref(), Some("Source on"));
        let saved: String = conn
            .query_row(
                "SELECT name FROM playlist_entries WHERE stream_key = 'a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(saved, "Alpha HD");

        assert_eq!(second.name, "Beta");
        assert_eq!(second.channel_id, None);
        assert_eq!(second.country_name.as_deref(), Some("France"));
        assert!(!second.has_logo);
        assert_eq!(second.health_status, None);
        assert_eq!(second.health_reason, None);
        assert_eq!(
            second.source_name.as_deref(),
            Some("Source on"),
            "the saved source"
        );

        let page = entries_page(&conn, &p.id, 1, 200).unwrap();
        assert_eq!((page.offset, page.items[0].position), (1, 1));
        assert_eq!(
            entries_page(&conn, "pl_missing", 0, 10)
                .unwrap_err()
                .message,
            "This playlist no longer exists."
        );
    }

    #[test]
    fn membership_marks_containing_playlists() {
        let mut conn = db();
        let s = channel(&conn, "on", "s", "S", true);
        let copy = channel(&conn, "on2", "s", "S copy", false);
        let with = create(&conn, "With", None).unwrap();
        create(&conn, "another", None).unwrap();
        add_channel(&mut conn, &with.id, &s).unwrap();
        let rows = membership(&conn, &copy).unwrap();
        let shown: Vec<(&str, bool, bool)> = rows
            .iter()
            .map(|m| (m.name.as_str(), m.contains, m.full))
            .collect();
        assert_eq!(shown, [("another", false, false), ("With", true, false)]);
        assert_eq!(
            membership(&conn, "missing").unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    #[test]
    fn create_with_channel_is_all_or_nothing() {
        let mut conn = db();
        let s = channel(&conn, "on", "s", "S", true);
        let p = create_with_channel(&mut conn, "Fresh", &s).unwrap();
        assert_eq!(p.entry_count, 1);
        assert_eq!(names(&conn, &p.id), ["S"]);
        // A missing channel leaves no empty playlist behind.
        assert_eq!(
            create_with_channel(&mut conn, "Empty", "missing")
                .unwrap_err()
                .code,
            ErrorCode::NotFound
        );
        assert_eq!(list(&conn).unwrap().len(), 1);
        assert_eq!(
            message(create_with_channel(&mut conn, "fresh", &s).unwrap_err()),
            "A playlist with this name already exists."
        );
    }

    // ---- T026: moves

    fn abcde(conn: &mut Connection) -> String {
        let ids: Vec<String> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|k| channel(conn, "on", k, &k.to_uppercase(), true))
            .collect();
        let p = create(conn, "P", None).unwrap();
        for id in &ids {
            add_channel(conn, &p.id, id).unwrap();
        }
        p.id
    }

    #[test]
    fn move_entry_shifts_the_rows_between() {
        let mut conn = db();
        let p = abcde(&mut conn);
        age(&conn, &p);
        let moved = move_entry(&mut conn, &p, &entry_id("b"), 3).unwrap();
        assert_eq!((moved.position, moved.total), (3, 5));
        assert_eq!(names(&conn, &p), ["A", "C", "D", "B", "E"]);
        assert_ne!(
            get(&conn, &p).unwrap().updated_at,
            "2000-01-01T00:00:00.000Z"
        );

        move_entry(&mut conn, &p, &entry_id("e"), 0).unwrap();
        assert_eq!(names(&conn, &p), ["E", "A", "C", "D", "B"]);
        move_entry(&mut conn, &p, &entry_id("a"), 2).unwrap();
        assert_eq!(names(&conn, &p), ["E", "C", "A", "D", "B"]);
        move_entry(&mut conn, &p, &entry_id("a"), 1).unwrap();
        assert_eq!(names(&conn, &p), ["E", "A", "C", "D", "B"]);
        // Out of range: clamped to the bottom.
        let last = move_entry(&mut conn, &p, &entry_id("e"), 99).unwrap();
        assert_eq!((last.position, last.total), (4, 5));
        assert_eq!(names(&conn, &p), ["A", "C", "D", "B", "E"]);
        assert_eq!(positions(&conn, &p), [0, 1, 2, 3, 4]);

        // Already there: nothing changes.
        age(&conn, &p);
        let same = move_entry(&mut conn, &p, &entry_id("a"), 0).unwrap();
        assert_eq!(same.position, 0);
        assert_eq!(
            get(&conn, &p).unwrap().updated_at,
            "2000-01-01T00:00:00.000Z"
        );

        assert_eq!(
            move_entry(&mut conn, &p, "pe_missing", 0).unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    #[test]
    fn positions_stay_dense() {
        let mut conn = db();
        let channels: Vec<String> = (0..30)
            .map(|i| channel(&conn, "on", &format!("k{i}"), &format!("C{i}"), true))
            .collect();
        let p = create(&conn, "P", None).unwrap().id;
        // A small fixed-seed generator, so failures repeat.
        let mut seed: u64 = 0x5eed;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % n.max(1)
        };
        let mut removed: Vec<StoredEntry> = Vec::new();
        for step in 0..1_000 {
            let ids: Vec<String> = conn
                .prepare("SELECT entry_id FROM playlist_entries WHERE playlist_id = ?1")
                .unwrap()
                .query_map([&p], |r| r.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            match next(4) {
                0 => {
                    let c = &channels[next(channels.len() as u64) as usize];
                    add_channel(&mut conn, &p, c).unwrap();
                }
                1 if !ids.is_empty() => {
                    let id = &ids[next(ids.len() as u64) as usize];
                    if let (_, Some(e)) = remove(&mut conn, &p, id).unwrap() {
                        removed.push(e);
                    }
                }
                2 if !ids.is_empty() => {
                    let id = &ids[next(ids.len() as u64) as usize];
                    let to = next(ids.len() as u64 + 2) as u32;
                    move_entry(&mut conn, &p, id, to).unwrap();
                }
                3 => {
                    if let Some(e) = removed.pop() {
                        restore_removed(&mut conn, &e).unwrap();
                    }
                }
                _ => {}
            }
            let got = positions(&conn, &p);
            let want: Vec<u32> = (0..got.len() as u32).collect();
            assert_eq!(got, want, "after step {step}");
        }
    }

    #[test]
    fn entry_target_names_the_primary_or_the_saved_address() {
        let mut conn = db();
        let s = channel(&conn, "on", "s", "S", true);
        let p = create(&conn, "P", None).unwrap();
        add_channel(&mut conn, &p.id, &s).unwrap();
        let t = entry_target(&conn, &p.id, &entry_id("s")).unwrap();
        assert_eq!(t.channel_id.as_deref(), Some(s.as_str()));
        conn.execute("UPDATE channels SET is_primary = 0", [])
            .unwrap();
        let t = entry_target(&conn, &p.id, &entry_id("s")).unwrap();
        assert_eq!(t.channel_id, None);
        assert_eq!(
            (t.stream_url.as_str(), t.name.as_str()),
            ("http://s.test/live.m3u8", "S")
        );
        assert_eq!(
            entry_target(&conn, &p.id, "pe_x").unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    // 008 T024: Home's My Playlists row.
    #[test]
    fn recent_lists_the_newest_changed_first_with_the_total() {
        let conn = db();
        for (i, name) in ["Alpha", "Beta", "Gamma"].iter().enumerate() {
            let p = create(&conn, name, None).unwrap();
            conn.execute(
                "UPDATE playlists SET updated_at = ?2 WHERE id = ?1",
                params![p.id, format!("2026-12-0{}T00:00:00.000Z", 3 - i)],
            )
            .unwrap();
        }
        // Last changed: Alpha on day 3, Beta on day 2, Gamma on day 1.
        let (items, total) = recent(&conn, 12).unwrap();
        assert_eq!(total, 3);
        assert_eq!(
            items.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["Alpha", "Beta", "Gamma"]
        );
        // The same time: by name, ignoring case.
        conn.execute("UPDATE playlists SET updated_at = 't'", [])
            .unwrap();
        let (items, _) = recent(&conn, 2).unwrap();
        assert_eq!(
            items.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["Alpha", "Beta"]
        );
        assert_eq!(
            recent(&conn, 2).unwrap().1,
            3,
            "the total ignores the limit"
        );
    }
}

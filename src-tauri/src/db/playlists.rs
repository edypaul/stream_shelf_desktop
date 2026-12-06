//! Playlists and their entries (specs/006 research.md R3–R5, R10; data-model.md `Playlist`,
//! `PlaylistEntry`). No Tauri types here (constitution Principle V).
//!
//! Functions that change more than one row take `&mut Connection` and run in one transaction.
//! Every user change sets `Playlist.updatedAt`; positions stay dense `0..n` (research.md R5).

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::discovery::normalize::country::lookup_code;
use crate::errors::AppError;
use crate::models::channel::HealthStatus;
use crate::models::health::HealthReason;
use crate::models::playlist::{
    AddToPlaylistResult, MoveResult, PlaylistEntry, PlaylistEntryPage, PlaylistMembership,
    PlaylistSummary,
};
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

fn count_playlists(conn: &Connection) -> Result<usize, AppError> {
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
    if count_playlists(conn)? >= MAX_PLAYLISTS {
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
         JOIN channels c ON c.stream_key = e.stream_key AND c.is_primary = 1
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
    let mut update = conn.prepare(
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
    // `is_primary` is set only on channels of turned-on sources, one per stream.
    let mut stmt = conn.prepare(
        "SELECT e.entry_id, e.position, e.name, c.id, c.country_name, e.country_code,
                c.logo_url IS NOT NULL, c.health_status, c.last_checked_at, c.last_error,
                e.source_name
         FROM playlist_entries e
         LEFT JOIN channels c ON c.stream_key = e.stream_key AND c.is_primary = 1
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
         LEFT JOIN channels c ON c.stream_key = e.stream_key AND c.is_primary = 1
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
}

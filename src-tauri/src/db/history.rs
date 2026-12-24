//! Playback history for Recently Played (research.md R12, data-model.md `PlaybackHistory`).
//! No Tauri types here (constitution Principle V).

use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};

use crate::discovery::identity::hex;
use crate::errors::AppError;
use crate::models::channel::HealthStatus;
use crate::models::health::{CannotPlay, HealthReason};
use crate::models::playback::{RecentEntry, RecentPage};

/// Most rows kept; older ones are deleted after each write (data-model.md).
pub const HISTORY_LIMIT: u32 = 200;
/// Longest `PlaybackHistory.channelName` snapshot, in characters (data-model.md).
const NAME_MAX: usize = 200;

/// data-model.md `RecentEntry.id`: `re_` + the first 32 hex characters of SHA-256(stream
/// key), computed on read (007 research.md R13, the playlist entry-ID scheme of 006 R2).
pub fn recent_id(stream_key: &str) -> String {
    format!("re_{}", &hex(&Sha256::digest(stream_key.as_bytes()))[..32])
}

/// Record that `stream_key` played at `at` under `name`: one row per stream, moved to the
/// top, then the list is pruned to [`HISTORY_LIMIT`] rows.
pub fn record(conn: &Connection, stream_key: &str, name: &str, at: &str) -> Result<(), AppError> {
    let mut snapshot: String = name.trim().chars().take(NAME_MAX).collect();
    if snapshot.is_empty() {
        snapshot = "Unnamed channel".to_owned();
    }
    conn.execute(
        "INSERT INTO playback_history (stream_key, channel_name, last_played_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT (stream_key) DO UPDATE
             SET channel_name = excluded.channel_name, last_played_at = excluded.last_played_at",
        params![stream_key, snapshot, at],
    )?;
    conn.execute(
        "DELETE FROM playback_history WHERE stream_key NOT IN (
             SELECT stream_key FROM playback_history
             ORDER BY last_played_at DESC, stream_key LIMIT ?1)",
        [HISTORY_LIMIT],
    )?;
    Ok(())
}

/// Number of rows (for "Recently Played has N channels.").
pub fn count(conn: &Connection) -> Result<u32, AppError> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM playback_history", [], |r| r.get(0))?;
    Ok(u32::try_from(n).unwrap_or(u32::MAX))
}

/// One page of Recently Played, newest first (contracts/commands.md `list_recent`). Each
/// entry resolves to the primary channel of a turned-on source for its current name, ID
/// and health; without one it is unavailable, with the snapshot name. `limit` is clamped
/// to 1–200.
pub fn list_recent(conn: &Connection, offset: u32, limit: u32) -> Result<RecentPage, AppError> {
    let limit = limit.clamp(1, HISTORY_LIMIT);
    let total = count(conn)?;
    // `is_primary` is set only on channels of turned-on sources, one per stream. The `+` keeps
    // SQLite from looking channels up by `is_primary` (an index over every primary channel)
    // instead of by `stream_key`: with 50,000 channels and 200 history rows that was about
    // 7 s instead of a few ms (found in specs/008 T027).
    let mut stmt = conn.prepare(
        "SELECT h.stream_key, c.id, coalesce(c.name, h.channel_name), h.last_played_at,
                c.country_name, c.logo_url IS NOT NULL, c.health_status, c.last_checked_at,
                c.last_error, c.cannot_play
         FROM playback_history h
         LEFT JOIN channels c ON c.stream_key = h.stream_key AND +c.is_primary = 1
         ORDER BY h.last_played_at DESC, h.stream_key
         LIMIT ?1 OFFSET ?2",
    )?;
    let items = stmt
        .query_map(params![limit, offset], |r| {
            Ok(RecentEntry {
                id: recent_id(&r.get::<_, String>(0)?),
                channel_id: r.get(1)?,
                name: r.get(2)?,
                last_played_at: r.get(3)?,
                country_name: r.get(4)?,
                has_logo: r.get::<_, Option<bool>>(5)?.unwrap_or(false),
                health_status: r
                    .get::<_, Option<String>>(6)?
                    .map(|s| HealthStatus::parse(&s)),
                last_checked_at: r.get(7)?,
                health_reason: r
                    .get::<_, Option<String>>(8)?
                    .as_deref()
                    .and_then(HealthReason::parse),
                cannot_play: CannotPlay::from_db(r.get(9)?),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(RecentPage {
        total,
        offset,
        items,
    })
}

/// Delete every row (contracts/commands.md `clear_playback_history`).
pub fn clear(conn: &Connection) -> Result<(), AppError> {
    conn.execute("DELETE FROM playback_history", [])?;
    Ok(())
}

// 005 T041.
#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&mut conn, Vec::new()).unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for (id, enabled) in [("on", 1), ("off", 0)] {
            conn.execute(
                "INSERT INTO sources (id, display_name, location, format, enabled, created_at,
                                      updated_at)
                 VALUES (?1, ?1, ?1, 'user_m3u', ?2, 't', 't')",
                params![id, enabled],
            )
            .unwrap();
        }
        conn
    }

    /// A channel of `source` for `key`; primary when its source is on.
    fn channel(conn: &Connection, source: &str, key: &str, name: &str) {
        conn.execute(
            "INSERT INTO channels (id, name, original_name, stream_url, stream_key, source_id,
                                   country_name, logo_url, health_status, last_checked_at,
                                   last_error, is_primary, created_at, updated_at)
             VALUES (?1 || ':' || ?2, ?3, ?3, ?2, ?2, ?1, 'France', 'http://l/x.png',
                     'unavailable', '2026-12-01T00:00:00.000Z', 'timeout',
                     ?1 = 'on', 't', 't')",
            params![source, key, name],
        )
        .unwrap();
    }

    fn at(minute: u32) -> String {
        format!("2026-12-05T10:{minute:02}:00.000Z")
    }

    /// The entries of `page`, as the stream keys they were recorded under.
    fn keys(page: &RecentPage) -> Vec<String> {
        page.items.iter().map(|e| key_of(&e.id)).collect()
    }

    /// The test key (`k…`, at most `k999`) whose ID is `id`.
    fn key_of(id: &str) -> String {
        (0..1000)
            .flat_map(|i| [format!("k{i}"), format!("k{i:03}")])
            .find(|k| recent_id(k) == id)
            .unwrap_or_else(|| id.to_owned())
    }

    // 007 T043.
    #[test]
    fn recent_id_is_re_and_32_hex_stable_for_a_stream() {
        let id = recent_id("http://example.test/live.m3u8");
        assert_eq!(id.len(), 35);
        assert!(id.starts_with("re_"));
        assert!(
            id[3..]
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_eq!(id, recent_id("http://example.test/live.m3u8"));
        assert_ne!(id, recent_id("http://example.test/other.m3u8"));
        assert!(!id.contains("example"));

        let conn = db();
        record(&conn, "k1", "One", &at(1)).unwrap();
        let first = list_recent(&conn, 0, 50).unwrap().items[0].id.clone();
        record(&conn, "k1", "One again", &at(2)).unwrap();
        assert_eq!(list_recent(&conn, 0, 50).unwrap().items[0].id, first);
        assert_eq!(first, recent_id("k1"));
    }

    #[test]
    fn one_row_per_stream_moved_to_the_top_with_a_new_name() {
        let conn = db();
        record(&conn, "k1", "One", &at(1)).unwrap();
        record(&conn, "k2", "Two", &at(2)).unwrap();
        assert_eq!(keys(&list_recent(&conn, 0, 50).unwrap()), ["k2", "k1"]);
        record(&conn, "k1", "One renamed", &at(3)).unwrap();
        let page = list_recent(&conn, 0, 50).unwrap();
        assert_eq!(keys(&page), ["k1", "k2"]);
        assert_eq!(page.total, 2);
        assert_eq!(page.items[0].name, "One renamed");
        assert_eq!(page.items[0].last_played_at, at(3));
    }

    #[test]
    fn names_are_trimmed_and_capped() {
        let conn = db();
        record(&conn, "k", &format!("  {}  ", "é".repeat(250)), &at(1)).unwrap();
        record(&conn, "blank", "   ", &at(2)).unwrap();
        let page = list_recent(&conn, 0, 50).unwrap();
        assert_eq!(page.items[1].name.chars().count(), 200);
        assert_eq!(page.items[0].name, "Unnamed channel");
    }

    #[test]
    fn only_the_newest_200_are_kept() {
        let conn = db();
        for i in 0..205u32 {
            let when = format!("2026-12-05T{:02}:{:02}:00.000Z", i / 60, i % 60);
            record(&conn, &format!("k{i:03}"), "x", &when).unwrap();
        }
        assert_eq!(count(&conn).unwrap(), 200);
        let first = list_recent(&conn, 0, 200).unwrap();
        assert_eq!(key_of(&first.items[0].id), "k204");
        assert_eq!(key_of(&first.items[199].id), "k005");
    }

    #[test]
    fn pages_newest_first_with_limit_clamped() {
        let conn = db();
        for i in 0..5 {
            record(&conn, &format!("k{i}"), "x", &at(i)).unwrap();
        }
        let page = list_recent(&conn, 1, 2).unwrap();
        assert_eq!((page.total, page.offset), (5, 1));
        assert_eq!(keys(&page), ["k3", "k2"]);
        assert_eq!(list_recent(&conn, 0, 0).unwrap().items.len(), 1);
        assert_eq!(list_recent(&conn, 0, 10_000).unwrap().items.len(), 5);
        assert!(list_recent(&conn, 9, 10).unwrap().items.is_empty());
    }

    #[test]
    fn entries_resolve_to_the_primary_channel_of_a_turned_on_source() {
        let conn = db();
        channel(&conn, "on", "live", "Current name");
        channel(&conn, "off", "hidden", "Off name");
        record(&conn, "live", "Old name", &at(1)).unwrap();
        record(&conn, "hidden", "Hidden snapshot", &at(2)).unwrap();
        record(&conn, "gone", "Gone snapshot", &at(3)).unwrap();
        let page = list_recent(&conn, 0, 50).unwrap();

        let gone = &page.items[0];
        assert_eq!(gone.channel_id, None);
        assert_eq!(gone.name, "Gone snapshot");
        assert_eq!(gone.health_status, None);
        assert!(!gone.has_logo);

        let hidden = &page.items[1];
        assert_eq!(
            hidden.channel_id, None,
            "a turned-off source does not count"
        );
        assert_eq!(hidden.name, "Hidden snapshot");

        let live = &page.items[2];
        assert_eq!(live.channel_id.as_deref(), Some("on:live"));
        assert_eq!(live.name, "Current name");
        assert_eq!(live.country_name.as_deref(), Some("France"));
        assert!(live.has_logo);
        assert_eq!(live.health_status, Some(HealthStatus::Unavailable));
        assert_eq!(live.health_reason, Some(HealthReason::Timeout));
        assert_eq!(
            live.last_checked_at.as_deref(),
            Some("2026-12-01T00:00:00.000Z")
        );
    }

    #[test]
    fn clear_deletes_every_row() {
        let conn = db();
        record(&conn, "k1", "x", &at(1)).unwrap();
        record(&conn, "k2", "x", &at(2)).unwrap();
        clear(&conn).unwrap();
        assert_eq!(count(&conn).unwrap(), 0);
        assert!(list_recent(&conn, 0, 50).unwrap().items.is_empty());
    }
}

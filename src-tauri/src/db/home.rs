//! The Home screen (specs/008-home-screen research.md R1–R7, data-model.md `HomeView`): one
//! read of existing tables under the caller's lock. Writes nothing, stores nothing.
//! No Tauri types here (constitution Principle V).

use rusqlite::{Connection, OptionalExtension};

use crate::db::discover::{CARD_COLUMNS, card};
use crate::db::{history, settings};
use crate::errors::AppError;
use crate::models::channel::Genre;
use crate::models::discover::ChannelCard;
use crate::models::home::{HomeHero, HomeRow, HomeState, HomeView, LibrarySummary};

/// Items per row (data-model.md `HOME_ROW_ITEMS`); queries ask for one more to know whether
/// there are more.
pub const HOME_ROW_ITEMS: usize = 12;

/// The genre rows, in order (data-model.md `HOME_GENRES`; spec Assumptions).
pub const HOME_GENRES: [Genre; 5] = [
    Genre::News,
    Genre::Movies,
    Genre::Sports,
    Genre::Music,
    Genre::Kids,
];

/// Everything Home shows (contracts/commands.md `get_home`).
pub fn home(conn: &Connection) -> Result<HomeView, AppError> {
    let library = library(conn)?;
    let state = if library.sources == 0 {
        HomeState::NoSources
    } else if library.enabled_sources == 0 {
        HomeState::AllOff
    } else {
        HomeState::Ready
    };
    let mut hero = None;
    let mut rows = Vec::new();
    if state == HomeState::Ready {
        let (recent, resume) = recently_played(conn)?.unzip();
        rows.extend(recent);
        // Nothing to resume (and, from US2, no Working channel to feature): the hero
        // points to Discover instead (FR-006).
        hero = Some(resume.flatten().unwrap_or(HomeHero::None));
    }
    Ok(HomeView {
        state,
        library,
        hero,
        rows,
    })
}

/// The Recently Played row and the Continue watching hero (research.md R4): the row is the
/// newest `HOME_ROW_ITEMS` history entries (unavailable ones included) and the number of
/// entries; the hero is the newest entry a turned-on source still lists. `None` while Keep
/// playback history is off or the history is empty.
fn recently_played(conn: &Connection) -> Result<Option<(HomeRow, Option<HomeHero>)>, AppError> {
    if !settings::load(conn)?.keep_playback_history {
        return Ok(None);
    }
    let page = history::list_recent(conn, 0, history::HISTORY_LIMIT)?;
    if page.items.is_empty() {
        return Ok(None);
    }
    let mut hero = None;
    for entry in &page.items {
        if let Some(id) = &entry.channel_id
            && let Some(card) = card_by_id(conn, id)?
        {
            hero = Some(HomeHero::ContinueWatching {
                card,
                played_at: entry.last_played_at.clone(),
            });
            break;
        }
    }
    let row = HomeRow::RecentlyPlayed {
        total: page.total,
        items: page.items.into_iter().take(HOME_ROW_ITEMS).collect(),
    };
    Ok(Some((row, hero)))
}

/// The Discover card of channel `id`, if it still exists.
fn card_by_id(conn: &Connection, id: &str) -> Result<Option<ChannelCard>, AppError> {
    Ok(conn
        .query_row(
            &format!("SELECT {CARD_COLUMNS} FROM channels c WHERE c.id = ?1"),
            [id],
            card,
        )
        .optional()?)
}

fn count(n: i64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// data-model.md `LibrarySummary` (research.md R7). `is_primary` already means "in a
/// turned-on source, one channel per stream" (004), so channel counts need no join.
fn library(conn: &Connection) -> Result<LibrarySummary, AppError> {
    let (sources, enabled_sources) = conn.query_row(
        "SELECT count(*), coalesce(sum(enabled), 0) FROM sources",
        [],
        |r| Ok((count(r.get(0)?), count(r.get(1)?))),
    )?;
    let (channels, checked, playable, last_checked_at) = conn.query_row(
        "SELECT count(*), count(last_checked_at),
                coalesce(sum(health_status IN ('healthy', 'degraded')), 0),
                max(last_checked_at)
         FROM channels WHERE is_primary = 1",
        [],
        |r| {
            Ok((
                count(r.get(0)?),
                count(r.get(1)?),
                count(r.get(2)?),
                r.get(3)?,
            ))
        },
    )?;
    Ok(LibrarySummary {
        sources,
        enabled_sources,
        channels,
        checked,
        playable,
        last_checked_at,
    })
}

// 008 T005.
#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&mut conn, Vec::new()).unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        conn
    }

    fn source(conn: &Connection, id: &str, enabled: bool) {
        conn.execute(
            "INSERT INTO sources (id, display_name, location, format, enabled, created_at,
                                  updated_at)
             VALUES (?1, ?1, ?1, 'user_m3u', ?2, 't', 't')",
            params![id, enabled],
        )
        .unwrap();
    }

    /// A channel of `source`; primary when `primary`. `checked_at` set unless `health` is
    /// `unknown`.
    fn channel(conn: &Connection, source: &str, key: &str, health: &str, primary: bool) {
        let checked =
            (health != "unknown").then(|| format!("2026-12-0{}T00:00:00.000Z", key.len()));
        conn.execute(
            "INSERT INTO channels (id, name, original_name, stream_url, stream_key, source_id,
                                   health_status, last_checked_at, is_primary, created_at,
                                   updated_at)
             VALUES (?1 || ':' || ?2, ?2, ?2, ?2, ?2, ?1, ?3, ?4, ?5, 't', 't')",
            params![source, key, health, checked, primary],
        )
        .unwrap();
    }

    #[test]
    fn no_source_is_no_sources() {
        let view = home(&db()).unwrap();
        assert_eq!(view.state, HomeState::NoSources);
        assert_eq!(view.library, LibrarySummary::default());
        assert_eq!(view.hero, None);
        assert!(view.rows.is_empty());
    }

    #[test]
    fn every_source_off_is_all_off() {
        let conn = db();
        source(&conn, "a", false);
        source(&conn, "b", false);
        channel(&conn, "a", "k", "healthy", false);
        let view = home(&conn).unwrap();
        assert_eq!(view.state, HomeState::AllOff);
        assert_eq!((view.library.sources, view.library.enabled_sources), (2, 0));
        assert_eq!(
            view.library.channels, 0,
            "a turned-off source's channels don't count"
        );
        assert_eq!(view.hero, None);
        assert!(view.rows.is_empty(), "no playlists: no row at all");
    }

    #[test]
    fn counts_cover_primary_channels_only() {
        let conn = db();
        source(&conn, "on", true);
        source(&conn, "off", false);
        channel(&conn, "on", "a", "healthy", true);
        channel(&conn, "on", "bb", "degraded", true);
        channel(&conn, "on", "ccc", "unavailable", true);
        channel(&conn, "on", "dddd", "unknown", true);
        // A second copy of a stream is not primary, and the off source is not counted.
        channel(&conn, "on", "a2", "healthy", false);
        channel(&conn, "off", "eeeee", "healthy", false);
        let view = home(&conn).unwrap();
        assert_eq!(view.state, HomeState::Ready);
        assert_eq!(
            view.library,
            LibrarySummary {
                sources: 2,
                enabled_sources: 1,
                channels: 4,
                checked: 3,
                playable: 2,
                // The newest check among primary channels: "ccc" (day 3).
                last_checked_at: Some("2026-12-03T00:00:00.000Z".to_owned()),
            }
        );
    }

    // 008 T016.
    #[test]
    fn ready_with_nothing_to_resume_or_feature_has_the_none_hero() {
        let conn = db();
        source(&conn, "on", true);
        channel(&conn, "on", "a", "unavailable", true);
        channel(&conn, "on", "bb", "unknown", true);
        let view = home(&conn).unwrap();
        assert_eq!(view.state, HomeState::Ready);
        assert_eq!(view.hero, Some(HomeHero::None));
    }

    #[test]
    fn never_checked_library_has_no_last_check() {
        let conn = db();
        source(&conn, "on", true);
        channel(&conn, "on", "a", "unknown", true);
        let view = home(&conn).unwrap();
        assert_eq!(view.state, HomeState::Ready);
        assert_eq!(
            (view.library.checked, view.library.last_checked_at),
            (0, None)
        );
    }
}

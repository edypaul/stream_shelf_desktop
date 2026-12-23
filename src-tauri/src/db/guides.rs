//! Guide sources, their channels and programmes (specs/009-tv-guide data-model.md, research.md
//! R4, R5, R7, R8). No Tauri types here (constitution Principle V). A guide's web address is
//! read here only to fetch it; it never leaves this module except to `guide_fetch`.

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::catalog_fetch;
use crate::errors::AppError;
use crate::guide::{ParsedGuide, WINDOW_BACK_HOURS, names};
use crate::models::guide::{
    GuideError, GuideKind, GuideLastError, GuideMatch, GuideReport, GuideSummary, NowNext,
    Programme,
};

/// data-model.md `guide_sources.name`: 1-80 characters.
pub const GUIDE_NAME_MAX: usize = 80;

/// What a new guide row needs (data-model.md `guide_sources`).
#[derive(Debug, Clone)]
pub struct NewGuide<'a> {
    pub name: &'a str,
    pub kind: GuideKind,
    /// A file name, or the full normalized web address.
    pub location: &'a str,
}

/// Format a moment the way the database stores it.
pub fn stamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// A checked guide name (data-model.md `guide_sources.name`).
fn checked_name(name: &str) -> Result<String, AppError> {
    let name = name.trim();
    let n = name.chars().count();
    if n == 0 || n > GUIDE_NAME_MAX {
        return Err(AppError::invalid("Guide names must be 1–80 characters."));
    }
    Ok(name.to_owned())
}

/// Add a guide row with no data yet; returns its ID (`gs_` + 32 hex).
pub fn insert(
    conn: &Connection,
    new: &NewGuide<'_>,
    now: DateTime<Utc>,
) -> Result<String, AppError> {
    let name = checked_name(new.name)?;
    let id = format!("gs_{}", uuid::Uuid::new_v4().simple());
    conn.execute(
        "INSERT INTO guide_sources (id, name, kind, location, enabled, added_at)
         VALUES (?1, ?2, ?3, ?4, 1, ?5)",
        params![id, name, new.kind.as_db(), new.location, stamp(now)],
    )?;
    Ok(id)
}

/// The guide whose `location` is `location`, if any (adding the same address twice).
pub fn find_by_location(conn: &Connection, location: &str) -> Result<Option<String>, AppError> {
    Ok(conn
        .query_row(
            "SELECT id FROM guide_sources WHERE location = ?1",
            [location],
            |r| r.get(0),
        )
        .optional()?)
}

/// A guide's kind and location, for reading it again. Never sent to the interface.
pub fn location(conn: &Connection, guide_id: &str) -> Result<(GuideKind, String), AppError> {
    conn.query_row(
        "SELECT kind, location FROM guide_sources WHERE id = ?1",
        [guide_id],
        |r| Ok((GuideKind::parse(&r.get::<_, String>(0)?), r.get(1)?)),
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("guide"))
}

/// The server's change markers for a web guide (data-model.md `guide_sources.etag`,
/// `guide_sources.last_modified`).
pub fn conditional(
    conn: &Connection,
    guide_id: &str,
) -> Result<(Option<String>, Option<String>), AppError> {
    Ok(conn.query_row(
        "SELECT etag, last_modified FROM guide_sources WHERE id = ?1",
        [guide_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

pub fn set_conditional(
    conn: &Connection,
    guide_id: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<(), AppError> {
    conn.execute(
        "UPDATE guide_sources SET etag = ?2, last_modified = ?3 WHERE id = ?1",
        params![guide_id, etag, last_modified],
    )?;
    Ok(())
}

/// Replace a guide's channels and programmes with `parsed` in one transaction, count the
/// user's channels it matches, and record the read (research.md R4). On error nothing
/// changes.
pub fn store(
    conn: &mut Connection,
    guide_id: &str,
    parsed: &ParsedGuide,
    now: DateTime<Utc>,
) -> Result<GuideReport, AppError> {
    let tx = conn.transaction()?;
    let exists: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM guide_sources WHERE id = ?1",
            [guide_id],
            |r| r.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(AppError::not_found("guide"));
    }
    tx.execute("DELETE FROM guide_channels WHERE guide_id = ?1", [guide_id])?;
    let mut rowids = Vec::with_capacity(parsed.channels.len());
    {
        let mut insert_channel = tx.prepare(
            "INSERT INTO guide_channels (guide_id, channel_id, id_key, display_name, name_key,
                                         name_unique)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for c in &parsed.channels {
            insert_channel.execute(params![
                guide_id,
                c.channel_id,
                c.id_key,
                c.display_name,
                c.name_key,
                c.name_unique
            ])?;
            rowids.push(tx.last_insert_rowid());
        }
        let mut insert_programme = tx.prepare(
            "INSERT INTO programmes (guide_channel_id, start_at, end_at, title, description)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for p in &parsed.programmes {
            let Some(&rowid) = rowids.get(p.channel) else {
                return Err(AppError::internal("programme of an unknown guide channel"));
            };
            insert_programme.execute(params![
                rowid,
                stamp(p.start),
                p.end.map(stamp),
                p.title,
                p.description
            ])?;
        }
    }
    let mut report = parsed.report.clone();
    report.matched_channels = matched_channels(&tx, guide_id, parsed)?;
    let report_json = serde_json::to_string(&report).map_err(AppError::internal)?;
    tx.execute(
        "UPDATE guide_sources
         SET attribution = ?2, last_read_at = ?3, last_report = ?4,
             last_error = NULL, last_error_at = NULL
         WHERE id = ?1",
        params![guide_id, parsed.attribution, stamp(now), report_json],
    )?;
    tx.commit()?;
    Ok(report)
}

/// The user's primary channels this guide matches (spec FR-011): by guide ID, or by a
/// unique exact name when no turned-on guide lists the channel's ID.
fn matched_channels(
    conn: &Connection,
    guide_id: &str,
    parsed: &ParsedGuide,
) -> Result<u32, AppError> {
    let ids_here: HashSet<&str> = parsed.channels.iter().map(|c| c.id_key.as_str()).collect();
    let names_here: HashSet<&str> = parsed
        .channels
        .iter()
        .filter(|c| c.name_unique)
        .map(|c| c.name_key.as_str())
        .collect();
    let ids_elsewhere: HashSet<String> = conn
        .prepare(
            "SELECT gc.id_key FROM guide_channels gc JOIN guide_sources gs ON gs.id = gc.guide_id
             WHERE gs.enabled = 1 AND gs.id <> ?1",
        )?
        .query_map([guide_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut stmt = conn.prepare("SELECT epg_id, name FROM channels WHERE is_primary = 1")?;
    let mut rows = stmt.query([])?;
    let mut matched = 0u32;
    while let Some(row) = rows.next()? {
        let epg: Option<String> = row.get(0)?;
        let name: String = row.get(1)?;
        let key = epg.map(|e| names::id_key(&e)).filter(|k| !k.is_empty());
        let by_id = key.as_deref().is_some_and(|k| ids_here.contains(k));
        let id_listed = key
            .as_deref()
            .is_some_and(|k| ids_here.contains(k) || ids_elsewhere.contains(k));
        let by_name = !id_listed && names_here.contains(names::name_key(&name).as_str());
        if by_id || by_name {
            matched += 1;
        }
    }
    Ok(matched)
}

/// Record a failed refresh; the stored programmes stay.
pub fn record_error(
    conn: &Connection,
    guide_id: &str,
    error: GuideError,
    now: DateTime<Utc>,
) -> Result<(), AppError> {
    let n = conn.execute(
        "UPDATE guide_sources SET last_error = ?2, last_error_at = ?3 WHERE id = ?1",
        params![guide_id, error.as_str(), stamp(now)],
    )?;
    if n == 0 {
        return Err(AppError::not_found("guide"));
    }
    Ok(())
}

const SUMMARY_SELECT: &str = "SELECT id, name, kind, location, attribution, enabled, added_at,
        last_read_at, last_report, last_error, last_error_at
     FROM guide_sources";

fn summary(r: &Row<'_>) -> rusqlite::Result<GuideSummary> {
    let kind = GuideKind::parse(&r.get::<_, String>(2)?);
    let location: String = r.get(3)?;
    // A web guide shows only host and path (FR-020).
    let display = match kind {
        GuideKind::File => location,
        GuideKind::Web => url::Url::parse(&location)
            .map(|u| catalog_fetch::catalog_display(&u))
            .unwrap_or_else(|_| "(invalid address)".to_owned()),
    };
    let last_report: Option<String> = r.get(8)?;
    let last_error = match (
        r.get::<_, Option<String>>(9)?,
        r.get::<_, Option<String>>(10)?,
    ) {
        (Some(code), Some(at)) => {
            GuideError::parse(&code).map(|reason| GuideLastError { reason, at })
        }
        _ => None,
    };
    Ok(GuideSummary {
        id: r.get(0)?,
        name: r.get(1)?,
        kind,
        display,
        attribution: r.get(4)?,
        enabled: r.get::<_, i64>(5)? != 0,
        added_at: r.get(6)?,
        last_read_at: r.get(7)?,
        last_report: last_report.and_then(|j| serde_json::from_str(&j).ok()),
        last_error,
    })
}

/// Every guide, in precedence order (earliest added first).
pub fn list(conn: &Connection) -> Result<Vec<GuideSummary>, AppError> {
    let mut stmt = conn.prepare(&format!("{SUMMARY_SELECT} ORDER BY added_at, id"))?;
    let rows = stmt.query_map([], summary)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(conn: &Connection, guide_id: &str) -> Result<GuideSummary, AppError> {
    conn.query_row(
        &format!("{SUMMARY_SELECT} WHERE id = ?1"),
        [guide_id],
        summary,
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("guide"))
}

pub fn rename(conn: &Connection, guide_id: &str, name: &str) -> Result<GuideSummary, AppError> {
    let name = checked_name(name)?;
    if conn.execute(
        "UPDATE guide_sources SET name = ?2 WHERE id = ?1",
        params![guide_id, name],
    )? == 0
    {
        return Err(AppError::not_found("guide"));
    }
    get(conn, guide_id)
}

pub fn set_enabled(
    conn: &Connection,
    guide_id: &str,
    enabled: bool,
) -> Result<GuideSummary, AppError> {
    if conn.execute(
        "UPDATE guide_sources SET enabled = ?2 WHERE id = ?1",
        params![guide_id, enabled],
    )? == 0
    {
        return Err(AppError::not_found("guide"));
    }
    get(conn, guide_id)
}

/// Delete a guide with its channels and programmes; channels of sources are untouched.
pub fn remove(conn: &Connection, guide_id: &str) -> Result<(), AppError> {
    if conn.execute("DELETE FROM guide_sources WHERE id = ?1", [guide_id])? == 0 {
        return Err(AppError::not_found("guide"));
    }
    Ok(())
}

/// Delete programmes that ended (or, without an end, started) more than six hours ago
/// (research.md R5). Returns how many.
pub fn prune(conn: &Connection, now: DateTime<Utc>) -> Result<usize, AppError> {
    let cutoff = stamp(now - Duration::hours(WINDOW_BACK_HOURS));
    Ok(conn.execute(
        "DELETE FROM programmes
         WHERE (end_at IS NOT NULL AND end_at < ?1) OR (end_at IS NULL AND start_at < ?1)",
        [cutoff],
    )?)
}

fn programme(r: &Row<'_>) -> rusqlite::Result<Programme> {
    Ok(Programme {
        title: r.get(0)?,
        description: r.get(1)?,
        start_at: r.get(2)?,
        end_at: r.get(3)?,
    })
}

/// The guide channels a channel matches, in precedence order, and how (research.md R7).
fn candidates(
    conn: &Connection,
    epg_id: Option<&str>,
    name: &str,
) -> Result<(GuideMatch, Vec<(i64, String)>), AppError> {
    let query =
        |column: &str, key: &str, unique_only: bool| -> Result<Vec<(i64, String)>, AppError> {
            let unique = if unique_only {
                "AND gc.name_unique = 1"
            } else {
                ""
            };
            let mut stmt = conn.prepare(&format!(
                "SELECT gc.id, gs.name FROM guide_channels gc
             JOIN guide_sources gs ON gs.id = gc.guide_id
             WHERE gs.enabled = 1 AND gc.{column} = ?1 {unique}
             ORDER BY gs.added_at, gs.id"
            ))?;
            let rows = stmt.query_map([key], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<Result<_, _>>()?)
        };
    if let Some(key) = epg_id.map(names::id_key).filter(|k| !k.is_empty()) {
        let found = query("id_key", &key, false)?;
        if !found.is_empty() {
            return Ok((GuideMatch::Id, found));
        }
    }
    let key = names::name_key(name);
    if !key.is_empty() {
        let found = query("name_key", &key, true)?;
        if !found.is_empty() {
            return Ok((GuideMatch::Name, found));
        }
    }
    Ok((GuideMatch::None, Vec::new()))
}

/// Now and Next for one channel (contracts/commands.md `get_now_next`, research.md R8): the
/// first guide, in precedence order, with a programme on at `now` supplies both; when none
/// has, the first with a programme still to come supplies Next.
pub fn now_next(
    conn: &Connection,
    channel_id: &str,
    now: DateTime<Utc>,
) -> Result<NowNext, AppError> {
    let channel: Option<(Option<String>, String)> = conn
        .query_row(
            "SELECT epg_id, name FROM channels WHERE id = ?1",
            [channel_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((epg_id, name)) = channel else {
        return Ok(NowNext::unmatched());
    };
    let (matched, found) = candidates(conn, epg_id.as_deref(), &name)?;
    if found.is_empty() {
        return Ok(NowNext::unmatched());
    }
    let now_s = stamp(now);
    let mut on_now = conn.prepare(
        "SELECT title, description, start_at, end_at FROM programmes
         WHERE guide_channel_id = ?1 AND start_at <= ?2
         ORDER BY start_at DESC LIMIT 1",
    )?;
    let mut after = conn.prepare(
        "SELECT title, description, start_at, end_at FROM programmes
         WHERE guide_channel_id = ?1 AND start_at > ?2
         ORDER BY start_at LIMIT 1",
    )?;
    for (guide_channel, guide_name) in &found {
        let current = on_now
            .query_row(params![guide_channel, now_s], programme)
            .optional()?
            .filter(|p| p.end_at.as_deref().is_none_or(|end| end > now_s.as_str()));
        if let Some(current) = current {
            let next = after
                .query_row(params![guide_channel, current.start_at], programme)
                .optional()?;
            return Ok(NowNext {
                matched,
                guide_name: Some(guide_name.clone()),
                now: Some(current),
                next,
            });
        }
    }
    for (guide_channel, guide_name) in &found {
        if let Some(next) = after
            .query_row(params![guide_channel, now_s], programme)
            .optional()?
        {
            return Ok(NowNext {
                matched,
                guide_name: Some(guide_name.clone()),
                now: None,
                next: Some(next),
            });
        }
    }
    Ok(NowNext {
        matched,
        guide_name: Some(found[0].1.clone()),
        now: None,
        next: None,
    })
}

// 009 T012.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::ErrorCode;
    use crate::guide::{GuideChannel, GuideProgramme, names};
    use crate::models::guide::{GuideMatch, Programme};
    use chrono::{Duration, TimeZone};
    use rusqlite::params;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap()
    }

    fn at(minutes: i64) -> DateTime<Utc> {
        now() + Duration::minutes(minutes)
    }

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&mut conn, Vec::new()).unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        conn.execute(
            "INSERT INTO sources (id, display_name, location, format, enabled, created_at,
                                  updated_at)
             VALUES ('s', 's', 's.m3u', 'user_m3u', 1, 't', 't')",
            [],
        )
        .unwrap();
        conn
    }

    /// A primary channel `id` named `name` with guide ID `epg_id`.
    fn channel(conn: &Connection, id: &str, name: &str, epg_id: Option<&str>) {
        conn.execute(
            "INSERT INTO channels (id, name, original_name, stream_url, stream_key, source_id,
                                   epg_id, is_primary, created_at, updated_at)
             VALUES (?1, ?2, ?2, ?1, ?1, 's', ?3, 1, 't', 't')",
            params![id, name, epg_id],
        )
        .unwrap();
    }

    fn guide_channel(id: &str, name: &str, unique: bool) -> GuideChannel {
        GuideChannel {
            channel_id: id.to_owned(),
            id_key: names::id_key(id),
            display_name: name.to_owned(),
            name_key: names::name_key(name),
            name_unique: unique,
        }
    }

    fn show(channel: usize, title: &str, start: i64, end: Option<i64>) -> GuideProgramme {
        GuideProgramme {
            channel,
            start: at(start),
            end: end.map(at),
            title: title.to_owned(),
            description: Some(format!("About {title}")),
        }
    }

    fn parsed(channels: Vec<GuideChannel>, programmes: Vec<GuideProgramme>) -> ParsedGuide {
        let mut p = ParsedGuide {
            attribution: Some("Guide Co.".into()),
            channels,
            programmes,
            ..ParsedGuide::default()
        };
        p.report.guide_channels = p.channels.len() as u32;
        p.report.programmes_kept = p.programmes.len() as u32;
        p
    }

    fn add(conn: &mut Connection, name: &str, guide: &ParsedGuide, when: i64) -> String {
        let new = NewGuide {
            name,
            kind: GuideKind::File,
            location: "g.xml",
        };
        let id = insert(conn, &new, at(when)).unwrap();
        store(conn, &id, guide, at(when)).unwrap();
        id
    }

    fn news_guide() -> ParsedGuide {
        parsed(
            vec![
                guide_channel("News.One", "News One", true),
                guide_channel("films", "Film Night", true),
                guide_channel("dup.a", "Shared", false),
                guide_channel("dup.b", "Shared", false),
            ],
            vec![
                show(0, "Evening News", -30, Some(30)),
                show(0, "Weather", 30, Some(60)),
                show(1, "Film A", -10, Some(50)),
                show(2, "Shared A", -10, Some(50)),
            ],
        )
    }

    fn title(p: &Option<Programme>) -> Option<&str> {
        p.as_ref().map(|p| p.title.as_str())
    }

    #[test]
    fn store_replaces_a_guide_and_reports_matches() {
        let mut conn = db();
        channel(&conn, "c_news", "BBC", Some("news.one"));
        channel(&conn, "c_film", "Film-Night", None);
        channel(&conn, "c_shared", "Shared", None);
        channel(&conn, "c_none", "Nothing", None);
        let id = add(&mut conn, "Main", &news_guide(), 0);

        let summary = get(&conn, &id).unwrap();
        assert_eq!(summary.name, "Main");
        assert_eq!(summary.display, "g.xml");
        assert_eq!(summary.attribution.as_deref(), Some("Guide Co."));
        assert_eq!(summary.last_read_at.as_deref(), Some(stamp(at(0)).as_str()));
        let report = summary.last_report.unwrap();
        assert_eq!(
            report.matched_channels, 2,
            "news by ID, film by unique name"
        );
        assert_eq!(report.guide_channels, 4);

        // A second read replaces everything.
        let again = parsed(
            vec![guide_channel("other", "Other", true)],
            vec![show(0, "Only", 0, Some(10))],
        );
        store(&mut conn, &id, &again, at(5)).unwrap();
        let n: i64 = conn
            .query_row("SELECT count(*) FROM programmes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(
            get(&conn, &id)
                .unwrap()
                .last_report
                .unwrap()
                .matched_channels,
            0
        );
    }

    #[test]
    fn a_failed_store_leaves_the_old_data() {
        let mut conn = db();
        let id = add(&mut conn, "Main", &news_guide(), 0);
        // A title over the column limit makes the insert fail half-way.
        let mut bad = news_guide();
        bad.programmes[1].title = "x".repeat(300);
        assert!(store(&mut conn, &id, &bad, at(1)).is_err());
        let titles: i64 = conn
            .query_row("SELECT count(*) FROM programmes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(titles, 4, "the previous read is still there");
    }

    #[test]
    fn list_rename_enable_remove_and_errors() {
        let mut conn = db();
        channel(&conn, "c_news", "BBC", Some("news.one"));
        let first = add(&mut conn, "First", &news_guide(), 0);
        let second = add(&mut conn, "Second", &news_guide(), 1);
        let ids: Vec<String> = list(&conn).unwrap().into_iter().map(|g| g.id).collect();
        assert_eq!(ids, [first.clone(), second.clone()], "added order");

        assert_eq!(rename(&conn, &first, "  Renamed ").unwrap().name, "Renamed");
        for bad in ["", "   ", &"x".repeat(GUIDE_NAME_MAX + 1)] {
            assert_eq!(
                rename(&conn, &first, bad).unwrap_err().code,
                ErrorCode::Validation
            );
        }
        assert!(!set_enabled(&conn, &first, false).unwrap().enabled);

        record_error(&conn, &second, GuideError::DownloadFailed, at(2)).unwrap();
        let err = get(&conn, &second).unwrap().last_error.unwrap();
        assert_eq!(err.reason, GuideError::DownloadFailed);
        store(&mut conn, &second, &news_guide(), at(3)).unwrap();
        assert_eq!(
            get(&conn, &second).unwrap().last_error,
            None,
            "a good read clears it"
        );

        remove(&conn, &first).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 1);
        let channels: i64 = conn
            .query_row("SELECT count(*) FROM channels", [], |r| r.get(0))
            .unwrap();
        assert_eq!(channels, 1, "channels are not affected");
        assert_eq!(get(&conn, &first).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(remove(&conn, &first).unwrap_err().code, ErrorCode::NotFound);
    }

    #[test]
    fn prune_drops_what_ended_more_than_six_hours_ago() {
        let mut conn = db();
        let guide = parsed(
            vec![guide_channel("a", "A", true)],
            vec![
                show(0, "Old", -9 * 60, Some(-7 * 60)),
                show(0, "Recent", -7 * 60, Some(-5 * 60)),
                show(0, "Open old", -8 * 60, None),
            ],
        );
        add(&mut conn, "G", &guide, -9 * 60);
        assert_eq!(prune(&conn, now()).unwrap(), 2);
        let left: Vec<String> = conn
            .prepare("SELECT title FROM programmes")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(left, ["Recent"]);
    }

    #[test]
    fn now_next_by_id_ignoring_case() {
        let mut conn = db();
        channel(&conn, "c", "Something else", Some("NEWS.ONE"));
        add(&mut conn, "Main", &news_guide(), 0);
        let n = now_next(&conn, "c", now()).unwrap();
        assert_eq!(n.matched, GuideMatch::Id);
        assert_eq!(n.guide_name.as_deref(), Some("Main"));
        assert_eq!(title(&n.now), Some("Evening News"));
        assert_eq!(
            n.now.as_ref().unwrap().description.as_deref(),
            Some("About Evening News")
        );
        assert_eq!(
            n.now.as_ref().unwrap().end_at.as_deref(),
            Some(stamp(at(30)).as_str())
        );
        assert_eq!(title(&n.next), Some("Weather"));
    }

    #[test]
    fn name_matches_only_when_unique_and_without_an_id_match() {
        let mut conn = db();
        channel(&conn, "film", "film night", None);
        channel(&conn, "shared", "Shared", None);
        channel(&conn, "id_elsewhere", "Film Night", Some("films.other"));
        add(&mut conn, "Main", &news_guide(), 0);
        let n = now_next(&conn, "film", now()).unwrap();
        assert_eq!(
            (n.matched, title(&n.now)),
            (GuideMatch::Name, Some("Film A"))
        );
        assert_eq!(
            now_next(&conn, "shared", now()).unwrap(),
            NowNext::unmatched()
        );

        // Its ID is in another guide: that guide is used, not the name.
        let other = parsed(
            vec![guide_channel("films.other", "Other films", true)],
            vec![show(0, "Other film", -5, Some(5))],
        );
        add(&mut conn, "Other", &other, 1);
        let n = now_next(&conn, "id_elsewhere", now()).unwrap();
        assert_eq!(
            (n.matched, title(&n.now)),
            (GuideMatch::Id, Some("Other film"))
        );
    }

    #[test]
    fn the_first_added_guide_wins_and_others_fill_gaps() {
        let mut conn = db();
        channel(&conn, "c", "News", Some("news.one"));
        let early = parsed(
            vec![guide_channel("news.one", "News", true)],
            vec![show(0, "Early later show", 60, Some(90))],
        );
        add(&mut conn, "Early", &early, 0);
        add(&mut conn, "Late", &news_guide(), 1);
        let n = now_next(&conn, "c", now()).unwrap();
        // "Early" has nothing on now, so "Late" fills the gap.
        assert_eq!(title(&n.now), Some("Evening News"));
        assert_eq!(n.guide_name.as_deref(), Some("Late"));

        let mut both = news_guide();
        both.programmes[0].title = "From early".into();
        let early_id = list(&conn).unwrap()[0].id.clone();
        store(&mut conn, &early_id, &both, at(2)).unwrap();
        let n = now_next(&conn, "c", now()).unwrap();
        assert_eq!(
            (title(&n.now), n.guide_name.as_deref()),
            (Some("From early"), Some("Early"))
        );
    }

    #[test]
    fn turned_off_guides_and_unknown_channels_match_nothing() {
        let mut conn = db();
        channel(&conn, "c", "News", Some("news.one"));
        let id = add(&mut conn, "Main", &news_guide(), 0);
        set_enabled(&conn, &id, false).unwrap();
        assert_eq!(now_next(&conn, "c", now()).unwrap(), NowNext::unmatched());
        assert_eq!(
            now_next(&conn, "nope", now()).unwrap(),
            NowNext::unmatched()
        );
    }

    #[test]
    fn matched_but_nothing_on_keeps_the_match() {
        let mut conn = db();
        channel(&conn, "c", "News", Some("news.one"));
        add(&mut conn, "Main", &news_guide(), 0);
        let n = now_next(&conn, "c", at(24 * 60)).unwrap();
        assert_eq!(n.matched, GuideMatch::Id);
        assert_eq!((n.now, n.next), (None, None));
    }
}

//! Channel repository: atomic diff-based import (research.md R9) and paged reads
//! (research.md R11). data-model.md → Channel.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::catalog_fetch::WEB_ATTRIBUTION;
use crate::discovery::identity::{channel_id, meta_hash};
use crate::discovery::normalize::{fold, language};
use crate::discovery::primary;
use crate::discovery::{NewChannel, ParsedCatalog, stream_url};
use crate::errors::AppError;
use crate::models::channel::{
    ChannelDetail, ChannelPage, ChannelSourceRef, ChannelSummary, Genre, HealthStatus, Language,
};
use crate::models::health::{CannotPlay, FailureKind, HealthFilter, HealthReason};
use crate::models::import::{ImportReport, SkipCount};
use crate::models::source::SourceFormat;
use crate::validation::schedule;

/// Largest page (contracts/commands.md `list_source_channels`).
pub const MAX_PAGE: u32 = 200;

/// Which source an import writes to.
#[derive(Debug, Clone, Copy)]
pub enum Target<'a> {
    /// Create a source with this (already validated) display name.
    New { display_name: &'a str },
    /// Apply the file to an existing source.
    Existing { source_id: &'a str },
}

/// Where an import's data came from, and what is stored about it.
#[derive(Debug, Clone)]
pub struct Origin {
    /// Shown in the report (`ImportReport.fileName`): a file name or the address's last
    /// path segment.
    pub report_name: String,
    /// data-model.md `Source.location`: the file name, or the full normalized address of
    /// a web catalog (never sent to the webview).
    pub location: String,
    /// data-model.md `Channel.sourceUrl`: the file name, or the catalog's host + path.
    pub channel_source_url: String,
    pub attribution: String,
    pub format: SourceFormat,
}

impl Origin {
    /// A playlist file (Phase 2 rules).
    pub fn file(file_name: &str) -> Self {
        Self {
            report_name: file_name.to_owned(),
            location: file_name.to_owned(),
            channel_source_url: file_name.to_owned(),
            attribution: format!("Imported from {file_name}"),
            format: SourceFormat::UserM3u,
        }
    }
}

fn write_lists(tx: &Transaction<'_>, id: &str, ch: &NewChannel) -> rusqlite::Result<()> {
    let mut lang = tx.prepare_cached(
        "INSERT OR IGNORE INTO channel_languages (channel_id, language) VALUES (?1, ?2)",
    )?;
    for code in &ch.languages {
        lang.execute(params![id, code])?;
    }
    let mut genre = tx.prepare_cached(
        "INSERT OR IGNORE INTO channel_genres (channel_id, genre) VALUES (?1, ?2)",
    )?;
    for g in &ch.genres {
        genre.execute(params![id, g.as_str()])?;
    }
    Ok(())
}

/// data-model.md `Channel.searchText` and `Channel.sortName` from a channel's stored
/// fields; `languages` are stored codes.
pub fn discovery_text(
    name: &str,
    original_name: &str,
    country_name: Option<&str>,
    languages: &[String],
    genres: &[Genre],
) -> (String, String) {
    let mut language_names: Vec<&str> = languages
        .iter()
        .map(|code| language::name_of(code).unwrap_or(code))
        .collect();
    language_names.sort_unstable();
    let genre_labels: Vec<&str> = Genre::ALL
        .into_iter()
        .filter(|g| genres.contains(g))
        .map(Genre::label)
        .collect();
    (
        fold::search_text(
            name,
            original_name,
            country_name,
            &language_names,
            &genre_labels,
        ),
        fold::fold(name),
    )
}

/// Fill `search_text` and `sort_name` for every channel and recompute every primary
/// (migration 0004 back-fill, research.md R9). Also used by tests that insert rows directly.
pub fn refresh_discovery_columns(conn: &Connection) -> rusqlite::Result<()> {
    type Stored = (
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let rows: Vec<Stored> = conn
        .prepare(
            "SELECT c.id, c.name, c.original_name, c.country_name,
                    (SELECT group_concat(language, ' ') FROM channel_languages
                     WHERE channel_id = c.id),
                    (SELECT group_concat(genre, ' ') FROM channel_genres WHERE channel_id = c.id)
             FROM channels c",
        )?
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut update =
        conn.prepare("UPDATE channels SET search_text = ?2, sort_name = ?3 WHERE id = ?1")?;
    for (id, name, original, country, langs, genres) in rows {
        let langs: Vec<String> = langs
            .as_deref()
            .unwrap_or("")
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let genres: Vec<Genre> = genres
            .as_deref()
            .unwrap_or("")
            .split_whitespace()
            .filter_map(Genre::parse)
            .collect();
        let (search, sort) = discovery_text(&name, &original, country.as_deref(), &langs, &genres);
        update.execute(params![id, search, sort])?;
    }
    primary::recompute_all(conn)
}

fn new_channel_text(ch: &NewChannel) -> (String, String) {
    discovery_text(
        &ch.name,
        &ch.original_name,
        ch.country_name.as_deref(),
        &ch.languages,
        &ch.genres,
    )
}

fn notes_json(ch: &NewChannel) -> String {
    serde_json::to_string(&ch.notes).unwrap_or_else(|_| "[]".to_owned())
}

/// Store `parsed` for `target` in ONE transaction: insert new channels, update changed
/// ones, leave unchanged ones untouched, delete missing ones (FR-006, FR-023).
/// Returns the source ID and the report.
pub fn apply_import(
    conn: &mut Connection,
    target: Target<'_>,
    file_name: &str,
    parsed: &ParsedCatalog,
) -> Result<(String, ImportReport), AppError> {
    apply_import_from(conn, target, &Origin::file(file_name), parsed)
}

/// [`apply_import`] for any origin (a file or a web catalog).
pub fn apply_import_from(
    conn: &mut Connection,
    target: Target<'_>,
    origin: &Origin,
    parsed: &ParsedCatalog,
) -> Result<(String, ImportReport), AppError> {
    let now = super::now();
    let tx = conn.transaction()?;
    let attribution = origin.attribution.as_str();
    let source_url = origin.channel_source_url.as_str();

    // Source row (data-model.md Source.id, Source.fileName, Source.format,
    // Source.attribution, Source.termsUrl, Source.createdAt, Source.updatedAt).
    // `existing`: channel id -> (meta hash, stream key).
    let (source_id, mut existing): (String, HashMap<String, (String, String)>) = match target {
        Target::New { display_name } => {
            let id = format!("src_{}", uuid::Uuid::new_v4().simple());
            tx.execute(
                "INSERT INTO sources (id, display_name, location, format, attribution, terms_url,
                                      enabled, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, NULL, 1, ?6, ?6)",
                params![
                    id,
                    display_name,
                    origin.location,
                    origin.format.as_db(),
                    attribution,
                    now
                ],
            )?;
            (id, HashMap::new())
        }
        Target::Existing { source_id } => {
            if tx
                .query_row("SELECT 1 FROM sources WHERE id = ?1", [source_id], |_| {
                    Ok(())
                })
                .optional()?
                .is_none()
            {
                return Err(AppError::not_found("source"));
            }
            let mut stmt =
                tx.prepare("SELECT id, meta_hash, stream_key FROM channels WHERE source_id = ?1")?;
            let map = stmt
                .query_map([source_id], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
                .collect::<rusqlite::Result<HashMap<String, (String, String)>>>()?;
            drop(stmt);
            (source_id.to_owned(), map)
        }
    };

    // The playlist's guide address, replaced on every import (009 data-model.md
    // `sources.guide_url`).
    tx.execute(
        "UPDATE sources SET guide_url = ?1 WHERE id = ?2",
        params![parsed.guide_url, source_id],
    )?;

    let (mut added, mut updated, mut unchanged) = (0u32, 0u32, 0u32);
    let mut seen: HashSet<String> = HashSet::with_capacity(parsed.channels.len());
    {
        let mut insert = tx.prepare_cached(
            "INSERT INTO channels (id, name, original_name, stream_url, stream_key, logo_url,
                 country_code, country_name, group_title, source_id, source_url, epg_id,
                 quality, notes, meta_hash, health_status, created_at, updated_at,
                 search_text, sort_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                     'unknown', ?16, ?16, ?17, ?18)",
        )?;
        let mut update = tx.prepare_cached(
            "UPDATE channels SET name = ?2, original_name = ?3, stream_url = ?4, logo_url = ?5,
                 country_code = ?6, country_name = ?7, group_title = ?8, source_url = ?9,
                 epg_id = ?10, quality = ?11, notes = ?12, meta_hash = ?13, updated_at = ?14,
                 search_text = ?15, sort_name = ?16
             WHERE id = ?1",
        )?;
        for ch in &parsed.channels {
            let id = channel_id(&source_id, &ch.stream_key);
            let hash = meta_hash(ch);
            match existing.remove(&id) {
                Some((old, _)) if old == hash => unchanged += 1,
                Some(_) => {
                    let (search, sort) = new_channel_text(ch);
                    update.execute(params![
                        id,
                        ch.name,
                        ch.original_name,
                        ch.stream_url,
                        ch.logo_url,
                        ch.country_code,
                        ch.country_name,
                        ch.group_title,
                        source_url,
                        ch.epg_id,
                        ch.quality,
                        notes_json(ch),
                        hash,
                        now,
                        search,
                        sort
                    ])?;
                    tx.execute("DELETE FROM channel_languages WHERE channel_id = ?1", [&id])?;
                    tx.execute("DELETE FROM channel_genres WHERE channel_id = ?1", [&id])?;
                    write_lists(&tx, &id, ch)?;
                    updated += 1;
                }
                None => {
                    // Channel.sourceId = this source; Channel.sourceUrl = the file name.
                    let (search, sort) = new_channel_text(ch);
                    insert.execute(params![
                        id,
                        ch.name,
                        ch.original_name,
                        ch.stream_url,
                        ch.stream_key,
                        ch.logo_url,
                        ch.country_code,
                        ch.country_name,
                        ch.group_title,
                        source_id,
                        source_url,
                        ch.epg_id,
                        ch.quality,
                        notes_json(ch),
                        hash,
                        now,
                        search,
                        sort
                    ])?;
                    write_lists(&tx, &id, ch)?;
                    added += 1;
                }
            }
            seen.insert(id);
        }
    }

    // Channels no longer in the file. Languages, genres and health checks cascade;
    // playlist entries have no foreign key and survive (FR-026).
    let removed = u32::try_from(existing.len()).unwrap_or(u32::MAX);
    {
        let mut delete = tx.prepare_cached("DELETE FROM channels WHERE id = ?1")?;
        for id in existing.keys() {
            delete.execute([id])?;
        }
    }
    // data-model.md `Channel.isPrimary`: the source's streams, and those it no longer holds.
    primary::recompute_source(&tx, &source_id)?;
    primary::recompute(&tx, existing.values().map(|(_, key)| key.as_str()))?;

    let report = ImportReport {
        imported_at: now.clone(),
        file_name: origin.report_name.clone(),
        total_entries: parsed.total_entries,
        added,
        updated,
        unchanged,
        removed,
        duplicates_combined: parsed.duplicates_combined,
        skipped: parsed
            .skipped
            .iter()
            .map(|&(reason, count)| SkipCount { reason, count })
            .collect(),
        skipped_entries: parsed.skipped_entries.clone(),
        skipped_entries_truncated: parsed.skipped_entries_truncated,
        replaced_characters: parsed.replaced_characters,
    };
    let report_json = serde_json::to_string(&report).map_err(AppError::internal)?;
    tx.execute(
        "UPDATE sources SET location = ?2, attribution = ?3, last_imported_at = ?4,
             last_report = ?5, updated_at = ?4
         WHERE id = ?1",
        params![source_id, origin.location, attribution, now, report_json],
    )?;
    tx.commit()?;
    Ok((source_id, report))
}

const SUMMARY_COLUMNS: &str = "c.id, c.name, c.quality, c.notes, c.country_code, c.country_name,
     c.health_status, c.last_checked_at, c.last_error, c.failure_kind, c.cannot_play";
/// Number of columns in [`SUMMARY_COLUMNS`].
const SUMMARY_LEN: usize = 11;

fn languages_of(conn: &Connection, id: &str) -> rusqlite::Result<Vec<Language>> {
    let mut stmt =
        conn.prepare_cached("SELECT language FROM channel_languages WHERE channel_id = ?1")?;
    let mut out: Vec<Language> = stmt
        .query_map([id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .map(|code| Language {
            name: language::name_of(&code).unwrap_or(&code).to_owned(),
            code,
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn genres_of(conn: &Connection, id: &str) -> rusqlite::Result<Vec<Genre>> {
    let mut stmt = conn.prepare_cached("SELECT genre FROM channel_genres WHERE channel_id = ?1")?;
    let found: Vec<Genre> = stmt
        .query_map([id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .iter()
        .filter_map(|g| Genre::parse(g))
        .collect();
    // Stable display order: the fixed genre order.
    Ok(Genre::ALL
        .into_iter()
        .filter(|g| found.contains(g))
        .collect())
}

fn summary_from_row(conn: &Connection, row: &Row<'_>) -> rusqlite::Result<ChannelSummary> {
    let id: String = row.get(0)?;
    let notes: String = row.get(3)?;
    Ok(ChannelSummary {
        name: row.get(1)?,
        quality: row.get(2)?,
        notes: serde_json::from_str(&notes).unwrap_or_default(),
        country_code: row.get(4)?,
        country_name: row.get(5)?,
        health_status: HealthStatus::parse(&row.get::<_, String>(6)?),
        last_checked_at: row.get(7)?,
        health_reason: row
            .get::<_, Option<String>>(8)?
            .as_deref()
            .and_then(HealthReason::parse),
        failure_kind: row
            .get::<_, Option<String>>(9)?
            .as_deref()
            .and_then(FailureKind::parse),
        cannot_play: CannotPlay::from_db(row.get(10)?),
        languages: languages_of(conn, &id)?,
        genres: genres_of(conn, &id)?,
        id,
    })
}

/// One page of a source's channels matching `filter`, ordered by name then id (FR-028,
/// FR-029, 003 FR-022). A switched-off source returns an empty page (FR-024;
/// data-model.md `Source.enabled`).
pub fn page(
    conn: &Connection,
    source_id: &str,
    offset: u32,
    limit: u32,
    filter: HealthFilter,
) -> Result<ChannelPage, AppError> {
    let enabled: Option<i64> = conn
        .query_row(
            "SELECT enabled FROM sources WHERE id = ?1",
            [source_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(enabled) = enabled else {
        return Err(AppError::not_found("source"));
    };
    let limit = limit.clamp(1, MAX_PAGE);
    if enabled == 0 {
        return Ok(ChannelPage {
            total: 0,
            offset,
            items: Vec::new(),
            hidden_count: 0,
        });
    }
    // Uses idx_channels_source_health (data-model.md migration 0003).
    let condition = filter
        .sql()
        .map_or_else(String::new, |sql| format!(" AND {sql}"));
    let all: i64 = conn.query_row(
        "SELECT COUNT(*) FROM channels c WHERE c.source_id = ?1",
        [source_id],
        |r| r.get(0),
    )?;
    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM channels c WHERE c.source_id = ?1{condition}"),
        [source_id],
        |r| r.get(0),
    )?;
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {SUMMARY_COLUMNS} FROM channels c
         WHERE c.source_id = ?1{condition}
         ORDER BY c.name COLLATE NOCASE, c.id
         LIMIT ?2 OFFSET ?3"
    ))?;
    let items = stmt
        .query_map(params![source_id, limit, offset], |row| {
            summary_from_row(conn, row)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ChannelPage {
        total: u32::try_from(total).unwrap_or(u32::MAX),
        offset,
        items,
        hidden_count: u32::try_from(all - total).unwrap_or(0),
    })
}

/// Full detail for one channel. Never includes the stream or logo URL (FR-028).
pub fn detail(conn: &Connection, channel_id: &str) -> Result<ChannelDetail, AppError> {
    let found = conn
        .query_row(
            &format!(
                "SELECT {SUMMARY_COLUMNS}, c.original_name, c.group_title, c.epg_id, c.stream_url,
                        c.source_id, s.display_name, c.stream_key, c.created_at, c.updated_at,
                        s.enabled, c.consecutive_failures, c.logo_url IS NOT NULL
                 FROM channels c JOIN sources s ON s.id = c.source_id
                 WHERE c.id = ?1"
            ),
            [channel_id],
            |row| {
                let n = SUMMARY_LEN;
                let stream_url: String = row.get(n + 3)?;
                let stream_key: String = row.get(n + 6)?;
                let enabled = row.get::<_, i64>(n + 9)? != 0;
                let failures: i64 = row.get(n + 10)?;
                Ok((
                    ChannelDetail {
                        summary: summary_from_row(conn, row)?,
                        original_name: row.get(n)?,
                        group_title: row.get(n + 1)?,
                        epg_id: row.get(n + 2)?,
                        stream_host: stream_url::redact(&stream_url),
                        source_id: row.get(n + 4)?,
                        source_name: row.get(n + 5)?,
                        same_stream_source_count: 0,
                        created_at: row.get(n + 7)?,
                        updated_at: row.get(n + 8)?,
                        next_check_at: None,
                        recent_checks: Vec::new(),
                        sources: Vec::new(),
                        has_logo: row.get(n + 11)?,
                    },
                    stream_key,
                    enabled,
                    failures,
                ))
            },
        )
        .optional()?;
    let Some((mut detail, stream_key, enabled, failures)) = found else {
        return Err(AppError::not_found("channel"));
    };
    // data-model.md Channel.nextCheckAt: computed from the current Check freshness;
    // `None` when the source is off. A channel never checked is due now.
    if enabled {
        let ttl = chrono::Duration::hours(i64::from(super::settings::load(conn)?.cache_ttl_hours));
        let s = &detail.summary;
        let input = super::health::schedule_input(
            match s.health_status {
                HealthStatus::Healthy => "healthy",
                HealthStatus::Degraded => "degraded",
                HealthStatus::Unavailable => "unavailable",
                _ => "unknown",
            },
            s.last_checked_at.as_deref(),
            s.failure_kind.map(FailureKind::as_db),
            failures,
        );
        detail.next_check_at = Some(
            schedule::next_check_at(&input, ttl).map_or_else(super::now, |at| {
                at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
            }),
        );
    }
    detail.recent_checks = super::health::recent_checks(conn, channel_id, 5)?;
    // Other sources holding the same stream (FR-019; data-model.md Channel.streamKey).
    let others: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT source_id) FROM channels WHERE stream_key = ?1 AND source_id <> ?2",
        params![stream_key, detail.source_id],
        |r| r.get(0),
    )?;
    detail.same_stream_source_count = u32::try_from(others).unwrap_or(u32::MAX);
    detail.sources = stream_sources(conn, &stream_key)?;
    Ok(detail)
}

/// Every turned-on source holding the stream: the primary's source first, then by name
/// (004 contracts/commands.md `get_channel`). Web catalogs carry the "User-provided"
/// attribution (constitution Principle I).
fn stream_sources(conn: &Connection, stream_key: &str) -> Result<Vec<ChannelSourceRef>, AppError> {
    let rows = conn
        .prepare_cached(
            "SELECT s.id, s.display_name, coalesce(s.attribution, '')
             FROM channels c JOIN sources s ON s.id = c.source_id
             WHERE c.stream_key = ?1 AND s.enabled = 1
             GROUP BY s.id
             ORDER BY max(c.is_primary) DESC, s.display_name COLLATE NOCASE, s.id",
        )?
        .query_map([stream_key], |r| {
            let attribution: String = r.get(2)?;
            Ok(ChannelSourceRef {
                source_id: r.get(0)?,
                source_name: r.get(1)?,
                user_provided: attribution == WEB_ATTRIBUTION,
                attribution,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// What playback needs to know about a channel (005 contracts/commands.md
/// `start_playback`). `stream_url` never leaves the backend.
#[derive(Debug, Clone)]
pub struct PlaybackTarget {
    pub stream_url: String,
    pub stream_key: String,
    pub source_enabled: bool,
    pub channel: crate::models::playback::PlayerChannel,
}

/// The channel to play, or `not_found`.
pub fn playback_target(conn: &Connection, channel_id: &str) -> Result<PlaybackTarget, AppError> {
    conn.query_row(
        "SELECT c.name, c.stream_url, c.stream_key, c.health_status, c.last_checked_at,
                c.last_error, c.logo_url IS NOT NULL, s.enabled, c.cannot_play
         FROM channels c JOIN sources s ON s.id = c.source_id
         WHERE c.id = ?1",
        [channel_id],
        |r| {
            Ok(PlaybackTarget {
                stream_url: r.get(1)?,
                stream_key: r.get(2)?,
                source_enabled: r.get::<_, i64>(7)? != 0,
                channel: crate::models::playback::PlayerChannel {
                    id: channel_id.to_owned(),
                    name: r.get(0)?,
                    health_status: HealthStatus::parse(&r.get::<_, String>(3)?),
                    last_checked_at: r.get(4)?,
                    health_reason: r
                        .get::<_, Option<String>>(5)?
                        .as_deref()
                        .and_then(HealthReason::parse),
                    cannot_play: CannotPlay::from_db(r.get(8)?),
                    has_logo: r.get(6)?,
                    not_in_sources: false,
                },
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::not_found("channel"))
}

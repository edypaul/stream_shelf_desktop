//! Discover queries (research.md R2–R5): the where-clause builder, result pages, facet
//! counts and browse entries over primary channels. No Tauri types here
//! (constitution Principle V).
//!
//! Only fixed SQL fragments are concatenated; every user value is a bound parameter.

use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use crate::discovery::normalize::fold::fold;
use crate::discovery::normalize::{country, language};
use crate::errors::AppError;
use crate::models::channel::{Genre, HealthStatus};
use crate::models::discover::{
    BrowseEntry, BrowseKind, ChannelCard, DiscoverFacets, DiscoverPage, DiscoverQuery,
    DiscoverSort, FacetValue, HealthCounts, MAX_TEXT_CHARS,
};
use crate::models::health::{CannotPlay, FailureKind, HealthFilter, HealthReason};

/// Most search words used (research.md R2).
pub const MAX_WORDS: usize = 8;
/// Longest search word, in characters.
pub const MAX_WORD_CHARS: usize = 64;
/// Largest page (contracts/commands.md `discover_channels`).
pub const MAX_LIMIT: u32 = 200;

/// The folded words of a search: input cut at 200 characters, at most 8 words of at most
/// 64 characters each. Empty when there is nothing to search for.
pub fn search_words(text: &str) -> Vec<String> {
    let cut: String = text.chars().take(MAX_TEXT_CHARS).collect();
    fold(&cut)
        .split(' ')
        .filter(|w| !w.is_empty())
        .take(MAX_WORDS)
        .map(|w| w.chars().take(MAX_WORD_CHARS).collect())
        .collect()
}

/// A `WHERE` condition over `channels c` and its parameters, numbered from 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Where {
    pub sql: String,
    pub params: Vec<Value>,
}

impl Where {
    fn and(&mut self, condition: &str) {
        self.sql.push_str(" AND ");
        self.sql.push_str(condition);
    }

    /// Bind `value` and return its placeholder (`?n`).
    fn bind(&mut self, value: impl Into<Value>) -> String {
        self.params.push(value.into());
        format!("?{}", self.params.len())
    }

    /// Bind every value and return `?a, ?b, …`.
    fn bind_list<'a>(&mut self, values: impl IntoIterator<Item = &'a str>) -> String {
        values
            .into_iter()
            .map(|v| self.bind(v.to_owned()))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// One filter: chosen values OR "unknown" (research.md R5). Nothing when no value is
    /// chosen. `known` builds the condition for a non-empty list of placeholders.
    fn filter(
        &mut self,
        values: &[String],
        unknown: Option<&str>,
        known: impl FnOnce(&str) -> String,
    ) {
        if values.is_empty() {
            return;
        }
        let codes: Vec<&str> = values
            .iter()
            .map(String::as_str)
            .filter(|v| *v != UNKNOWN)
            .collect();
        let mut parts = Vec::new();
        if !codes.is_empty() {
            let list = self.bind_list(codes);
            parts.push(known(&list));
        }
        if let Some(unknown) = unknown
            && values.iter().any(|v| v == UNKNOWN)
        {
            parts.push(unknown.to_owned());
        }
        if parts.is_empty() {
            // Only "unknown" for a filter that has no unknown value: nothing matches.
            parts.push("0".to_owned());
        }
        self.and(&format!("({})", parts.join(" OR ")));
    }
}

/// The value standing for "no country" or "no language".
pub const UNKNOWN: &str = "unknown";

/// A filter whose own values are counted with that filter left out (FR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facet {
    Country,
    Language,
    Genre,
    Source,
}

const NO_LANGUAGE: &str =
    "NOT EXISTS (SELECT 1 FROM channel_languages l WHERE l.channel_id = c.id)";

/// The condition for `query`: primary channels (which are always in turned-on sources),
/// every search word, every filter except `skip`, and the health choice when `with_health`
/// is set.
pub fn where_clause(query: &DiscoverQuery, skip: Option<Facet>, with_health: bool) -> Where {
    let mut w = Where {
        sql: "c.is_primary = 1".to_owned(),
        params: Vec::new(),
    };
    for word in search_words(&query.text) {
        // A plain substring test: both sides are folded, so no case-insensitive LIKE is
        // needed, and no character of the word has a special meaning (research.md R2).
        let p = w.bind(word);
        w.and(&format!("instr(c.search_text, {p}) > 0"));
    }
    if skip != Some(Facet::Country) {
        w.filter(&query.countries, Some("c.country_code IS NULL"), |list| {
            format!("c.country_code IN ({list})")
        });
    }
    if skip != Some(Facet::Language) {
        w.filter(&query.languages, Some(NO_LANGUAGE), |list| {
            format!(
                "EXISTS (SELECT 1 FROM channel_languages l
                         WHERE l.channel_id = c.id AND l.language IN ({list}))"
            )
        });
    }
    if skip != Some(Facet::Genre) {
        let genres: Vec<String> = query.genres.iter().map(|g| g.as_str().to_owned()).collect();
        w.filter(&genres, None, |list| {
            format!(
                "EXISTS (SELECT 1 FROM channel_genres g
                         WHERE g.channel_id = c.id AND g.genre IN ({list}))"
            )
        });
    }
    if skip != Some(Facet::Source) {
        w.filter(&query.sources, None, |list| {
            format!("c.source_id IN ({list})")
        });
    }
    if with_health && let Some(health) = query.health.sql() {
        w.and(health);
    }
    w
}

/// The Reliability order: Working, Unstable, Not checked yet, Not working, then by recent
/// success. Also Home's order for genre rows and Featured (specs/008 research.md R2, R3).
pub(crate) const RELIABILITY_ORDER: &str =
    "CASE c.health_status WHEN 'healthy' THEN 0 WHEN 'degraded' THEN 1
                          WHEN 'unavailable' THEN 3 ELSE 2 END,
     c.recent_ok * 1.0 / max(c.recent_total, 1) DESC, c.sort_name, c.id";

/// `ORDER BY` for a sort, always ending with `c.id` so pages are stable (research.md R3).
pub fn order_by(sort: DiscoverSort) -> &'static str {
    match sort {
        DiscoverSort::Name => "c.sort_name, c.id",
        DiscoverSort::Country => {
            "c.country_name IS NULL, c.country_name COLLATE NOCASE, c.sort_name, c.id"
        }
        DiscoverSort::RecentlyAdded => "c.created_at DESC, c.sort_name, c.id",
        DiscoverSort::Reliability => RELIABILITY_ORDER,
    }
}

/// The columns [`card`] reads, in order, from a `channels c` row (also used by `db::home`).
pub(crate) const CARD_COLUMNS: &str = "c.id, c.name, c.country_code, c.country_name, c.quality,
     c.health_status, c.last_checked_at, c.last_error, c.failure_kind, c.logo_url IS NOT NULL,
     c.cannot_play";

pub(crate) fn card(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChannelCard> {
    Ok(ChannelCard {
        id: row.get(0)?,
        name: row.get(1)?,
        country_code: row.get(2)?,
        country_name: row.get(3)?,
        quality: row.get(4)?,
        health_status: HealthStatus::parse(&row.get::<_, String>(5)?),
        last_checked_at: row.get(6)?,
        health_reason: row
            .get::<_, Option<String>>(7)?
            .as_deref()
            .and_then(HealthReason::parse),
        failure_kind: row
            .get::<_, Option<String>>(8)?
            .as_deref()
            .and_then(FailureKind::parse),
        has_logo: row.get(9)?,
        cannot_play: CannotPlay::from_db(row.get(10)?),
    })
}

fn count_u32(n: i64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// One page of Discover results with `total` (matches with the chosen health) and
/// `hiddenByHealth` (matches the health choice hides). `limit` is clamped to 1–200.
pub fn page(
    conn: &Connection,
    query: &DiscoverQuery,
    offset: u32,
    limit: u32,
) -> Result<DiscoverPage, AppError> {
    let limit = limit.clamp(1, MAX_LIMIT);

    // Both counts in one pass over the matches ignoring health.
    let all = where_clause(query, None, false);
    let shown = match query.health.sql() {
        Some(health) => format!("sum(CASE WHEN {health} THEN 1 ELSE 0 END)"),
        None => "count(*)".to_owned(),
    };
    let (matches, total): (i64, Option<i64>) = conn.query_row(
        &format!("SELECT count(*), {shown} FROM channels c WHERE {}", all.sql),
        params_from_iter(all.params.iter()),
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let total = total.unwrap_or(0);

    let mut w = where_clause(query, None, true);
    let limit_p = w.bind(i64::from(limit));
    let offset_p = w.bind(i64::from(offset));
    let items = conn
        .prepare_cached(&format!(
            "SELECT {CARD_COLUMNS} FROM channels c WHERE {}
             ORDER BY {} LIMIT {limit_p} OFFSET {offset_p}",
            w.sql,
            order_by(query.sort)
        ))?
        .query_map(params_from_iter(w.params.iter()), card)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(DiscoverPage {
        total: count_u32(total),
        offset,
        items,
        hidden_by_health: if query.health == HealthFilter::All {
            0
        } else {
            count_u32(matches - total)
        },
    })
}

/// `(value, label, count)` rows of one facet query.
fn facet_rows(conn: &Connection, sql: &str, w: &Where) -> rusqlite::Result<Vec<FacetValue>> {
    conn.prepare_cached(sql)?
        .query_map(params_from_iter(w.params.iter()), |r| {
            Ok(FacetValue {
                value: r.get(0)?,
                label: r.get(1)?,
                count: count_u32(r.get(2)?),
            })
        })?
        .collect()
}

/// List every chosen value (with 0 when it has no matches), then sort by label with
/// "Unknown" last (research.md R5).
fn finish(
    mut values: Vec<FacetValue>,
    chosen: &[String],
    label_of: impl Fn(&str) -> String,
) -> Vec<FacetValue> {
    for value in chosen {
        if !values.iter().any(|v| &v.value == value) {
            values.push(FacetValue {
                value: value.clone(),
                label: label_of(value),
                count: 0,
            });
        }
    }
    values.retain(|v| v.count > 0 || chosen.contains(&v.value));
    values.sort_by_cached_key(|v| (v.value == UNKNOWN, fold(&v.label), v.value.clone()));
    values
}

fn country_label(code: &str) -> String {
    if code == UNKNOWN {
        return "Unknown".to_owned();
    }
    country::lookup_code(code).map_or_else(|| code.to_owned(), |c| c.name.to_owned())
}

fn language_label(code: &str) -> String {
    if code == UNKNOWN {
        return "Unknown".to_owned();
    }
    language::name_of(code).unwrap_or(code).to_owned()
}

/// Count for each filter value given the search, the health choice and every other filter,
/// and the count for each health choice given the search and every filter
/// (contracts/commands.md `discover_facets`).
pub fn facets(conn: &Connection, query: &DiscoverQuery) -> Result<DiscoverFacets, AppError> {
    let w = where_clause(query, Some(Facet::Country), true);
    let countries = facet_rows(
        conn,
        &format!(
            "SELECT coalesce(c.country_code, '{UNKNOWN}'),
                    coalesce(max(c.country_name), c.country_code, 'Unknown'), count(*)
             FROM channels c WHERE {} GROUP BY c.country_code",
            w.sql
        ),
        &w,
    )?;
    let countries = finish(countries, &query.countries, country_label);

    let w = where_clause(query, Some(Facet::Language), true);
    let mut languages: Vec<FacetValue> = facet_rows(
        conn,
        &format!(
            "SELECT l.language, l.language, count(*)
             FROM channels c JOIN channel_languages l ON l.channel_id = c.id
             WHERE {} GROUP BY l.language",
            w.sql
        ),
        &w,
    )?
    .into_iter()
    .map(|v| FacetValue {
        label: language_label(&v.value),
        ..v
    })
    .collect();
    let unknown: i64 = conn.query_row(
        &format!(
            "SELECT count(*) FROM channels c WHERE {} AND {NO_LANGUAGE}",
            w.sql
        ),
        params_from_iter(w.params.iter()),
        |r| r.get(0),
    )?;
    languages.push(FacetValue {
        value: UNKNOWN.to_owned(),
        label: "Unknown".to_owned(),
        count: count_u32(unknown),
    });
    let languages = finish(languages, &query.languages, language_label);

    let w = where_clause(query, Some(Facet::Genre), true);
    let genres = facet_rows(
        conn,
        &format!(
            "SELECT g.genre, g.genre, count(*)
             FROM channels c JOIN channel_genres g ON g.channel_id = c.id
             WHERE {} GROUP BY g.genre",
            w.sql
        ),
        &w,
    )?;
    let genre_label = |v: &str| Genre::parse(v).map_or_else(|| v.to_owned(), |g| g.label().into());
    let genres = genres
        .into_iter()
        .map(|v| FacetValue {
            label: genre_label(&v.value),
            ..v
        })
        .collect();
    let chosen_genres: Vec<String> = query.genres.iter().map(|g| g.as_str().to_owned()).collect();
    let genres = finish(genres, &chosen_genres, genre_label);

    let w = where_clause(query, Some(Facet::Source), true);
    let sources = facet_rows(
        conn,
        &format!(
            "SELECT s.id, s.display_name, count(*)
             FROM channels c JOIN sources s ON s.id = c.source_id
             WHERE {} GROUP BY s.id",
            w.sql
        ),
        &w,
    )?;
    let source_label = |id: &str| {
        conn.query_row(
            "SELECT display_name FROM sources WHERE id = ?1",
            [id],
            |r| r.get::<_, String>(0),
        )
        .unwrap_or_else(|_| "Removed source".to_owned())
    };
    let sources = finish(sources, &query.sources, source_label);

    let w = where_clause(query, None, false);
    let sum = |f: HealthFilter| {
        format!(
            "coalesce(sum(CASE WHEN {} THEN 1 ELSE 0 END), 0)",
            f.sql().unwrap_or("1")
        )
    };
    let health = conn.query_row(
        &format!(
            "SELECT {}, count(*), {}, {}, {} FROM channels c WHERE {}",
            sum(HealthFilter::Playable),
            sum(HealthFilter::Unavailable),
            sum(HealthFilter::Unknown),
            sum(HealthFilter::CannotPlay),
            w.sql
        ),
        params_from_iter(w.params.iter()),
        |r| {
            Ok(HealthCounts {
                playable: count_u32(r.get(0)?),
                all: count_u32(r.get(1)?),
                unavailable: count_u32(r.get(2)?),
                unknown: count_u32(r.get(3)?),
                cannot_play: count_u32(r.get(4)?),
            })
        },
    )?;

    Ok(DiscoverFacets {
        countries,
        languages,
        genres,
        sources,
        health,
    })
}

/// Every country, language or genre among primary channels with its number of Working and
/// Unstable primaries (0 entries included), sorted by label with Unknown last
/// (contracts/commands.md `list_browse_entries`).
pub fn browse(conn: &Connection, kind: BrowseKind) -> Result<Vec<BrowseEntry>, AppError> {
    let playable = format!(
        "coalesce(sum(CASE WHEN {} THEN 1 ELSE 0 END), 0)",
        HealthFilter::Playable.sql().unwrap_or("1")
    );
    let sql = match kind {
        BrowseKind::Country => format!(
            "SELECT coalesce(c.country_code, '{UNKNOWN}'),
                    coalesce(max(c.country_name), c.country_code, 'Unknown'), {playable}
             FROM channels c WHERE c.is_primary = 1 GROUP BY c.country_code"
        ),
        BrowseKind::Language => format!(
            "SELECT l.language, l.language, {playable}
             FROM channels c JOIN channel_languages l ON l.channel_id = c.id
             WHERE c.is_primary = 1 GROUP BY l.language
             UNION ALL
             SELECT '{UNKNOWN}', 'Unknown', {playable}
             FROM channels c WHERE c.is_primary = 1 AND {NO_LANGUAGE}
             HAVING count(*) > 0"
        ),
        BrowseKind::Genre => format!(
            "SELECT g.genre, g.genre, {playable}
             FROM channels c JOIN channel_genres g ON g.channel_id = c.id
             WHERE c.is_primary = 1 GROUP BY g.genre"
        ),
    };
    let mut entries = conn
        .prepare_cached(&sql)?
        .query_map([], |r| {
            Ok(BrowseEntry {
                value: r.get(0)?,
                label: r.get(1)?,
                count: count_u32(r.get(2)?),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for entry in &mut entries {
        match kind {
            BrowseKind::Country => {}
            BrowseKind::Language => entry.label = language_label(&entry.value),
            BrowseKind::Genre => {
                if let Some(genre) = Genre::parse(&entry.value) {
                    entry.label = genre.label().to_owned();
                }
            }
        }
    }
    entries.sort_by_cached_key(|e| (e.value == UNKNOWN, fold(&e.label), e.value.clone()));
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> DiscoverQuery {
        DiscoverQuery {
            text: t.to_owned(),
            ..DiscoverQuery::default()
        }
    }

    #[test]
    fn words_are_folded_and_split() {
        assert_eq!(search_words("  Telefé   NEWS "), ["telefe", "news"]);
        assert_eq!(search_words(""), Vec::<String>::new());
        assert_eq!(search_words(" \t "), Vec::<String>::new());
    }

    #[test]
    fn at_most_eight_words_of_sixty_four_characters() {
        let many = (1..=10)
            .map(|i| format!("w{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(search_words(&many).len(), 8);
        assert_eq!(search_words(&many)[7], "w8");
        let long = "x".repeat(100);
        assert_eq!(search_words(&long)[0].chars().count(), 64);
    }

    #[test]
    fn input_is_cut_at_two_hundred_characters() {
        // 199 characters, a space, then a word that falls outside the limit.
        let text = format!("{} {}", "a".repeat(199), "late");
        assert!(!search_words(&text).contains(&"late".to_owned()));
        assert_eq!(search_words(&"é".repeat(250))[0].chars().count(), 64);
    }

    #[test]
    fn every_word_is_a_bound_parameter() {
        let w = where_clause(&text("100% news' OR 1=1 --"), None, false);
        assert_eq!(
            w.sql,
            "c.is_primary = 1 AND instr(c.search_text, ?1) > 0 \
             AND instr(c.search_text, ?2) > 0 AND instr(c.search_text, ?3) > 0 \
             AND instr(c.search_text, ?4) > 0 AND instr(c.search_text, ?5) > 0"
        );
        assert_eq!(
            w.params,
            ["100%", "news'", "or", "1=1", "--"]
                .map(|s| Value::Text(s.to_owned()))
                .to_vec()
        );
        assert!(!w.sql.contains("news"), "no user text in the SQL");
    }

    #[test]
    fn only_primaries_and_health_per_filter() {
        let mut q = DiscoverQuery::default();
        assert_eq!(where_clause(&q, None, false).sql, "c.is_primary = 1");
        assert_eq!(
            where_clause(&q, None, true).sql,
            "c.is_primary = 1 AND c.health_status IN ('healthy', 'degraded') \
             AND c.cannot_play IS NULL"
        );
        q.health = HealthFilter::All;
        assert_eq!(where_clause(&q, None, true).sql, "c.is_primary = 1");
        q.health = HealthFilter::Unavailable;
        assert!(
            where_clause(&q, None, true)
                .sql
                .ends_with("c.health_status = 'unavailable'")
        );
        q.health = HealthFilter::Unknown;
        assert!(
            where_clause(&q, None, true)
                .sql
                .ends_with("c.health_status IN ('unknown', 'checking')")
        );
    }

    #[test]
    fn filters_bind_values_and_handle_unknown() {
        let q = DiscoverQuery {
            countries: vec!["ES".into(), UNKNOWN.into()],
            languages: vec![UNKNOWN.into()],
            genres: vec![Genre::News, Genre::Kids],
            sources: vec!["src_1".into()],
            ..DiscoverQuery::default()
        };
        let w = where_clause(&q, None, false);
        assert!(
            w.sql
                .contains("(c.country_code IN (?1) OR c.country_code IS NULL)")
        );
        assert!(w.sql.contains(&format!("({NO_LANGUAGE})")));
        assert!(w.sql.contains("g.genre IN (?2, ?3)"));
        assert!(w.sql.contains("(c.source_id IN (?4))"));
        assert_eq!(
            w.params,
            ["ES", "news", "kids", "src_1"]
                .map(|s| Value::Text(s.to_owned()))
                .to_vec()
        );
        assert!(!w.sql.contains("ES") && !w.sql.contains("src_1"));
    }

    #[test]
    fn skip_leaves_out_one_filter() {
        let q = DiscoverQuery {
            countries: vec!["ES".into()],
            languages: vec!["es".into()],
            genres: vec![Genre::News],
            sources: vec!["src_1".into()],
            ..DiscoverQuery::default()
        };
        let sql = |skip| where_clause(&q, Some(skip), false).sql;
        assert!(!sql(Facet::Country).contains("country_code"));
        assert!(!sql(Facet::Language).contains("channel_languages"));
        assert!(!sql(Facet::Genre).contains("channel_genres"));
        assert!(!sql(Facet::Source).contains("source_id"));
        assert!(sql(Facet::Source).contains("country_code"));
    }

    #[test]
    fn an_unknown_source_matches_nothing() {
        let q = DiscoverQuery {
            sources: vec![UNKNOWN.into()],
            ..DiscoverQuery::default()
        };
        assert_eq!(
            where_clause(&q, None, false).sql,
            "c.is_primary = 1 AND (0)"
        );
    }

    #[test]
    fn every_sort_ends_with_id() {
        for sort in [
            DiscoverSort::Name,
            DiscoverSort::Country,
            DiscoverSort::RecentlyAdded,
            DiscoverSort::Reliability,
        ] {
            assert!(order_by(sort).ends_with("c.id"), "{sort:?}");
        }
    }
}

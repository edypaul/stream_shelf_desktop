//! Discover queries (research.md R2–R5): the where-clause builder, result pages, facet
//! counts and browse entries over primary channels. No Tauri types here
//! (constitution Principle V).
//!
//! Only fixed SQL fragments are concatenated; every user value is a bound parameter.

use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use crate::discovery::normalize::fold::fold;
use crate::errors::AppError;
use crate::models::channel::HealthStatus;
use crate::models::discover::{
    ChannelCard, DiscoverPage, DiscoverQuery, DiscoverSort, MAX_TEXT_CHARS,
};
use crate::models::health::{FailureKind, HealthFilter, HealthReason};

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
}

/// The condition for `query`: primary channels (which are always in turned-on sources),
/// every search word, and the health choice when `with_health` is set.
pub fn where_clause(query: &DiscoverQuery, with_health: bool) -> Where {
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
    if with_health && let Some(health) = query.health.sql() {
        w.and(health);
    }
    w
}

/// `ORDER BY` for a sort, always ending with `c.id` so pages are stable (research.md R3).
pub fn order_by(sort: DiscoverSort) -> &'static str {
    match sort {
        DiscoverSort::Name => "c.sort_name, c.id",
        DiscoverSort::Country => {
            "c.country_name IS NULL, c.country_name COLLATE NOCASE, c.sort_name, c.id"
        }
        DiscoverSort::RecentlyAdded => "c.created_at DESC, c.sort_name, c.id",
        DiscoverSort::Reliability => {
            "CASE c.health_status WHEN 'healthy' THEN 0 WHEN 'degraded' THEN 1
                                  WHEN 'unavailable' THEN 3 ELSE 2 END,
             c.recent_ok * 1.0 / max(c.recent_total, 1) DESC, c.sort_name, c.id"
        }
    }
}

const CARD_COLUMNS: &str = "c.id, c.name, c.country_code, c.country_name, c.quality,
     c.health_status, c.last_checked_at, c.last_error, c.failure_kind, c.logo_url IS NOT NULL";

fn card(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChannelCard> {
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
    let all = where_clause(query, false);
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

    let mut w = where_clause(query, true);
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
        let w = where_clause(&text("100% news' OR 1=1 --"), false);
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
        assert_eq!(where_clause(&q, false).sql, "c.is_primary = 1");
        assert_eq!(
            where_clause(&q, true).sql,
            "c.is_primary = 1 AND c.health_status IN ('healthy', 'degraded')"
        );
        q.health = HealthFilter::All;
        assert_eq!(where_clause(&q, true).sql, "c.is_primary = 1");
        q.health = HealthFilter::Unavailable;
        assert!(
            where_clause(&q, true)
                .sql
                .ends_with("c.health_status = 'unavailable'")
        );
        q.health = HealthFilter::Unknown;
        assert!(
            where_clause(&q, true)
                .sql
                .ends_with("c.health_status IN ('unknown', 'checking')")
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

//! Primary channel selection (research.md R1): for each stream key, the channel of the
//! first-created turned-on source is the one Discover lists. Works on a `rusqlite`
//! connection or transaction only; no Tauri types here (constitution Principle V).
//!
//! Callers run these inside the transaction that changed the channels or sources, so the
//! flags are never seen out of date (data-model.md `Channel.isPrimary`).

use rusqlite::{Connection, params};

/// `1` when the row is the first channel of its stream among turned-on sources, by source
/// `created_at`, then source `id`, then channel `id`. `IS` makes it `0` when no turned-on
/// source holds the stream.
const IS_FIRST: &str = "id IS (SELECT c.id FROM channels c JOIN sources s ON s.id = c.source_id
                               WHERE c.stream_key = channels.stream_key AND s.enabled = 1
                               ORDER BY s.created_at, s.id, c.id LIMIT 1)";

/// Recompute primaries for the given stream keys.
pub fn recompute<'a>(
    conn: &Connection,
    stream_keys: impl IntoIterator<Item = &'a str>,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(&format!(
        "UPDATE channels SET is_primary = ({IS_FIRST})
         WHERE stream_key = ?1 AND is_primary IS NOT ({IS_FIRST})"
    ))?;
    for key in stream_keys {
        stmt.execute([key])?;
    }
    Ok(())
}

/// Recompute primaries for every stream the source holds (after an import or after turning
/// it on or off). For a removal, collect its keys with [`keys_of_source`] first and call
/// [`recompute`] after deleting.
pub fn recompute_source(conn: &Connection, source_id: &str) -> rusqlite::Result<()> {
    conn.execute(
        &format!(
            "UPDATE channels SET is_primary = ({IS_FIRST})
             WHERE stream_key IN (SELECT stream_key FROM channels WHERE source_id = ?1)
               AND is_primary IS NOT ({IS_FIRST})"
        ),
        params![source_id],
    )?;
    Ok(())
}

/// Recompute every primary (migration back-fill). Ranks all channels in one pass instead
/// of one lookup per row; same order as [`IS_FIRST`].
pub fn recompute_all(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS primary_ids (id TEXT PRIMARY KEY) WITHOUT ROWID;
         DELETE FROM temp.primary_ids;
         INSERT INTO temp.primary_ids (id)
             SELECT id FROM (
                 SELECT c.id, row_number() OVER (PARTITION BY c.stream_key
                                                 ORDER BY s.created_at, s.id, c.id) AS rank
                 FROM channels c JOIN sources s ON s.id = c.source_id
                 WHERE s.enabled = 1)
             WHERE rank = 1;
         UPDATE channels SET is_primary = (id IN (SELECT id FROM temp.primary_ids))
             WHERE is_primary IS NOT (id IN (SELECT id FROM temp.primary_ids));
         DELETE FROM temp.primary_ids;",
    )
}

/// Distinct stream keys of a source's channels.
pub fn keys_of_source(conn: &Connection, source_id: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare_cached("SELECT DISTINCT stream_key FROM channels WHERE source_id = ?1")?
        .query_map([source_id], |r| r.get(0))?
        .collect()
}

/// Stream keys that break the rule: none or several primaries while a turned-on source
/// holds the stream, or a primary in a turned-off source. Empty when consistent; used by
/// tests.
pub fn violations(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    conn.prepare(
        "SELECT c.stream_key FROM channels c JOIN sources s ON s.id = c.source_id
         GROUP BY c.stream_key
         HAVING sum(c.is_primary) <> max(s.enabled)
             OR sum(CASE WHEN s.enabled = 0 THEN c.is_primary ELSE 0 END) > 0
         ORDER BY c.stream_key",
    )?
    .query_map([], |r| r.get(0))?
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A v4 database with sources created in order `a`, `b`, `c`.
    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&mut conn, Vec::new()).unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for (i, id) in ["a", "b", "c"].iter().enumerate() {
            conn.execute(
                "INSERT INTO sources (id, display_name, location, format, enabled, created_at,
                                      updated_at)
                 VALUES (?1, ?1, ?1, 'user_m3u', 1, ?2, ?2)",
                params![id, format!("2026-12-0{}T00:00:00.000Z", i + 1)],
            )
            .unwrap();
        }
        conn
    }

    fn add(conn: &Connection, source: &str, key: &str) {
        conn.execute(
            "INSERT INTO channels (id, name, original_name, stream_url, stream_key, source_id,
                                   created_at, updated_at)
             VALUES (?1 || ':' || ?2, ?2, ?2, ?2, ?2, ?1, 't', 't')",
            params![source, key],
        )
        .unwrap();
    }

    fn enable(conn: &Connection, source: &str, on: bool) {
        conn.execute(
            "UPDATE sources SET enabled = ?2 WHERE id = ?1",
            params![source, on],
        )
        .unwrap();
        recompute_source(conn, source).unwrap();
    }

    /// The source whose channel is primary for `key`, if any.
    fn primary(conn: &Connection, key: &str) -> Option<String> {
        conn.query_row(
            "SELECT source_id FROM channels WHERE stream_key = ?1 AND is_primary = 1",
            [key],
            |r| r.get(0),
        )
        .ok()
    }

    fn check(conn: &Connection) {
        assert_eq!(violations(conn).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn first_created_turned_on_source_wins() {
        let conn = db();
        add(&conn, "c", "x");
        add(&conn, "b", "x");
        add(&conn, "c", "y");
        recompute(&conn, ["x", "y"]).unwrap();
        assert_eq!(primary(&conn, "x").as_deref(), Some("b"));
        assert_eq!(primary(&conn, "y").as_deref(), Some("c"));
        check(&conn);
    }

    #[test]
    fn ties_on_created_at_fall_back_to_source_id() {
        let conn = db();
        conn.execute("UPDATE sources SET created_at = 'same'", [])
            .unwrap();
        add(&conn, "c", "x");
        add(&conn, "b", "x");
        recompute_all(&conn).unwrap();
        assert_eq!(primary(&conn, "x").as_deref(), Some("b"));
    }

    #[test]
    fn turning_a_source_off_and_on_moves_the_primary() {
        let conn = db();
        add(&conn, "a", "x");
        add(&conn, "b", "x");
        recompute_all(&conn).unwrap();
        assert_eq!(primary(&conn, "x").as_deref(), Some("a"));

        enable(&conn, "a", false);
        assert_eq!(primary(&conn, "x").as_deref(), Some("b"));
        check(&conn);

        enable(&conn, "a", true);
        assert_eq!(primary(&conn, "x").as_deref(), Some("a"));
        check(&conn);
    }

    #[test]
    fn removing_a_source_moves_the_primary() {
        let conn = db();
        add(&conn, "a", "x");
        add(&conn, "b", "x");
        recompute_all(&conn).unwrap();
        let keys = keys_of_source(&conn, "a").unwrap();
        conn.execute("DELETE FROM channels WHERE source_id = 'a'", [])
            .unwrap();
        recompute(&conn, keys.iter().map(String::as_str)).unwrap();
        assert_eq!(primary(&conn, "x").as_deref(), Some("b"));
        check(&conn);
    }

    #[test]
    fn a_stream_only_in_turned_off_sources_has_no_primary() {
        let conn = db();
        add(&conn, "a", "x");
        add(&conn, "b", "x");
        recompute_all(&conn).unwrap();
        enable(&conn, "a", false);
        enable(&conn, "b", false);
        assert_eq!(primary(&conn, "x"), None);
        check(&conn);
    }

    #[test]
    fn an_older_source_gaining_the_stream_takes_over() {
        let conn = db();
        add(&conn, "b", "x");
        recompute(&conn, ["x"]).unwrap();
        assert_eq!(primary(&conn, "x").as_deref(), Some("b"));
        add(&conn, "a", "x");
        recompute_source(&conn, "a").unwrap();
        assert_eq!(primary(&conn, "x").as_deref(), Some("a"));
        check(&conn);
    }

    #[test]
    fn violations_reports_broken_streams() {
        let conn = db();
        add(&conn, "a", "x");
        add(&conn, "b", "x");
        add(&conn, "a", "y");
        // Nothing computed yet: both streams lack a primary.
        assert_eq!(violations(&conn).unwrap(), vec!["x", "y"]);
        recompute_all(&conn).unwrap();
        check(&conn);
        conn.execute("UPDATE channels SET is_primary = 1", [])
            .unwrap();
        assert_eq!(violations(&conn).unwrap(), vec!["x"]);
    }
}

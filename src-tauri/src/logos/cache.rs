//! Logo disk cache (research.md R8): files named by URL hash with `logo_cache` rows,
//! freshness, remembered failures and LRU eviction. No Tauri types here
//! (constitution Principle V).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use url::Url;

use super::fetch::LogoFormat;

/// A stored logo is reused without network this long after `fetched_at`.
pub const FRESH_FOR: Duration = Duration::days(7);
/// A refused or failed download is not retried before this.
pub const FAIL_FOR: Duration = Duration::hours(24);
/// `last_used_at` is written at most this often per logo.
pub const TOUCH_EVERY: Duration = Duration::minutes(1);
/// Total size that triggers eviction, and the size it evicts down to.
pub const MAX_TOTAL_BYTES: i64 = 100 * 1024 * 1024;
pub const EVICT_TO_BYTES: i64 = 90 * 1024 * 1024;

fn stamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn parse(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// data-model.md `LogoCache.urlHash`: hex SHA-256 of the normalized logo URL (the `url`
/// crate's serialization: lower-case scheme and host, default port dropped).
pub fn url_hash(url: &Url) -> String {
    Sha256::digest(url.as_str().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The cached file for a hash.
pub fn file_path(dir: &Path, hash: &str) -> PathBuf {
    dir.join(hash)
}

/// One `logo_cache` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// `None` for a failure row (no file).
    pub format: Option<LogoFormat>,
    pub bytes: i64,
    pub fetched_at: Option<DateTime<Utc>>,
    pub failed_until: Option<DateTime<Utc>>,
}

pub fn get(conn: &Connection, hash: &str) -> rusqlite::Result<Option<Entry>> {
    conn.query_row(
        "SELECT format, bytes, fetched_at, failed_until FROM logo_cache WHERE url_hash = ?1",
        [hash],
        |r| {
            Ok(Entry {
                format: r
                    .get::<_, Option<String>>(0)?
                    .as_deref()
                    .and_then(LogoFormat::parse),
                bytes: r.get(1)?,
                fetched_at: r.get::<_, Option<String>>(2)?.as_deref().and_then(parse),
                failed_until: r.get::<_, Option<String>>(3)?.as_deref().and_then(parse),
            })
        },
    )
    .optional()
}

/// What to do with a request, given the row (research.md R8, contracts "Logo protocol").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// Serve the stored file; no network.
    Serve(LogoFormat),
    /// A failure is remembered and there is no file: 404, no network.
    Refuse,
    /// A failure is remembered but an older file exists: serve it, no network.
    ServeStale(LogoFormat),
    /// Download. When `stale` is set, serve that file if the download fails.
    Fetch { stale: Option<LogoFormat> },
}

pub fn plan(entry: Option<&Entry>, now: DateTime<Utc>) -> Plan {
    let Some(entry) = entry else {
        return Plan::Fetch { stale: None };
    };
    let failing = entry.failed_until.is_some_and(|until| now < until);
    match entry.format {
        Some(format) if entry.fetched_at.is_some_and(|at| now < at + FRESH_FOR) => {
            Plan::Serve(format)
        }
        Some(format) if failing => Plan::ServeStale(format),
        Some(format) => Plan::Fetch {
            stale: Some(format),
        },
        None if failing => Plan::Refuse,
        None => Plan::Fetch { stale: None },
    }
}

/// Read a stored file, if it is still there.
pub fn read(dir: &Path, hash: &str) -> Option<Vec<u8>> {
    fs::read(file_path(dir, hash)).ok()
}

/// Write the file, then its row (fresh, used now, no failure).
pub fn store(
    conn: &Connection,
    dir: &Path,
    hash: &str,
    bytes: &[u8],
    format: LogoFormat,
    now: DateTime<Utc>,
) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = file_path(dir, hash);
    let partial = path.with_extension("part");
    fs::write(&partial, bytes)?;
    fs::rename(&partial, &path)?;
    let at = stamp(now);
    conn.execute(
        "INSERT INTO logo_cache (url_hash, format, bytes, fetched_at, last_used_at, failed_until)
         VALUES (?1, ?2, ?3, ?4, ?4, NULL)
         ON CONFLICT (url_hash) DO UPDATE SET format = ?2, bytes = ?3, fetched_at = ?4,
             last_used_at = ?4, failed_until = NULL",
        params![hash, format.as_db(), bytes.len() as i64, at],
    )
    .map_err(io::Error::other)?;
    Ok(())
}

/// Remember a refused or failed download for 24 h. A row with a file keeps it (served as
/// stale); a new row is a failure row with no format (data-model.md `LogoCache.format`).
pub fn remember_failure(conn: &Connection, hash: &str, now: DateTime<Utc>) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO logo_cache (url_hash, format, bytes, fetched_at, last_used_at, failed_until)
         VALUES (?1, NULL, 0, NULL, ?2, ?3)
         ON CONFLICT (url_hash) DO UPDATE SET failed_until = ?3, last_used_at = ?2",
        params![hash, stamp(now), stamp(now + FAIL_FOR)],
    )?;
    Ok(())
}

/// Record a use, at most once a minute per logo (no write in between).
pub fn touch(conn: &Connection, hash: &str, now: DateTime<Utc>) -> rusqlite::Result<bool> {
    let changed = conn.execute(
        "UPDATE logo_cache SET last_used_at = ?2 WHERE url_hash = ?1 AND last_used_at <= ?3",
        params![hash, stamp(now), stamp(now - TOUCH_EVERY)],
    )?;
    Ok(changed > 0)
}

/// Sum of stored bytes.
pub fn total_bytes(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT coalesce(sum(bytes), 0) FROM logo_cache WHERE format IS NOT NULL",
        [],
        |r| r.get(0),
    )
}

/// Once the total is over 100 MB, delete the least recently used files until it is at
/// most 90 MB. Returns how many were removed.
pub fn evict(conn: &Connection, dir: &Path) -> rusqlite::Result<usize> {
    let mut total = total_bytes(conn)?;
    if total <= MAX_TOTAL_BYTES {
        return Ok(0);
    }
    let victims: Vec<(String, i64)> = conn
        .prepare(
            "SELECT url_hash, bytes FROM logo_cache WHERE format IS NOT NULL
             ORDER BY last_used_at, url_hash",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut removed = 0;
    for (hash, bytes) in victims {
        if total <= EVICT_TO_BYTES {
            break;
        }
        let _ = fs::remove_file(file_path(dir, &hash));
        conn.execute("DELETE FROM logo_cache WHERE url_hash = ?1", [&hash])?;
        total -= bytes;
        removed += 1;
    }
    Ok(removed)
}

/// Delete every file and row (the setting was turned off, FR-020c).
pub fn clear(conn: &Connection, dir: &Path) -> io::Result<()> {
    conn.execute("DELETE FROM logo_cache", [])
        .map_err(io::Error::other)?;
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&mut conn, Vec::new()).unwrap();
        conn
    }

    fn t0() -> DateTime<Utc> {
        parse("2026-12-01T12:00:00.000Z").unwrap()
    }

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn hash_names_files_and_ignores_spelling_differences() {
        let h = url_hash(&url("https://Logo.Example.com:443/a.png"));
        assert_eq!(h, url_hash(&url("https://logo.example.com/a.png")));
        assert_ne!(h, url_hash(&url("https://logo.example.com/b.png")));
        assert_eq!(h.len(), 64);
        assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
        let dir = Path::new("cache");
        assert_eq!(file_path(dir, &h), dir.join(&h));
    }

    #[test]
    fn stored_logo_is_reused_for_seven_days_then_refetched() {
        let conn = db();
        let dir = tempfile::tempdir().unwrap();
        store(&conn, dir.path(), "h", b"img", LogoFormat::Png, t0()).unwrap();
        assert_eq!(read(dir.path(), "h").as_deref(), Some(&b"img"[..]));
        let row = get(&conn, "h").unwrap();
        assert_eq!(row.as_ref().unwrap().bytes, 3);
        let at = |d: Duration| plan(row.as_ref(), t0() + d);
        assert_eq!(at(Duration::days(6)), Plan::Serve(LogoFormat::Png));
        assert_eq!(
            at(Duration::days(7)),
            Plan::Fetch {
                stale: Some(LogoFormat::Png)
            }
        );
        assert_eq!(plan(None, t0()), Plan::Fetch { stale: None });
    }

    #[test]
    fn failure_blocks_requests_for_a_day() {
        let conn = db();
        remember_failure(&conn, "bad", t0()).unwrap();
        let row = get(&conn, "bad").unwrap().unwrap();
        assert_eq!(row.format, None, "failure rows have no format");
        assert_eq!(row.bytes, 0);
        assert_eq!(plan(Some(&row), t0() + Duration::hours(23)), Plan::Refuse);
        assert_eq!(
            plan(Some(&row), t0() + Duration::hours(24)),
            Plan::Fetch { stale: None }
        );
    }

    #[test]
    fn failed_refetch_keeps_serving_the_old_file() {
        let conn = db();
        let dir = tempfile::tempdir().unwrap();
        store(&conn, dir.path(), "h", b"old", LogoFormat::Gif, t0()).unwrap();
        let later = t0() + Duration::days(8);
        remember_failure(&conn, "h", later).unwrap();
        let row = get(&conn, "h").unwrap().unwrap();
        assert_eq!(row.format, Some(LogoFormat::Gif));
        assert_eq!(
            plan(Some(&row), later + Duration::hours(1)),
            Plan::ServeStale(LogoFormat::Gif)
        );
        // A later successful download clears the failure.
        store(
            &conn,
            dir.path(),
            "h",
            b"new",
            LogoFormat::Png,
            later + Duration::days(2),
        )
        .unwrap();
        let row = get(&conn, "h").unwrap().unwrap();
        assert_eq!(row.failed_until, None);
        assert_eq!(read(dir.path(), "h").as_deref(), Some(&b"new"[..]));
    }

    #[test]
    fn last_used_is_written_at_most_once_a_minute() {
        let conn = db();
        let dir = tempfile::tempdir().unwrap();
        store(&conn, dir.path(), "h", b"x", LogoFormat::Png, t0()).unwrap();
        assert!(!touch(&conn, "h", t0() + Duration::seconds(30)).unwrap());
        assert!(touch(&conn, "h", t0() + Duration::seconds(60)).unwrap());
        assert!(!touch(&conn, "h", t0() + Duration::seconds(100)).unwrap());
        assert!(touch(&conn, "h", t0() + Duration::seconds(121)).unwrap());
    }

    #[test]
    fn eviction_removes_least_recently_used_down_to_ninety_megabytes() {
        let conn = db();
        let dir = tempfile::tempdir().unwrap();
        // 101 rows of 1 MB (files are tiny; the row size is what counts).
        const MB: i64 = 1024 * 1024;
        for i in 0..101 {
            let hash = format!("h{i:03}");
            store(&conn, dir.path(), &hash, b"x", LogoFormat::Png, t0()).unwrap();
            conn.execute(
                "UPDATE logo_cache SET bytes = ?2, last_used_at = ?3 WHERE url_hash = ?1",
                params![hash, MB, stamp(t0() + Duration::minutes(i))],
            )
            .unwrap();
        }
        remember_failure(&conn, "failed", t0()).unwrap();
        assert_eq!(total_bytes(&conn).unwrap(), 101 * MB);
        assert_eq!(evict(&conn, dir.path()).unwrap(), 11);
        assert_eq!(total_bytes(&conn).unwrap(), 90 * MB);
        assert!(get(&conn, "h000").unwrap().is_none());
        assert!(get(&conn, "h010").unwrap().is_none());
        assert!(read(dir.path(), "h000").is_none());
        assert!(
            get(&conn, "h011").unwrap().is_some(),
            "the 12th oldest stays"
        );
        assert!(read(dir.path(), "h011").is_some());
        assert!(get(&conn, "failed").unwrap().is_some(), "failure rows stay");
        assert_eq!(evict(&conn, dir.path()).unwrap(), 0, "under the limit");
    }

    #[test]
    fn clear_deletes_files_and_rows() {
        let conn = db();
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("logos");
        store(&conn, &cache, "h", b"x", LogoFormat::Png, t0()).unwrap();
        remember_failure(&conn, "f", t0()).unwrap();
        clear(&conn, &cache).unwrap();
        assert!(!cache.exists());
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM logo_cache", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0);
        clear(&conn, &cache).unwrap();
    }
}

//! Source repository (data-model.md → Source; contracts/commands.md).

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::catalog_fetch;
use crate::discovery::primary;
use crate::errors::AppError;
use crate::models::health::HealthTotals;
use crate::models::import::ImportReport;
use crate::models::source::{
    GuideOffer, RefreshError, RefreshErrorReason, SourceFormat, SourceSummary,
};

/// Longest display name, in characters (data-model.md `Source.displayName`).
pub const MAX_DISPLAY_NAME_CHARS: usize = 80;

// Health totals use idx_channels_source_health (data-model.md `Source.healthTotals`).
const SELECT: &str = "SELECT s.id, s.display_name, s.location, s.enabled, s.created_at,
            s.last_imported_at, s.last_report,
            (SELECT COUNT(*) FROM channels c WHERE c.source_id = s.id),
            s.format, s.last_refresh_at, s.last_refresh_error, s.last_refresh_error_at,
            (SELECT COUNT(*) FROM channels c WHERE c.source_id = s.id AND c.health_status = 'healthy'),
            (SELECT COUNT(*) FROM channels c WHERE c.source_id = s.id AND c.health_status = 'degraded'),
            (SELECT COUNT(*) FROM channels c WHERE c.source_id = s.id AND c.health_status = 'unavailable'),
            s.attribution, s.terms_url,
            CASE WHEN EXISTS (SELECT 1 FROM guide_sources g WHERE g.location = s.guide_url)
                 THEN NULL ELSE s.guide_url END
     FROM sources s";

/// The wording the app itself stores for a source the user added (`Origin::file`,
/// `catalog_fetch::WEB_ATTRIBUTION`): it credits no provider, so it is not shown.
fn shown_attribution(raw: Option<String>) -> Option<String> {
    let text = raw?.trim().to_owned();
    let own = text.is_empty()
        || text == catalog_fetch::WEB_ATTRIBUTION
        || text.starts_with("Imported from ");
    (!own).then_some(text)
}

/// A stored terms address the browser may open: http or https with a host (007 research.md
/// R16). The address itself never leaves Rust.
pub fn terms_page(raw: &str) -> Option<url::Url> {
    let url = url::Url::parse(raw.trim()).ok()?;
    let web = matches!(url.scheme(), "http" | "https");
    (web && url.host_str().is_some_and(|h| !h.is_empty())).then_some(url)
}

/// The terms page of source `id` (007 contracts/commands.md `open_source_terms`).
pub fn terms_url(conn: &Connection, id: &str) -> Result<url::Url, AppError> {
    let raw: Option<String> = conn
        .query_row("SELECT terms_url FROM sources WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| AppError::not_found("source"))?;
    raw.as_deref()
        .and_then(terms_page)
        .ok_or_else(|| AppError::invalid("This source has no terms page."))
}

fn count(row: &Row<'_>, i: usize) -> rusqlite::Result<u32> {
    Ok(u32::try_from(row.get::<_, i64>(i)?).unwrap_or(u32::MAX))
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<SourceSummary> {
    let report: Option<String> = row.get(6)?;
    let location: String = row.get(2)?;
    let format = SourceFormat::parse(&row.get::<_, String>(8)?);
    let channel_count = count(row, 7)?;
    let (healthy, degraded, unavailable) = (count(row, 12)?, count(row, 13)?, count(row, 14)?);
    // A web source's location is its full address: only host + path and the last path
    // segment ever leave this function (FR-035).
    let (file_name, catalog_display) = match format {
        SourceFormat::UserM3u => (location, None),
        SourceFormat::M3u => match url::Url::parse(&location) {
            Ok(url) => (
                catalog_fetch::report_name(&url),
                Some(catalog_fetch::catalog_display(&url)),
            ),
            Err(_) => ("(invalid address)".to_owned(), None),
        },
    };
    let last_refresh_error = match (
        row.get::<_, Option<String>>(10)?,
        row.get::<_, Option<String>>(11)?,
    ) {
        (Some(code), Some(at)) => {
            RefreshErrorReason::parse(&code).map(|reason| RefreshError { reason, at })
        }
        _ => None,
    };
    let terms = row
        .get::<_, Option<String>>(16)?
        .as_deref()
        .and_then(terms_page);
    let guide_offer = row
        .get::<_, Option<String>>(17)?
        .and_then(|raw| url::Url::parse(&raw).ok())
        .map(|url| GuideOffer {
            display: catalog_fetch::catalog_display(&url),
        });
    Ok(SourceSummary {
        guide_offer,
        attribution: shown_attribution(row.get(15)?),
        has_terms: terms.is_some(),
        terms_host: terms.and_then(|u| u.host_str().map(str::to_owned)),
        id: row.get(0)?,
        display_name: row.get(1)?,
        file_name,
        format,
        kind: format.kind(),
        catalog_display,
        enabled: row.get::<_, i64>(3)? != 0,
        created_at: row.get(4)?,
        last_imported_at: row.get(5)?,
        // A report that no longer parses is simply not shown.
        last_report: report.and_then(|json| serde_json::from_str::<ImportReport>(&json).ok()),
        channel_count,
        last_refresh_at: row.get(9)?,
        last_refresh_error,
        health_totals: HealthTotals {
            healthy,
            degraded,
            unavailable,
            unknown: channel_count.saturating_sub(healthy + degraded + unavailable),
        },
    })
}

/// All sources ordered by name, case-insensitively.
pub fn list(conn: &Connection) -> Result<Vec<SourceSummary>, AppError> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} ORDER BY s.display_name COLLATE NOCASE, s.id"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// The playlist guide address of source `id` (009 `add_guide_from_source`); `not_found`
/// when the source or its address is missing.
pub fn guide_url(conn: &Connection, id: &str) -> Result<url::Url, AppError> {
    let raw: Option<String> = conn
        .query_row("SELECT guide_url FROM sources WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| AppError::not_found("source"))?;
    raw.as_deref()
        .and_then(|r| url::Url::parse(r).ok())
        .ok_or_else(|| AppError::not_found("guide address"))
}

pub fn get(conn: &Connection, id: &str) -> Result<SourceSummary, AppError> {
    conn.query_row(&format!("{SELECT} WHERE s.id = ?1"), [id], from_row)
        .optional()?
        .ok_or_else(|| AppError::not_found("source"))
}

/// The stored format of a source, or `None` if it does not exist.
pub fn format_of(conn: &Connection, id: &str) -> Result<Option<SourceFormat>, AppError> {
    Ok(conn
        .query_row("SELECT format FROM sources WHERE id = ?1", [id], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
        .map(|f| SourceFormat::parse(&f)))
}

/// Whether a web catalog with this normalized address exists (data-model.md
/// `Source.kind`, unique web location).
pub fn web_location_exists(conn: &Connection, location: &str) -> Result<bool, AppError> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM sources WHERE format = 'm3u' AND location = ?1",
            [location],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

pub fn exists(conn: &Connection, id: &str) -> Result<bool, AppError> {
    Ok(conn
        .query_row("SELECT 1 FROM sources WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some())
}

/// Trim and check 1–80 characters (FR-022; data-model.md `Source.displayName`).
pub fn validate_display_name(raw: &str) -> Result<String, AppError> {
    let name = raw.trim();
    let len = name.chars().count();
    if len == 0 || len > MAX_DISPLAY_NAME_CHARS {
        return Err(AppError::invalid("Source name must be 1–80 characters."));
    }
    Ok(name.to_owned())
}

/// Default name from a file stem, made unique with " (2)", " (3)", …
pub fn unique_default_name(conn: &Connection, stem: &str) -> Result<String, AppError> {
    let mut base: String = stem
        .trim()
        .chars()
        .take(MAX_DISPLAY_NAME_CHARS - 5)
        .collect();
    if base.trim().is_empty() {
        base = "Playlist".to_owned();
    }
    let base = base.trim().to_owned();
    let taken = |name: &str| -> Result<bool, AppError> {
        Ok(conn
            .query_row(
                "SELECT 1 FROM sources WHERE display_name = ?1 COLLATE NOCASE",
                [name],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    };
    if !taken(&base)? {
        return Ok(base);
    }
    for n in 2.. {
        let candidate = format!("{base} ({n})");
        if !taken(&candidate)? {
            return Ok(candidate);
        }
    }
    unreachable!("an unused name always exists")
}

fn touch(
    conn: &Connection,
    id: &str,
    set: &str,
    value: &dyn rusqlite::ToSql,
) -> Result<(), AppError> {
    let now = super::now();
    let changed = conn.execute(
        &format!("UPDATE sources SET {set} = ?1, updated_at = ?2 WHERE id = ?3"),
        params![value, now, id],
    )?;
    if changed == 0 {
        return Err(AppError::not_found("source"));
    }
    Ok(())
}

/// Rename a source (FR-022). Sets a new `Source.updatedAt`.
pub fn rename(conn: &Connection, id: &str, display_name: &str) -> Result<SourceSummary, AppError> {
    let name = validate_display_name(display_name)?;
    touch(conn, id, "display_name", &name)?;
    get(conn, id)
}

/// Switch a source on or off without touching its channels (FR-024). Primaries for its
/// streams move in the same transaction (004 research.md R1).
pub fn set_enabled(
    conn: &mut Connection,
    id: &str,
    enabled: bool,
) -> Result<SourceSummary, AppError> {
    let tx = conn.transaction()?;
    touch(&tx, id, "enabled", &i64::from(enabled))?;
    primary::recompute_source(&tx, id)?;
    tx.commit()?;
    get(conn, id)
}

/// Delete the channels, then the source, in one transaction (FR-025). Playlist entries
/// have no foreign key and are kept (FR-026).
pub fn remove(conn: &mut Connection, id: &str) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    if tx
        .query_row("SELECT 1 FROM sources WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_none()
    {
        return Err(AppError::not_found("source"));
    }
    let keys = primary::keys_of_source(&tx, id)?;
    tx.execute("DELETE FROM channels WHERE source_id = ?1", [id])?;
    tx.execute("DELETE FROM sources WHERE id = ?1", [id])?;
    primary::recompute(&tx, keys.iter().map(String::as_str))?;
    tx.commit()?;
    Ok(())
}

// 007 T047.
#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&mut conn, Vec::new()).unwrap();
        conn
    }

    fn source(conn: &Connection, id: &str, attribution: Option<&str>, terms: Option<&str>) {
        conn.execute(
            "INSERT INTO sources (id, display_name, location, format, attribution, terms_url,
                                  enabled, created_at, updated_at)
             VALUES (?1, ?1, 'x.m3u', 'user_m3u', ?2, ?3, 1, 't', 't')",
            params![id, attribution, terms],
        )
        .unwrap();
    }

    #[test]
    fn attribution_is_trimmed_and_the_apps_own_wording_is_not_shown() {
        let conn = db();
        source(
            &conn,
            "a",
            Some("  Channel list by Example Org, CC0  "),
            None,
        );
        source(&conn, "b", Some("   "), None);
        source(&conn, "c", None, None);
        source(&conn, "d", Some("Imported from news.m3u"), None);
        source(&conn, "e", Some(catalog_fetch::WEB_ATTRIBUTION), None);
        let shown = |id: &str| get(&conn, id).unwrap().attribution;
        assert_eq!(
            shown("a").as_deref(),
            Some("Channel list by Example Org, CC0")
        );
        for id in ["b", "c", "d", "e"] {
            assert_eq!(shown(id), None, "{id}");
        }
    }

    #[test]
    fn terms_only_for_http_and_https_with_the_host_and_never_the_address() {
        let conn = db();
        source(
            &conn,
            "web",
            None,
            Some(" https://example.org/terms?lang=en "),
        );
        source(&conn, "plain", None, Some("http://example.net"));
        source(
            &conn,
            "file",
            None,
            Some("file:///C:/Windows/System32/calc.exe"),
        );
        source(&conn, "script", None, Some("javascript:alert(1)"));
        source(&conn, "none", None, None);

        let web = get(&conn, "web").unwrap();
        assert!(web.has_terms);
        assert_eq!(web.terms_host.as_deref(), Some("example.org"));
        let json = serde_json::to_string(&web).unwrap();
        assert!(
            !json.contains("/terms") && !json.contains("lang=en"),
            "{json}"
        );
        assert_eq!(
            terms_url(&conn, "web").unwrap().as_str(),
            "https://example.org/terms?lang=en"
        );
        assert_eq!(
            get(&conn, "plain").unwrap().terms_host.as_deref(),
            Some("example.net")
        );

        for id in ["file", "script", "none"] {
            let s = get(&conn, id).unwrap();
            assert!(!s.has_terms, "{id}");
            assert_eq!(s.terms_host, None, "{id}");
            let err = terms_url(&conn, id).unwrap_err();
            assert_eq!(err.message, "This source has no terms page.", "{id}");
        }
        assert_eq!(
            terms_url(&conn, "src_x").unwrap_err().code,
            crate::errors::ErrorCode::NotFound
        );
    }
}

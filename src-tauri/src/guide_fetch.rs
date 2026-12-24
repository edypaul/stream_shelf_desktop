//! Downloading web guides (specs/009-tv-guide research.md R3, R9), like `catalog_fetch`:
//! through `net::fetch` with its address rules, redirects re-checked, a time and size limit,
//! conditional requests, and logs that name the host only (FR-004, FR-020).

use std::time::{Duration, Instant};

use reqwest::header::{IF_MODIFIED_SINCE, IF_NONE_MATCH};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::catalog_fetch;
use crate::db::guides::{self, NewGuide};
use crate::errors::{AppError, ErrorCode};
use crate::guide::{self, GUIDE_DOWNLOAD_MAX, GUIDE_REFRESH_AFTER_HOURS, ParsedGuide};
use crate::models::guide::{GuideError, GuideKind, GuideOutcome};
use crate::net::Net;
use crate::net::fetch::{FetchError, FetchOptions, fetch_bounded};
use crate::scan::db_call;
use crate::state::{Db, ImportLock};

/// Longest a guide download may take (large guides are tens of MB).
pub const GUIDE_TIMEOUT: Duration = Duration::from_secs(120);

/// A refused outcome with its plain message.
pub fn refused(reason: GuideError) -> GuideOutcome {
    GuideOutcome::Refused {
        reason,
        message: reason.message().to_owned(),
    }
}

fn host(url: &Url) -> String {
    url.host_str().unwrap_or_default().to_owned()
}

/// A guide's default name: the address's host, capped to the name limit.
fn default_name(url: &Url) -> String {
    host(url).chars().take(guides::GUIDE_NAME_MAX).collect()
}

enum Fetched {
    NotModified,
    Body {
        bytes: Vec<u8>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

async fn download(
    net: &Net,
    url: &Url,
    conditional: (Option<String>, Option<String>),
    cancel: &CancellationToken,
) -> Result<Fetched, GuideError> {
    let mut opts = FetchOptions::new(GUIDE_DOWNLOAD_MAX + 1, GUIDE_TIMEOUT);
    opts.deadline = Some(tokio::time::Instant::now() + GUIDE_TIMEOUT);
    if let Some(etag) = conditional.0 {
        opts.headers.push((IF_NONE_MATCH, etag));
    }
    if let Some(lm) = conditional.1 {
        opts.headers.push((IF_MODIFIED_SINCE, lm));
    }
    let resp = match fetch_bounded(net, url, &opts, cancel).await {
        Ok(resp) => resp,
        Err(FetchError::Blocked) => return Err(GuideError::BlockedAddress),
        Err(_) => return Err(GuideError::DownloadFailed),
    };
    if resp.status == 304 {
        return Ok(Fetched::NotModified);
    }
    if !(200..300).contains(&resp.status) {
        return Err(GuideError::DownloadFailed);
    }
    if resp.truncated || resp.body.len() > GUIDE_DOWNLOAD_MAX {
        return Err(GuideError::TooLarge);
    }
    Ok(Fetched::Body {
        bytes: resp.body,
        etag: resp.etag,
        last_modified: resp.last_modified,
    })
}

/// Parse downloaded bytes off the async workers.
async fn parse(bytes: Vec<u8>) -> Result<ParsedGuide, GuideError> {
    tokio::task::spawn_blocking(move || guide::read_bytes(&bytes, chrono::Utc::now()))
        .await
        .map_err(|_| GuideError::Damaged)?
}

/// Normalize a typed address by the catalog rules. A blocked address is a refusal; a
/// malformed one is a validation error.
fn address(raw: &str, net: &Net) -> Result<Result<Url, GuideError>, AppError> {
    match catalog_fetch::normalize_address(raw, net) {
        Ok(url) => Ok(Ok(url)),
        Err(err) if err.code == ErrorCode::ImportRejected => Ok(Err(GuideError::BlockedAddress)),
        Err(err) => Err(err),
    }
}

fn log_read(kind: &str, host: &str, parsed: &ParsedGuide, matched: u32, started: Instant) {
    log::info!(
        "guide read kind={kind} host={host} channels={} programmes={} matched={matched} ms={}",
        parsed.report.guide_channels,
        parsed.report.programmes_kept,
        started.elapsed().as_millis()
    );
}

/// Add a web guide (contracts/commands.md `add_guide_from_url`).
pub async fn add_from_url(
    db: &Db,
    net: &Net,
    imports: &ImportLock,
    raw: &str,
    name: Option<String>,
) -> Result<GuideOutcome, AppError> {
    let url = match address(raw, net)? {
        Ok(url) => url,
        Err(reason) => {
            log::warn!("guide refused reason={} host=-", reason.as_str());
            return Ok(refused(reason));
        }
    };
    add_url(db, net, imports, url, name).await
}

/// Add the guide a source's playlist names (contracts/commands.md `add_guide_from_source`).
/// Nothing is fetched before this call (spec User Story 3).
pub async fn add_from_source(
    db: &Db,
    net: &Net,
    imports: &ImportLock,
    source_id: &str,
) -> Result<GuideOutcome, AppError> {
    let id = source_id.to_owned();
    let url = db_call(db, move |conn| crate::db::sources::guide_url(conn, &id)).await?;
    add_url(db, net, imports, url, None).await
}

/// Add a guide from an address already normalized (a typed one, or a playlist's).
pub async fn add_url(
    db: &Db,
    net: &Net,
    imports: &ImportLock,
    url: Url,
    name: Option<String>,
) -> Result<GuideOutcome, AppError> {
    let started = Instant::now();
    let host = host(&url);
    let _guard = imports.try_begin().ok_or_else(AppError::busy)?;
    let location = url.to_string();
    let existing = {
        let location = location.clone();
        db_call(db, move |conn| guides::find_by_location(conn, &location)).await?
    };
    if existing.is_some() {
        return Ok(refused(GuideError::AlreadyAdded));
    }
    let never = CancellationToken::new();
    let (bytes, etag, last_modified) = match download(net, &url, (None, None), &never).await {
        Ok(Fetched::Body {
            bytes,
            etag,
            last_modified,
        }) => (bytes, etag, last_modified),
        Ok(Fetched::NotModified) => return Ok(refused(GuideError::DownloadFailed)),
        Err(reason) => {
            log::warn!("guide refused reason={} host={host}", reason.as_str());
            return Ok(refused(reason));
        }
    };
    let parsed = match parse(bytes).await {
        Ok(parsed) => parsed,
        Err(reason) => {
            log::warn!("guide refused reason={} host={host}", reason.as_str());
            return Ok(refused(reason));
        }
    };
    let name = name
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| default_name(&url));
    let parsed_for_db = parsed.clone();
    let (guide, report) = db_call(db, move |conn| {
        let now = chrono::Utc::now();
        let new = NewGuide {
            name: &name,
            kind: GuideKind::Web,
            location: &location,
        };
        let id = guides::insert(conn, &new, now)?;
        let report = guides::store(conn, &id, &parsed_for_db, now)?;
        guides::set_conditional(conn, &id, etag.as_deref(), last_modified.as_deref())?;
        Ok((guides::get(conn, &id)?, report))
    })
    .await?;
    log_read("web", &host, &parsed, report.matched_channels, started);
    Ok(GuideOutcome::Read { guide, report })
}

/// Refresh one web guide (contracts/commands.md `refresh_guide`). A failure is recorded on
/// the guide and its programmes stay (FR-007).
pub async fn refresh(
    db: &Db,
    net: &Net,
    imports: &ImportLock,
    guide_id: &str,
    cancel: &CancellationToken,
) -> Result<GuideOutcome, AppError> {
    let started = Instant::now();
    let _guard = imports.try_begin().ok_or_else(AppError::busy)?;
    let id = guide_id.to_owned();
    let (kind, location, conditional) = db_call(db, move |conn| {
        let (kind, location) = guides::location(conn, &id)?;
        Ok((kind, location, guides::conditional(conn, &id)?))
    })
    .await?;
    if kind != GuideKind::Web {
        return Err(AppError::invalid(
            "This guide is a file. Use Update from file instead.",
        ));
    }
    let url = Url::parse(&location).map_err(AppError::internal)?;
    let host = host(&url);
    let outcome = match download(net, &url, conditional, cancel).await {
        Ok(Fetched::NotModified) => {
            // Unchanged on the server: what is stored is current.
            let id = guide_id.to_owned();
            let guide = db_call(db, move |conn| {
                conn.execute(
                    "UPDATE guide_sources SET last_read_at = ?2, last_error = NULL,
                         last_error_at = NULL WHERE id = ?1",
                    rusqlite::params![id, guides::stamp(chrono::Utc::now())],
                )?;
                guides::get(conn, &id)
            })
            .await?;
            log::info!("guide refresh not modified host={host}");
            return Ok(GuideOutcome::NotModified { guide });
        }
        Ok(Fetched::Body {
            bytes,
            etag,
            last_modified,
        }) => match parse(bytes).await {
            Ok(parsed) => Ok((parsed, etag, last_modified)),
            Err(reason) => Err(reason),
        },
        Err(reason) => Err(reason),
    };
    match outcome {
        Ok((parsed, etag, last_modified)) => {
            let id = guide_id.to_owned();
            let parsed_for_db = parsed.clone();
            let (guide, report) = db_call(db, move |conn| {
                let report = guides::store(conn, &id, &parsed_for_db, chrono::Utc::now())?;
                guides::set_conditional(conn, &id, etag.as_deref(), last_modified.as_deref())?;
                Ok((guides::get(conn, &id)?, report))
            })
            .await?;
            log_read("web", &host, &parsed, report.matched_channels, started);
            Ok(GuideOutcome::Read { guide, report })
        }
        Err(reason) => {
            let id = guide_id.to_owned();
            db_call(db, move |conn| {
                guides::record_error(conn, &id, reason, chrono::Utc::now())
            })
            .await?;
            log::warn!("guide refused reason={} host={host}", reason.as_str());
            Ok(refused(reason))
        }
    }
}

/// Refresh every turned-on web guide last read more than 12 hours ago, one at a time, at the
/// start of a check after the catalogs (research.md R9). Returns (refreshed, failed).
pub async fn refresh_due(
    db: &Db,
    net: &Net,
    imports: &ImportLock,
    cancel: &CancellationToken,
    on_start: impl FnOnce(),
) -> (u32, u32) {
    let cutoff =
        guides::stamp(chrono::Utc::now() - chrono::Duration::hours(GUIDE_REFRESH_AFTER_HOURS));
    let due = db_call(db, move |conn| {
        let mut stmt = conn.prepare(
            "SELECT id FROM guide_sources
             WHERE kind = 'web' AND enabled = 1
               AND (last_read_at IS NULL OR last_read_at < ?1)
             ORDER BY added_at, id",
        )?;
        let ids = stmt
            .query_map([cutoff], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(ids)
    })
    .await;
    let due = match due {
        Ok(ids) => ids,
        Err(err) => {
            log::error!("listing guides to refresh failed: {}", err.message);
            return (0, 0);
        }
    };
    if due.is_empty() {
        return (0, 0);
    }
    on_start();
    let (mut refreshed, mut failed) = (0, 0);
    for id in due {
        if cancel.is_cancelled() {
            break;
        }
        match refresh(db, net, imports, &id, cancel).await {
            Ok(GuideOutcome::Refused { .. }) | Err(_) => failed += 1,
            Ok(_) => refreshed += 1,
        }
    }
    (refreshed, failed)
}

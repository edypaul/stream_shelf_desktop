//! Web catalogs (FR-030..FR-035, research.md R7): add by address, refresh with a
//! conditional GET, import through the Phase 2 pipeline. Tauri-free.
//!
//! The full address is stored in `sources.location` and used only for requests. The
//! webview sees host + path; logs see the host only.

use std::time::Duration;

use reqwest::header::{IF_MODIFIED_SINCE, IF_NONE_MATCH};
use rusqlite::{OptionalExtension, params};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::db::channels::{self, Origin, Target};
use crate::db::sources;
use crate::discovery::{self, MAX_FILE_BYTES, ParsedCatalog, stream_url};
use crate::errors::AppError;
use crate::models::health::HealthReason;
use crate::models::import::{ImportRejectReason, ImportReport};
use crate::models::settings::Settings;
use crate::models::source::{
    BusyReason, ImportOutcome, RefreshErrorReason, RefreshOutcome, SourceFormat,
};
use crate::net::Net;
use crate::net::address::{self, AddressError};
use crate::net::fetch::{FetchError, FetchOptions, fetch_bounded};
use crate::scan::db_call;
use crate::state::{Db, ImportLock};
use crate::validation::classify;

/// Total time allowed for one catalog download (research.md R7).
pub const CATALOG_TIMEOUT: Duration = Duration::from_secs(60);

/// Attribution of web sources (constitution Principle I).
pub const WEB_ATTRIBUTION: &str = "User-provided";

/// `host[:port]/path`: what the UI shows for a web catalog (data-model.md
/// `Source.catalogDisplay`). Never the query, fragment or credentials.
pub fn catalog_display(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{host}:{port}{}", url.path()),
        None => format!("{host}{}", url.path()),
    }
}

/// The last non-empty path segment, or the host: the "file name" of a web catalog.
pub fn report_name(url: &Url) -> String {
    url.path_segments()
        .and_then(|mut s| s.rfind(|seg| !seg.is_empty()))
        .map(str::to_owned)
        .unwrap_or_else(|| url.host_str().unwrap_or("catalog").to_owned())
}

fn default_name_stem(url: &Url) -> String {
    let name = report_name(url);
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_owned(),
        _ => name,
    }
}

fn host(url: &Url) -> String {
    url.host_str().unwrap_or_default().to_owned()
}

/// Validate a catalog address (stream address rules plus address safety) and normalize
/// it: WHATWG serialization without the fragment.
pub fn normalize_address(raw: &str, net: &Net) -> Result<Url, AppError> {
    let raw = raw.trim();
    if raw.chars().count() > stream_url::MAX_URL_CHARS {
        return Err(AppError::invalid(
            "This address is too long. Addresses can have up to 2,048 characters.",
        ));
    }
    let mut url = Url::parse(raw).map_err(|_| {
        AppError::invalid("Enter a full web address starting with http:// or https://.")
    })?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err(AppError::invalid(
            "Enter a full web address starting with http:// or https://.",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError::invalid(
            "Addresses with a user name or password can't be used.",
        ));
    }
    url.set_fragment(None);
    match address::check_url(&url, net.policy()) {
        Ok(()) => Ok(url),
        Err(AddressError::Invalid) => Err(AppError::invalid(
            "Enter a full web address starting with http:// or https://.",
        )),
        Err(AddressError::Blocked) => Err(AppError::import_rejected(
            ImportRejectReason::BlockedAddress,
        )),
    }
}

/// What a download produced.
enum Download {
    NotModified,
    Changed {
        parsed: ParsedCatalog,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

/// Why a download produced nothing.
enum DownloadError {
    Rejected(ImportRejectReason),
    Network(HealthReason),
    Cancelled,
}

impl DownloadError {
    fn reason(&self) -> Option<RefreshErrorReason> {
        match self {
            Self::Rejected(r) => Some(RefreshErrorReason::Import(*r)),
            Self::Network(r) => Some(RefreshErrorReason::Health(*r)),
            Self::Cancelled => None,
        }
    }

    fn into_app_error(self, host: &str) -> AppError {
        match self {
            Self::Rejected(r) => AppError::import_rejected(r),
            Self::Network(r) => AppError::import_rejected_with(
                ImportRejectReason::DownloadFailed,
                format!(
                    "Couldn't download the catalog from {host}: {}.",
                    r.user_text()
                ),
            ),
            Self::Cancelled => AppError::internal("catalog download cancelled"),
        }
    }
}

async fn download(
    net: &Net,
    url: &Url,
    conditional: (Option<String>, Option<String>),
    cancel: &CancellationToken,
) -> Result<Download, DownloadError> {
    let cap = usize::try_from(MAX_FILE_BYTES).unwrap_or(usize::MAX);
    let mut opts = FetchOptions::new(cap + 1, CATALOG_TIMEOUT);
    opts.deadline = Some(tokio::time::Instant::now() + CATALOG_TIMEOUT);
    if let Some(etag) = conditional.0 {
        opts.headers.push((IF_NONE_MATCH, etag));
    }
    if let Some(lm) = conditional.1 {
        opts.headers.push((IF_MODIFIED_SINCE, lm));
    }
    let resp = match fetch_bounded(net, url, &opts, cancel).await {
        Ok(resp) => resp,
        Err(FetchError::Cancelled) => return Err(DownloadError::Cancelled),
        Err(FetchError::Blocked) => {
            return Err(DownloadError::Rejected(ImportRejectReason::BlockedAddress));
        }
        Err(err) => {
            return Err(DownloadError::Network(
                classify::from_fetch_error(err).unwrap_or(HealthReason::ConnectionFailed),
            ));
        }
    };
    if resp.status == 304 {
        return Ok(Download::NotModified);
    }
    if !(200..300).contains(&resp.status) {
        return Err(DownloadError::Network(classify::from_status(resp.status)));
    }
    if resp.truncated || resp.body.len() > cap {
        return Err(DownloadError::Rejected(ImportRejectReason::FileTooLarge));
    }
    let (etag, last_modified) = (resp.etag, resp.last_modified);
    let body = resp.body;
    let parsed = tokio::task::spawn_blocking(move || discovery::parse_catalog(&body))
        .await
        .map_err(|_| DownloadError::Rejected(ImportRejectReason::ReadFailed))?
        .map_err(DownloadError::Rejected)?;
    Ok(Download::Changed {
        parsed,
        etag,
        last_modified,
    })
}

fn web_origin(url: &Url) -> Origin {
    Origin {
        report_name: report_name(url),
        location: url.to_string(),
        // data-model.md Channel.sourceUrl (web sources) = Source.catalogDisplay.
        channel_source_url: catalog_display(url),
        attribution: WEB_ATTRIBUTION.to_owned(),
        format: SourceFormat::M3u,
    }
}

fn log_report(action: &str, host: &str, report: &ImportReport) {
    log::info!(
        "catalog {action} (host={host}): entries={} added={} updated={} unchanged={} removed={} combined={} skipped={}",
        report.total_entries,
        report.added,
        report.updated,
        report.unchanged,
        report.removed,
        report.duplicates_combined,
        report.skipped_total(),
    );
}

/// Add a web catalog (contracts/commands.md `add_source_from_url`).
pub async fn add_from_url(
    db: &Db,
    net: &Net,
    imports: &ImportLock,
    raw: &str,
    display_name: Option<String>,
) -> Result<ImportOutcome, AppError> {
    let display_name = match display_name {
        Some(name) if !name.trim().is_empty() => Some(sources::validate_display_name(&name)?),
        _ => None,
    };
    let url = normalize_address(raw, net)?;
    let host = host(&url);
    let _guard = imports.try_begin().ok_or_else(AppError::busy)?;
    let location = url.to_string();
    if db_call(db, move |conn| {
        sources::web_location_exists(conn, &location)
    })
    .await?
    {
        return Err(AppError::import_rejected(ImportRejectReason::AlreadyAdded));
    }

    let never = CancellationToken::new();
    let (parsed, etag, last_modified) = match download(net, &url, (None, None), &never).await {
        Ok(Download::Changed {
            parsed,
            etag,
            last_modified,
        }) => (parsed, etag, last_modified),
        Ok(Download::NotModified) => {
            return Err(DownloadError::Network(HealthReason::HttpError).into_app_error(&host));
        }
        Err(err) => {
            log::warn!("catalog add failed (host={host}): {:?}", err.reason());
            return Err(err.into_app_error(&host));
        }
    };

    let origin = web_origin(&url);
    let stem = default_name_stem(&url);
    let fallback = host.clone();
    let (source, report) = db_call(db, move |conn| {
        let name = match display_name {
            Some(name) => name,
            None if stem.trim().is_empty() => sources::unique_default_name(conn, &fallback)?,
            None => sources::unique_default_name(conn, &stem)?,
        };
        // The import guard is held, so no other add can take this address meanwhile.
        let (id, report) = channels::apply_import_from(
            conn,
            Target::New {
                display_name: &name,
            },
            &origin,
            &parsed,
        )?;
        conn.execute(
            "UPDATE sources SET catalog_etag = ?2, catalog_last_modified = ?3,
                 last_refresh_at = ?4, last_refresh_error = NULL, last_refresh_error_at = NULL
             WHERE id = ?1",
            params![id, etag, last_modified, crate::db::now()],
        )?;
        Ok((sources::get(conn, &id)?, report))
    })
    .await?;
    log_report("added", &host, &report);
    Ok(ImportOutcome::Imported { source, report })
}

/// The stored request data of a web source.
fn load_web(
    conn: &rusqlite::Connection,
    id: &str,
) -> Result<(String, Option<String>, Option<String>), AppError> {
    let row: Option<(String, String, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT format, location, catalog_etag, catalog_last_modified
             FROM sources WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((format, location, etag, lm)) = row else {
        return Err(AppError::not_found("source"));
    };
    if SourceFormat::parse(&format) != SourceFormat::M3u {
        return Err(AppError::invalid(
            "This source is a playlist file. Use Update from file instead.",
        ));
    }
    Ok((location, etag, lm))
}

async fn record_failure(db: &Db, id: &str, reason: RefreshErrorReason) {
    let id = id.to_owned();
    let result = db_call(db, move |conn| {
        conn.execute(
            "UPDATE sources SET last_refresh_error = ?2, last_refresh_error_at = ?3 WHERE id = ?1",
            params![id, reason.as_db(), crate::db::now()],
        )?;
        Ok(())
    })
    .await;
    if let Err(err) = result {
        log::error!("recording a refresh failure failed: {}", err.message);
    }
}

/// Refresh one web catalog now (contracts/commands.md `refresh_source`). A failure is
/// recorded on the source and its channels are left untouched (FR-034).
pub async fn refresh_source(
    db: &Db,
    net: &Net,
    imports: &ImportLock,
    source_id: &str,
    cancel: &CancellationToken,
) -> Result<RefreshOutcome, AppError> {
    let id = source_id.to_owned();
    let (location, etag, lm) = db_call(db, move |conn| load_web(conn, &id)).await?;
    let url = Url::parse(&location)
        .map_err(|_| AppError::import_rejected(ImportRejectReason::DownloadFailed))?;
    let host = host(&url);
    let Some(_guard) = imports.try_begin() else {
        record_failure(db, source_id, RefreshErrorReason::Busy(BusyReason::Busy)).await;
        log::info!("catalog refresh skipped (host={host}): another import is running");
        return Err(AppError::busy());
    };
    if let Err(AddressError::Blocked) = address::check_url(&url, net.policy()) {
        let err = DownloadError::Rejected(ImportRejectReason::BlockedAddress);
        record_failure(db, source_id, err.reason().expect("not cancelled")).await;
        return Err(err.into_app_error(&host));
    }

    match download(net, &url, (etag, lm), cancel).await {
        Ok(Download::NotModified) => {
            let id = source_id.to_owned();
            let source = db_call(db, move |conn| {
                conn.execute(
                    "UPDATE sources SET last_refresh_at = ?2, last_refresh_error = NULL,
                         last_refresh_error_at = NULL WHERE id = ?1",
                    params![id, crate::db::now()],
                )?;
                sources::get(conn, &id)
            })
            .await?;
            log::info!("catalog refresh (host={host}): not modified");
            Ok(RefreshOutcome::NotModified { source })
        }
        Ok(Download::Changed {
            parsed,
            etag,
            last_modified,
        }) => {
            let id = source_id.to_owned();
            let origin = web_origin(&url);
            let (source, report) = db_call(db, move |conn| {
                let (_, report) = channels::apply_import_from(
                    conn,
                    Target::Existing { source_id: &id },
                    &origin,
                    &parsed,
                )?;
                conn.execute(
                    "UPDATE sources SET catalog_etag = ?2, catalog_last_modified = ?3,
                         last_refresh_at = ?4, last_refresh_error = NULL,
                         last_refresh_error_at = NULL
                     WHERE id = ?1",
                    params![id, etag, last_modified, crate::db::now()],
                )?;
                Ok((sources::get(conn, &id)?, report))
            })
            .await?;
            log_report("refreshed", &host, &report);
            Ok(RefreshOutcome::Updated { source, report })
        }
        Err(err) => {
            if let Some(reason) = err.reason() {
                record_failure(db, source_id, reason).await;
                log::warn!("catalog refresh failed (host={host}): {}", reason.as_db());
            }
            Err(err.into_app_error(&host))
        }
    }
}

/// Refresh every enabled web catalog due per data-model.md "Due for refresh", one at a
/// time, before a scan selects channels. Returns (refreshed, failed). `on_start` is
/// called once if any catalog is due.
pub async fn refresh_due(
    db: &Db,
    net: &Net,
    imports: &ImportLock,
    settings: &Settings,
    cancel: &CancellationToken,
    on_start: impl FnOnce(),
) -> (u32, u32) {
    let cutoff = (chrono::Utc::now()
        - chrono::Duration::hours(i64::from(settings.cache_ttl_hours)))
    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let due = db_call(db, move |conn| {
        let mut stmt = conn.prepare(
            "SELECT id FROM sources
             WHERE format = 'm3u' AND enabled = 1
               AND (last_refresh_at IS NULL OR last_refresh_at < ?1)
             ORDER BY created_at, id",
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
            log::error!("listing catalogs to refresh failed: {}", err.message);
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
        match refresh_source(db, net, imports, &id, cancel).await {
            Ok(_) => refreshed += 1,
            Err(_) if cancel.is_cancelled() => break,
            Err(_) => failed += 1,
        }
    }
    (refreshed, failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_is_host_and_path_only() {
        let url = Url::parse("https://cdn.example.com:8443/lists/news.m3u?token=secret#x").unwrap();
        assert_eq!(catalog_display(&url), "cdn.example.com:8443/lists/news.m3u");
        assert_eq!(report_name(&url), "news.m3u");
        assert_eq!(default_name_stem(&url), "news");
        let bare = Url::parse("https://example.com/").unwrap();
        assert_eq!(report_name(&bare), "example.com");
        assert_eq!(catalog_display(&bare), "example.com/");
        let dir = Url::parse("https://example.com/lists/").unwrap();
        assert_eq!(report_name(&dir), "lists");
    }

    #[test]
    fn addresses_are_validated_and_normalized() {
        let net = Net::strict().unwrap();
        let url = normalize_address(" HTTPS://Example.COM/a.m3u?x=1#frag ", &net).unwrap();
        assert_eq!(url.as_str(), "https://example.com/a.m3u?x=1");
        for raw in [
            "example.com/a.m3u",
            "ftp://example.com/a.m3u",
            "https://u:p@example.com/a.m3u",
        ] {
            let err = normalize_address(raw, &net).unwrap_err();
            assert_eq!(err.code, crate::errors::ErrorCode::Validation, "{raw}");
        }
        for raw in ["http://localhost/x.m3u", "http://192.168.1.10/x.m3u"] {
            let err = normalize_address(raw, &net).unwrap_err();
            assert_eq!(
                err.reject_reason,
                Some(ImportRejectReason::BlockedAddress),
                "{raw}"
            );
        }
    }
}

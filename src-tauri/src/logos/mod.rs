//! Opt-in channel logos (research.md R6–R8): safe downloads and a size-limited disk cache.
//! The `logo` URI scheme handler in `lib.rs` is the only Tauri-facing part; this module
//! has no Tauri types (constitution Principle V).

pub mod cache;
pub mod fetch;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use rusqlite::OptionalExtension;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::db::settings;
use crate::errors::AppError;
use crate::net::Net;
use crate::state::Db;
use cache::Plan;
use fetch::LogoFormat;

/// Most logo downloads at once, across all hosts (research.md R7).
pub const MAX_DOWNLOADS: usize = 4;
/// Folder name of the cache inside the app cache directory.
pub const CACHE_FOLDER: &str = "logos";

/// A response to `GET http://logo.localhost/<channel_id>` (contracts/commands.md "Logo
/// protocol"), turned into an HTTP response by the scheme handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogoResponse {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl LogoResponse {
    fn image(bytes: Vec<u8>, format: LogoFormat) -> Self {
        Self {
            status: 200,
            headers: vec![
                ("Content-Type", format.content_type().to_owned()),
                ("X-Content-Type-Options", "nosniff".to_owned()),
                ("Cache-Control", "private, max-age=604800".to_owned()),
            ],
            body: bytes,
        }
    }

    fn empty(status: u16) -> Self {
        let mut headers = vec![
            ("X-Content-Type-Options", "nosniff".to_owned()),
            // Not cached, so turning logos on later asks again.
            ("Cache-Control", "no-store".to_owned()),
        ];
        if status == 405 {
            headers.push(("Allow", "GET".to_owned()));
        }
        Self {
            status,
            headers,
            body: Vec::new(),
        }
    }

    /// `404` with no body.
    pub fn not_found() -> Self {
        Self::empty(404)
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Serves logos from the cache, downloading them when needed, only while Show channel
/// logos is on.
pub struct LogoService {
    db: Db,
    net: Option<Arc<Net>>,
    dir: PathBuf,
    downloads: Semaphore,
    /// Replaced (and the old one cancelled) each time the cache is cleared.
    cancel: Mutex<CancellationToken>,
    /// One request per logo address at a time, so shared logos download once.
    busy: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

fn io_error(err: std::io::Error) -> AppError {
    AppError::internal(format!("logo cache: {}", err.kind()))
}

impl LogoService {
    pub fn new(db: Db, net: Option<Arc<Net>>, dir: PathBuf) -> Self {
        Self {
            db,
            net,
            dir,
            downloads: Semaphore::new(MAX_DOWNLOADS),
            cancel: Mutex::new(CancellationToken::new()),
            busy: Mutex::new(HashMap::new()),
        }
    }

    /// The cache folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn token(&self) -> CancellationToken {
        self.cancel
            .lock()
            .map(|t| t.clone())
            .unwrap_or_else(|_| CancellationToken::new())
    }

    /// Answer one logo request. Only `GET /<channel_id>` is served.
    pub async fn respond(&self, method: &str, path: &str) -> LogoResponse {
        if !method.eq_ignore_ascii_case("GET") {
            return LogoResponse::empty(405);
        }
        let id = path.trim_start_matches('/');
        let id = id.split(['?', '#']).next().unwrap_or_default();
        let valid = !id.is_empty()
            && id.len() <= 128
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !valid {
            return LogoResponse::empty(404);
        }
        match self.serve(id).await {
            Some((bytes, format)) => LogoResponse::image(bytes, format),
            None => LogoResponse::empty(404),
        }
    }

    /// The logo of a channel, or `None` (setting off, no logo, failure remembered,
    /// refused, cancelled).
    pub async fn serve(&self, channel_id: &str) -> Option<(Vec<u8>, LogoFormat)> {
        let token = self.token();
        // Off: answered without looking anything else up (SC-008).
        let logo_url = self
            .db
            .with(|conn| {
                if !settings::load(conn)?.show_channel_logos {
                    return Ok(None);
                }
                Ok(conn
                    .query_row(
                        "SELECT logo_url FROM channels WHERE id = ?1",
                        [channel_id],
                        |r| r.get::<_, Option<String>>(0),
                    )
                    .optional()?
                    .flatten())
            })
            .ok()
            .flatten()?;
        let url = Url::parse(&logo_url).ok()?;
        let hash = cache::url_hash(&url);

        let lock = {
            let mut busy = self.busy.lock().ok()?;
            Arc::clone(busy.entry(hash.clone()).or_default())
        };
        let result = {
            let _one = lock.lock().await;
            self.serve_hash(&url, &hash, &token).await
        };
        drop(lock);
        if let Ok(mut busy) = self.busy.lock() {
            busy.retain(|_, m| Arc::strong_count(m) > 1);
        }
        result
    }

    async fn serve_hash(
        &self,
        url: &Url,
        hash: &str,
        token: &CancellationToken,
    ) -> Option<(Vec<u8>, LogoFormat)> {
        let now = Utc::now();
        let entry = self.db.with(|conn| Ok(cache::get(conn, hash)?)).ok()?;
        let stale = match cache::plan(entry.as_ref(), now) {
            Plan::Refuse => return None,
            Plan::Serve(format) | Plan::ServeStale(format) => {
                if let Some(bytes) = cache::read(&self.dir, hash) {
                    let _ = self.db.with(|conn| Ok(cache::touch(conn, hash, now)?));
                    return Some((bytes, format));
                }
                None // the file is gone: download again
            }
            Plan::Fetch { stale } => stale,
        };

        let net = self.net.as_ref()?;
        let _permit = tokio::select! {
            biased;
            () = token.cancelled() => return None,
            permit = self.downloads.acquire() => permit.ok()?,
        };
        match fetch::fetch(net, url, token).await {
            Ok((bytes, format)) => {
                let stored = self.db.with(|conn| {
                    // Cleared while downloading: keep nothing (FR-020c).
                    if token.is_cancelled() {
                        return Ok(false);
                    }
                    cache::store(conn, &self.dir, hash, &bytes, format, Utc::now())
                        .map_err(io_error)?;
                    cache::evict(conn, &self.dir)?;
                    Ok(true)
                });
                match stored {
                    Ok(true) => Some((bytes, format)),
                    _ => None,
                }
            }
            Err(refusal) if refusal.is_cancelled() => None,
            Err(_) => {
                let _ = self.db.with(|conn| {
                    if !token.is_cancelled() {
                        cache::remember_failure(conn, hash, Utc::now())?;
                    }
                    Ok(())
                });
                let format = stale?;
                cache::read(&self.dir, hash).map(|bytes| (bytes, format))
            }
        }
    }

    /// Cancel downloads in flight; later requests start afresh.
    pub fn cancel_downloads(&self) {
        if let Ok(mut token) = self.cancel.lock() {
            std::mem::replace(&mut *token, CancellationToken::new()).cancel();
        }
    }

    /// Cancel downloads in flight and delete every cached logo and row (FR-020c).
    pub fn clear(&self) -> Result<(), AppError> {
        self.cancel_downloads();
        self.db
            .with(|conn| cache::clear(conn, &self.dir).map_err(io_error))?;
        log::info!("logo cache cleared");
        Ok(())
    }
}

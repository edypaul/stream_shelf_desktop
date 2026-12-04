//! Bounded GET (research.md R1–R3): host gate per request, manual redirects re-checked on
//! every hop, a size cap, a timeout, an optional overall deadline, and cancellation.

use std::error::Error as _;
use std::time::Duration;

use reqwest::header::{CONTENT_TYPE, ETAG, HeaderName, LAST_MODIFIED, LOCATION};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::Net;
use super::address::{self, AddressError};
use super::resolver::ResolveError;

/// Most redirects followed (FR-002 stage 3).
pub const MAX_REDIRECTS: usize = 5;

/// Why a fetch produced no response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchError {
    InvalidAddress,
    Blocked,
    Dns,
    Connect,
    Timeout,
    TooManyRedirects,
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct FetchOptions {
    /// Most body bytes read; the rest is never downloaded.
    pub max_bytes: usize,
    /// Per-request timeout, from connecting to the end of the body.
    pub timeout: Duration,
    /// Overall end time, including host-gate waits and redirects.
    pub deadline: Option<Instant>,
    /// Stop reading early once this returns `true` for the bytes so far.
    pub stop_when: Option<fn(&[u8]) -> bool>,
    /// Extra request headers (conditional GET for catalogs).
    pub headers: Vec<(HeaderName, String)>,
}

impl FetchOptions {
    pub fn new(max_bytes: usize, timeout: Duration) -> Self {
        Self {
            max_bytes,
            timeout,
            deadline: None,
            stop_when: None,
            headers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FetchResponse {
    pub status: u16,
    /// The URL that answered, after redirects. Never logged or shown.
    pub final_url: Url,
    /// Empty unless the status is 2xx.
    pub body: Vec<u8>,
    /// The cap was reached before the end of the body.
    pub truncated: bool,
    pub first_byte_at: Option<Instant>,
    pub content_type: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

fn map_error(err: &reqwest::Error) -> FetchError {
    if err.is_timeout() {
        return FetchError::Timeout;
    }
    let mut source: Option<&(dyn std::error::Error + 'static)> = err.source();
    while let Some(s) = source {
        if let Some(r) = s.downcast_ref::<ResolveError>() {
            return match r {
                ResolveError::NotFound => FetchError::Dns,
                ResolveError::Blocked => FetchError::Blocked,
            };
        }
        if let Some(io) = s.downcast_ref::<std::io::Error>()
            && io.kind() == std::io::ErrorKind::TimedOut
        {
            return FetchError::Timeout;
        }
        source = s.source();
    }
    FetchError::Connect
}

fn header(resp: &reqwest::Response, name: HeaderName) -> Option<String> {
    resp.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

async fn fetch_inner(
    net: &Net,
    url: &Url,
    opts: &FetchOptions,
) -> Result<FetchResponse, FetchError> {
    let mut current = url.clone();
    let mut redirects = 0usize;
    loop {
        address::check_url(&current, &net.policy).map_err(|e| match e {
            AddressError::Invalid => FetchError::InvalidAddress,
            AddressError::Blocked => FetchError::Blocked,
        })?;
        let host = current.host_str().unwrap_or_default().to_owned();
        let _permit = net.gates.acquire(&host).await;

        let mut timeout = opts.timeout;
        if let Some(deadline) = opts.deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(FetchError::Timeout);
            }
            timeout = timeout.min(left);
        }
        let mut request = net.client.get(current.clone()).timeout(timeout);
        for (name, value) in &opts.headers {
            request = request.header(name, value);
        }
        let mut resp = request.send().await.map_err(|e| map_error(&e))?;
        let status = resp.status();

        if status.is_redirection()
            && let Some(location) = header(&resp, LOCATION)
        {
            redirects += 1;
            if redirects > MAX_REDIRECTS {
                return Err(FetchError::TooManyRedirects);
            }
            current = current
                .join(&location)
                .map_err(|_| FetchError::InvalidAddress)?;
            continue;
        }

        let mut out = FetchResponse {
            status: status.as_u16(),
            final_url: current,
            body: Vec::new(),
            truncated: false,
            first_byte_at: None,
            content_type: header(&resp, CONTENT_TYPE),
            etag: header(&resp, ETAG),
            last_modified: header(&resp, LAST_MODIFIED),
        };
        if !status.is_success() {
            return Ok(out);
        }
        while let Some(chunk) = resp.chunk().await.map_err(|e| map_error(&e))? {
            if chunk.is_empty() {
                continue;
            }
            out.first_byte_at.get_or_insert_with(Instant::now);
            let room = opts.max_bytes - out.body.len();
            if chunk.len() >= room {
                out.body.extend_from_slice(&chunk[..room]);
                out.truncated = true;
                break;
            }
            out.body.extend_from_slice(&chunk);
            if opts.stop_when.is_some_and(|stop| stop(&out.body)) {
                break;
            }
        }
        return Ok(out);
    }
}

/// GET `url` under `net`'s policy and host gates. Returns the status and at most
/// `opts.max_bytes` of a 2xx body. Cancelling `cancel` drops the request at once.
pub async fn fetch_bounded(
    net: &Net,
    url: &Url,
    opts: &FetchOptions,
    cancel: &CancellationToken,
) -> Result<FetchResponse, FetchError> {
    let work = async {
        match opts.deadline {
            Some(deadline) => tokio::time::timeout_at(deadline, fetch_inner(net, url, opts))
                .await
                .unwrap_or(Err(FetchError::Timeout)),
            None => fetch_inner(net, url, opts).await,
        }
    };
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(FetchError::Cancelled),
        result = work => result,
    }
}

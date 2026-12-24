//! Bounded GET (research.md R1–R3): host gate per request, manual redirects re-checked on
//! every hop, a size cap, a timeout, an optional overall deadline, and cancellation.

use std::error::Error as _;
use std::time::Duration;

use reqwest::header::{
    ACCEPT_RANGES, CONTENT_RANGE, CONTENT_TYPE, ETAG, HeaderName, LAST_MODIFIED, LOCATION,
};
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
    /// 010 research.md R8: when reading the body runs into the time limit and this returns
    /// `true` for the bytes so far, they are returned (`truncated`) instead of a timeout. A
    /// check reading on for a transport stream's program table uses it, so the extra reading
    /// never turns a pass into a failure (FR-012).
    pub keep_on_timeout: Option<fn(&[u8]) -> bool>,
    /// Extra request headers (conditional GET for catalogs, `Range` for playback).
    pub headers: Vec<(HeaderName, String)>,
    /// Skip the per-host gates. Only playback sets this: one viewer is not an automated
    /// check, and scans must never delay playback (005 research.md R6). Address rules,
    /// redirects, the timeout and the size cap still apply.
    pub ungated: bool,
}

impl FetchOptions {
    pub fn new(max_bytes: usize, timeout: Duration) -> Self {
        Self {
            max_bytes,
            timeout,
            deadline: None,
            stop_when: None,
            keep_on_timeout: None,
            headers: Vec::new(),
            ungated: false,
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
    /// `Content-Length` of the answer, when the server sends one.
    pub content_length: Option<u64>,
    /// `Content-Range` of a `206` answer.
    pub content_range: Option<String>,
    /// `Accept-Ranges` (for example `bytes`).
    pub accept_ranges: Option<String>,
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
        let _permit = if opts.ungated {
            None
        } else {
            Some(net.gates.acquire(&host).await)
        };

        let mut timeout = opts.timeout;
        if let Some(deadline) = opts.deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(FetchError::Timeout);
            }
            timeout = timeout.min(left);
        }
        // Reading ends quietly a little before the request's own timeout (see
        // `keep_on_timeout`); the outer deadline is never earlier than the request's end.
        let soft_end = Instant::now() + timeout.mul_f32(0.9);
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
            content_length: resp.content_length(),
            content_range: header(&resp, CONTENT_RANGE),
            accept_ranges: header(&resp, ACCEPT_RANGES),
        };
        if !status.is_success() {
            return Ok(out);
        }
        let mut soft = opts.keep_on_timeout;
        loop {
            let read = match soft {
                Some(keep) => match tokio::time::timeout_at(soft_end, resp.chunk()).await {
                    Ok(read) => read,
                    Err(_) if keep(&out.body) => {
                        out.truncated = true;
                        break;
                    }
                    Err(_) => {
                        soft = None;
                        resp.chunk().await
                    }
                },
                None => resp.chunk().await,
            };
            let Some(chunk) = read.map_err(|e| map_error(&e))? else {
                break;
            };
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

/// 010 research.md R3: limits of a live (endless) connection.
#[derive(Debug, Clone)]
pub struct LiveOptions {
    /// For connecting and the headers (per redirect hop), and for the first body bytes: the
    /// Network timeout setting.
    pub timeout: Duration,
    /// Longest gap between chunks once bytes flow; longer is a stall.
    pub idle_limit: Duration,
}

/// Why a live read ended without a chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveError {
    /// No bytes for [`LiveOptions::idle_limit`] after the stream started.
    Stalled,
    /// The first bytes never came, or the connection failed.
    Fetch(FetchError),
    Cancelled,
}

/// An open live connection (010 research.md R3): no limit on total length or duration.
pub struct LiveResponse {
    pub status: u16,
    /// The URL that answered, after redirects. Never logged or shown.
    pub final_url: Url,
    pub content_type: Option<String>,
    /// `Content-Length`, when sent (a progressive file is detected from the same answer).
    pub content_length: Option<u64>,
    /// `Accept-Ranges` (for example `bytes`).
    pub accept_ranges: Option<String>,
    pub reader: LiveReader,
}

/// Reads the body of a [`LiveResponse`] chunk by chunk. Dropping it closes the connection.
pub struct LiveReader {
    response: Option<reqwest::Response>,
    options: LiveOptions,
    cancel: CancellationToken,
    started: bool,
}

impl LiveReader {
    /// The next chunk, `Ok(None)` at the end of the stream. The first chunk may take up to
    /// the timeout; later ones up to the idle limit. Cancelling closes the connection.
    pub async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, LiveError> {
        let Some(response) = self.response.as_mut() else {
            return Ok(None);
        };
        let (limit, on_timeout) = if self.started {
            (self.options.idle_limit, LiveError::Stalled)
        } else {
            (self.options.timeout, LiveError::Fetch(FetchError::Timeout))
        };
        let result = tokio::select! {
            biased;
            () = self.cancel.cancelled() => Err(LiveError::Cancelled),
            read = tokio::time::timeout(limit, response.chunk()) => match read {
                Err(_) => Err(on_timeout),
                Ok(Err(e)) => Err(LiveError::Fetch(map_error(&e))),
                Ok(Ok(chunk)) => Ok(chunk.map(|c| c.to_vec())),
            },
        };
        match &result {
            Ok(Some(_)) => self.started = true,
            // Any end closes the connection at once (SC-004).
            _ => self.response = None,
        }
        result
    }
}

/// Opens `url` for live playback (010 research.md R3): the address checks of
/// [`fetch_bounded`] before every request and after every redirect, at most
/// [`MAX_REDIRECTS`], ungated like all playback, no total timeout.
pub async fn open_live(
    net: &Net,
    url: &Url,
    options: &LiveOptions,
    cancel: &CancellationToken,
) -> Result<LiveResponse, FetchError> {
    let work = async {
        let mut current = url.clone();
        let mut redirects = 0usize;
        loop {
            address::check_url(&current, &net.policy).map_err(|e| match e {
                AddressError::Invalid => FetchError::InvalidAddress,
                AddressError::Blocked => FetchError::Blocked,
            })?;
            // No per-request timeout: it would cover the endless body. Connecting and the
            // headers are limited here instead.
            let send = net.client.get(current.clone()).send();
            let resp = tokio::time::timeout(options.timeout, send)
                .await
                .map_err(|_| FetchError::Timeout)?
                .map_err(|e| map_error(&e))?;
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
            return Ok(LiveResponse {
                status: status.as_u16(),
                content_type: header(&resp, CONTENT_TYPE),
                content_length: resp.content_length(),
                accept_ranges: header(&resp, ACCEPT_RANGES),
                final_url: current,
                reader: LiveReader {
                    response: Some(resp),
                    options: options.clone(),
                    cancel: cancel.clone(),
                    started: false,
                },
            });
        }
    };
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(FetchError::Cancelled),
        result = work => result,
    }
}

// 005 T006: the ungated fetch used by playback (research.md R3, R6).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::net::IpAddr;

    use wiremock::matchers::{header as has_header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::net::NetPolicy;
    use crate::net::host_gate::HostGates;

    fn test_net() -> Net {
        let local: IpAddr = "127.0.0.1".parse().unwrap();
        let mut map = HashMap::new();
        map.insert("a.test".to_owned(), local);
        map.insert("private.test".to_owned(), "10.0.0.5".parse().unwrap());
        // One request per host at a time, so a held permit blocks gated fetches.
        Net::new(NetPolicy::for_tests(map), HostGates::new(1, Duration::ZERO)).unwrap()
    }

    fn url(server: &MockServer, host: &str, p: &str) -> Url {
        Url::parse(&format!("http://{host}:{}{p}", server.address().port())).unwrap()
    }

    fn ungated() -> FetchOptions {
        FetchOptions {
            ungated: true,
            ..FetchOptions::new(1024, Duration::from_secs(5))
        }
    }

    async fn ok(server: &MockServer, p: &str) {
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"ok".to_vec()))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn ungated_fetch_does_not_wait_for_a_held_host_permit() {
        let server = MockServer::start().await;
        ok(&server, "/seg.ts").await;
        let net = test_net();
        let target = url(&server, "a.test", "/seg.ts");
        let _held = net.gates().acquire("a.test").await;
        let cancel = CancellationToken::new();

        let gated = FetchOptions::new(1024, Duration::from_secs(5));
        let waited = tokio::time::timeout(
            Duration::from_millis(300),
            fetch_bounded(&net, &target, &gated, &cancel),
        )
        .await;
        assert!(waited.is_err(), "a gated fetch waits for the held permit");

        let resp = tokio::time::timeout(
            Duration::from_secs(2),
            fetch_bounded(&net, &target, &ungated(), &cancel),
        )
        .await
        .expect("an ungated fetch does not wait")
        .unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, b"ok");
    }

    #[tokio::test]
    async fn range_headers_are_sent_and_partial_answers_described() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v.mp4"))
            .and(has_header("range", "bytes=10-19"))
            .respond_with(
                ResponseTemplate::new(206)
                    .insert_header("accept-ranges", "bytes")
                    .insert_header("content-range", "bytes 10-19/1000")
                    .set_body_bytes(vec![7u8; 10]),
            )
            .mount(&server)
            .await;
        let net = test_net();
        let opts = FetchOptions {
            headers: vec![(reqwest::header::RANGE, "bytes=10-19".to_owned())],
            ..ungated()
        };
        let resp = fetch_bounded(
            &net,
            &url(&server, "a.test", "/v.mp4"),
            &opts,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(resp.status, 206);
        assert_eq!(resp.body, vec![7u8; 10]);
        assert_eq!(resp.content_range.as_deref(), Some("bytes 10-19/1000"));
        assert_eq!(resp.content_length, Some(10));
        assert_eq!(resp.accept_ranges.as_deref(), Some("bytes"));
    }

    #[tokio::test]
    async fn address_rules_still_apply_when_ungated() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/hop"))
            .respond_with(ResponseTemplate::new(302).insert_header(
                "location",
                format!("http://private.test:{}/x", server.address().port()),
            ))
            .mount(&server)
            .await;
        let net = test_net();
        let cancel = CancellationToken::new();
        for target in [
            url(&server, "private.test", "/x"),
            url(&server, "a.test", "/hop"),
            Url::parse("http://192.168.1.1/live.m3u8").unwrap(),
        ] {
            let err = fetch_bounded(&net, &target, &ungated(), &cancel)
                .await
                .unwrap_err();
            assert_eq!(err, FetchError::Blocked, "{}", target.path());
        }
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1, "only the public first hop was contacted");
    }
}

//! The stream gateway (research.md R2, R3, R7): answers `stream` scheme requests for the
//! current session by fetching its resources through the safe network client. Only
//! addresses in the session's own resource table are ever fetched, so the scheme is not an
//! open proxy. No Tauri types here (constitution Principle V).

use std::time::Duration;

use reqwest::header::RANGE;

use super::detect::{self, HLS_TYPE};
use super::live::{FIRST_SEGMENT_WAIT, LiveSession};
use super::rewrite::{self, ResourceKind};
use super::{PlaybackService, Session};
use crate::models::playback::{PlaybackFailure, PlaybackKind};
use crate::net::Net;
use crate::net::fetch::{self, FetchError, FetchOptions, FetchResponse};
use crate::validation::{MANIFEST_CAP, hls};

/// Most bytes of one segment, partial segment or init map (research.md R3).
pub const SEGMENT_CAP: usize = 32 * 1024 * 1024;
/// Most bytes of one AES-128 key (research.md R3).
pub const KEY_CAP: usize = 1024;
/// Most bytes of one progressive range answer (research.md R3).
pub const RANGE_CHUNK: u64 = 4 * 1024 * 1024;
/// Per-request time limit; the player's own 15 s start limit bounds the total (R6).
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// 010: content type of live transport-stream segments.
pub const LIVE_SEGMENT_TYPE: &str = super::segmenter::LIVE_TS_TYPE;

/// Origins allowed to read gateway answers (research.md R7): the app itself, plus the
/// Vite dev server in debug builds.
fn allowed_origin(origin: &str) -> bool {
    matches!(
        origin,
        "http://tauri.localhost" | "https://tauri.localhost" | "tauri://localhost"
    ) || (cfg!(debug_assertions) && origin == "http://localhost:1420")
}

/// One `stream` scheme request, as the scheme handler in `lib.rs` hands it over.
#[derive(Debug, Clone, Default)]
pub struct StreamRequest {
    pub method: String,
    /// `/<session_id>/<n>`.
    pub path: String,
    /// The `Range` header, if any.
    pub range: Option<String>,
    /// The `Origin` header, if any.
    pub origin: Option<String>,
}

impl StreamRequest {
    pub fn get(path: impl Into<String>) -> Self {
        Self {
            method: "GET".to_owned(),
            path: path.into(),
            ..Self::default()
        }
    }
}

/// The answer the scheme handler sends back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamResponse {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl StreamResponse {
    /// An empty answer with the headers every gateway response carries.
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            headers: vec![
                ("Cache-Control", "no-store".to_owned()),
                ("X-Content-Type-Options", "nosniff".to_owned()),
            ],
            body: Vec::new(),
        }
    }

    fn with_body(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        let mut r = Self::empty(status);
        r.headers.push(("Content-Type", content_type.to_owned()));
        r.body = body;
        r
    }

    fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    /// Value of header `name`, for tests and the scheme handler.
    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// `bytes=a-b` → the inclusive range to serve, at most [`RANGE_CHUNK`] bytes and within
/// `total`. A missing, suffix or malformed header gives the first chunk; a start at or
/// past the end is `None` (`416`).
pub fn plan_range(header: Option<&str>, total: u64) -> Option<(u64, u64)> {
    let first_chunk = |start: u64| (start, (start + RANGE_CHUNK).min(total) - 1);
    if total == 0 {
        return None;
    }
    let Some(spec) = header
        .map(str::trim)
        .and_then(|h| h.strip_prefix("bytes="))
        .filter(|s| !s.contains(','))
    else {
        return Some(first_chunk(0));
    };
    let Some((a, b)) = spec.split_once('-') else {
        return Some(first_chunk(0));
    };
    let Ok(start) = a.trim().parse::<u64>() else {
        // Suffix (`-500`) or garbage.
        return Some(first_chunk(0));
    };
    if start >= total {
        return None;
    }
    let (_, chunk_end) = first_chunk(start);
    let end = match b.trim() {
        "" => chunk_end,
        b => match b.parse::<u64>() {
            Ok(end) if end >= start => end.min(chunk_end),
            _ => return Some(first_chunk(0)),
        },
    };
    Some((start, end))
}

/// A segment request's `Range` (`bytes=<start>-<end>`, both given, at most
/// [`SEGMENT_CAP`] bytes), as hls.js sends for `#EXT-X-BYTERANGE` segments. Anything else
/// is `None`, and the segment is fetched whole as before.
pub fn segment_range(header: &str) -> Option<(u64, u64)> {
    let (a, b) = header.trim().strip_prefix("bytes=")?.split_once('-')?;
    let (start, end) = (a.trim().parse::<u64>().ok()?, b.trim().parse::<u64>().ok()?);
    let len = end.checked_sub(start)?.checked_add(1)?;
    (len <= SEGMENT_CAP as u64).then_some((start, end))
}

/// Parse `/<session>/<n>`.
fn parse_path(path: &str) -> Option<(&str, u64)> {
    let mut parts = path.trim_start_matches('/').split('/');
    let id = parts.next()?;
    let n = parts.next()?.parse().ok()?;
    if parts.next().is_some() || id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((id, n))
}

/// Answer one request (contracts/commands.md "Stream protocol").
pub async fn serve(
    service: &PlaybackService,
    net: Option<&Net>,
    request: StreamRequest,
) -> StreamResponse {
    let origin = request.origin.clone();
    let reply = route(service, net, request).await;
    with_cors(reply, origin.as_deref())
}

fn with_cors(mut reply: StreamResponse, origin: Option<&str>) -> StreamResponse {
    if let Some(origin) = origin.filter(|o| allowed_origin(o)) {
        reply
            .headers
            .push(("Access-Control-Allow-Origin", origin.to_owned()));
        reply.headers.push(("Vary", "Origin".to_owned()));
        reply.headers.push((
            "Access-Control-Expose-Headers",
            "Content-Range, Content-Length, Accept-Ranges".to_owned(),
        ));
    }
    reply
}

async fn route(
    service: &PlaybackService,
    net: Option<&Net>,
    request: StreamRequest,
) -> StreamResponse {
    match request.method.as_str() {
        "GET" => {}
        "OPTIONS" => {
            return StreamResponse::empty(204)
                .header("Access-Control-Allow-Methods", "GET")
                .header("Access-Control-Allow-Headers", "Range")
                .header("Access-Control-Max-Age", "600");
        }
        _ => return StreamResponse::empty(405).header("Allow", "GET"),
    }
    let Some((id, n)) = parse_path(&request.path) else {
        return StreamResponse::empty(404);
    };
    let Some(session) = service.current(id) else {
        return StreamResponse::empty(404);
    };
    if let Some(live) = session.live() {
        return serve_live(&session, live, n).await;
    }
    let Some((url, kind)) = session.resource(n) else {
        return StreamResponse::empty(404);
    };
    if n == 0
        && session.kind == PlaybackKind::Hls
        && let Some(body) = session.take_first_body()
    {
        return StreamResponse::with_body(200, HLS_TYPE, body);
    }
    let Some(net) = net else {
        return StreamResponse::empty(502);
    };
    match kind {
        ResourceKind::Media => serve_range(net, &session, &url, request.range.as_deref()).await,
        ResourceKind::Playlist => {
            let resp = match get(net, &session, &url, MANIFEST_CAP, None).await {
                Ok(resp) => resp,
                Err(reply) => return reply,
            };
            // A DRM key can first appear in a variant or a later reload (research.md R8).
            if hls::is_protected(&resp.body) {
                return refuse(&session, &url, PlaybackFailure::Protected, false, 403);
            }
            let prefix = session.prefix();
            match rewrite::rewrite(&resp.body, &resp.final_url, &prefix, |u, k| {
                session.add_resource(u, k)
            }) {
                Ok(body) => StreamResponse::with_body(200, HLS_TYPE, body),
                Err(_) => refuse(&session, &url, PlaybackFailure::Unsupported, false, 502),
            }
        }
        // A byte range of one large file (`#EXT-X-BYTERANGE`, `EXT-X-MAP` with BYTERANGE):
        // fetch only that range.
        ResourceKind::Segment
            if let Some((start, end)) = request.range.as_deref().and_then(segment_range) =>
        {
            serve_segment_range(net, &session, &url, start, end).await
        }
        ResourceKind::Segment | ResourceKind::Key => {
            let cap = if kind == ResourceKind::Key {
                KEY_CAP
            } else {
                SEGMENT_CAP
            };
            match get(net, &session, &url, cap, None).await {
                Ok(resp) => StreamResponse::with_body(200, "application/octet-stream", resp.body),
                Err(reply) => reply,
            }
        }
    }
}

/// 010 contracts/commands.md "Stream protocol": `n = 0` is the live playlist (waiting up to
/// [`FIRST_SEGMENT_WAIT`] for the first segment), `n = seq + 1` a kept segment. Nothing is
/// fetched here: the session's reader task feeds the segments.
async fn serve_live(session: &Session, live: &LiveSession, n: u64) -> StreamResponse {
    if n == 0 {
        return match live.playlist(&session.prefix(), FIRST_SEGMENT_WAIT).await {
            Ok(text) => {
                session.record_success();
                StreamResponse::with_body(200, HLS_TYPE, text.into_bytes())
            }
            Err(failure) => {
                session.record_failure(failure, false);
                log::debug!(
                    "stream request refused host={} reason={}",
                    session.host,
                    failure.as_str()
                );
                StreamResponse::empty(502)
            }
        };
    }
    match live.segment(n - 1) {
        Some(bytes) => StreamResponse::with_body(200, live.content_type(), bytes.as_ref().clone()),
        None => StreamResponse::empty(404),
    }
}

/// Record `failure` for the session, log the refusal (host only, research.md R13) and
/// give the empty reply.
fn refuse(
    session: &Session,
    url: &url::Url,
    failure: PlaybackFailure,
    unreachable: bool,
    status: u16,
) -> StreamResponse {
    session.record_failure(failure, unreachable);
    log::debug!(
        "stream request refused host={} reason={}",
        url.host_str().unwrap_or_default(),
        failure.as_str()
    );
    StreamResponse::empty(status)
}

/// Fetch `url` ungated under the session's token. A non-2xx answer, a failure or (unless
/// `range` is set, where only the first `cap` bytes are wanted) an answer over `cap`
/// becomes the reply to send instead, and its reason is recorded (research.md R8).
async fn get(
    net: &Net,
    session: &Session,
    url: &url::Url,
    cap: usize,
    range: Option<String>,
) -> Result<FetchResponse, StreamResponse> {
    let partial_ok = range.is_some();
    let mut opts = FetchOptions {
        ungated: true,
        ..FetchOptions::new(cap, REQUEST_TIMEOUT)
    };
    if let Some(range) = range {
        opts.headers.push((RANGE, range));
    }
    match fetch::fetch_bounded(net, url, &opts, &session.cancel).await {
        Ok(resp) if (200..300).contains(&resp.status) => {
            if resp.truncated && !partial_ok {
                // Larger than any segment or playlist the player can take.
                Err(refuse(
                    session,
                    url,
                    PlaybackFailure::Unsupported,
                    false,
                    502,
                ))
            } else {
                session.record_success();
                Ok(resp)
            }
        }
        Ok(resp) => {
            let failure = detect::failure_for_status(resp.status);
            let status = if failure == PlaybackFailure::NotFound {
                404
            } else {
                502
            };
            Err(refuse(session, url, failure, false, status))
        }
        // The session was stopped: nothing to record.
        Err(FetchError::Cancelled) => Err(StreamResponse::empty(404)),
        Err(err) => {
            let failure = detect::failure_for_error(err);
            let status = if err == FetchError::Blocked { 403 } else { 502 };
            Err(refuse(
                session,
                url,
                failure,
                detect::is_unreachable(err),
                status,
            ))
        }
    }
}

/// A progressive file range (research.md R3): at most [`RANGE_CHUNK`] bytes as `206`.
async fn serve_range(
    net: &Net,
    session: &Session,
    url: &url::Url,
    range: Option<&str>,
) -> StreamResponse {
    let Some(total) = session.total_len else {
        return StreamResponse::empty(502);
    };
    let Some((start, end)) = plan_range(range, total) else {
        return StreamResponse::empty(416).header("Content-Range", format!("bytes */{total}"));
    };
    let want = usize::try_from(end - start + 1).unwrap_or(usize::MAX);
    let resp = match get(
        net,
        session,
        url,
        want,
        Some(format!("bytes={start}-{end}")),
    )
    .await
    {
        Ok(resp) => resp,
        Err(reply) => return reply,
    };
    // A server that ignores ranges sends the file from its start: the cap keeps the first
    // chunk, which is only right for a range that starts at 0.
    if resp.status != 206 && start != 0 {
        return StreamResponse::empty(502);
    }
    let body = resp.body;
    if body.is_empty() {
        return StreamResponse::empty(502);
    }
    let last = start + body.len() as u64 - 1;
    StreamResponse::with_body(206, session.media_type, body)
        .header("Accept-Ranges", "bytes")
        .header("Content-Range", format!("bytes {start}-{last}/{total}"))
}

/// One byte range of an HLS segment file as `206`. A server that ignores the range sends
/// the file from its start: the cap keeps the first bytes, which is only right for a range
/// that starts at 0. The total size isn't known, so `Content-Range` ends in `/*`.
async fn serve_segment_range(
    net: &Net,
    session: &Session,
    url: &url::Url,
    start: u64,
    end: u64,
) -> StreamResponse {
    let want = usize::try_from(end - start + 1).unwrap_or(usize::MAX);
    let resp = match get(
        net,
        session,
        url,
        want,
        Some(format!("bytes={start}-{end}")),
    )
    .await
    {
        Ok(resp) => resp,
        Err(reply) => return reply,
    };
    if (resp.status != 206 && start != 0) || resp.body.is_empty() {
        return StreamResponse::empty(502);
    }
    let last = start + resp.body.len() as u64 - 1;
    StreamResponse::with_body(206, "application/octet-stream", resp.body)
        .header("Content-Range", format!("bytes {start}-{last}/*"))
}

// 005 T018 — range planning.
#[cfg(test)]
mod tests {
    use super::*;

    const MB4: u64 = RANGE_CHUNK;

    #[test]
    fn segment_ranges_are_closed_and_capped() {
        assert_eq!(segment_range("bytes=0-99"), Some((0, 99)));
        assert_eq!(segment_range(" bytes=719-1508718 "), Some((719, 1_508_718)));
        for refused in [
            "bytes=100-",
            "bytes=-500",
            "bytes=10-5",
            "bytes=0-99,200-299",
            "items=0-99",
            "bytes=a-b",
            "",
        ] {
            assert_eq!(segment_range(refused), None, "{refused}");
        }
        let cap = SEGMENT_CAP as u64;
        assert_eq!(
            segment_range(&format!("bytes=0-{}", cap - 1)),
            Some((0, cap - 1))
        );
        assert_eq!(
            segment_range(&format!("bytes=0-{cap}")),
            None,
            "over the cap"
        );
    }

    #[test]
    fn open_ranges_give_at_most_one_chunk() {
        assert_eq!(plan_range(Some("bytes=0-"), 10 * MB4), Some((0, MB4 - 1)));
        assert_eq!(plan_range(Some("bytes=0-"), 1000), Some((0, 999)));
        assert_eq!(
            plan_range(Some("bytes=5000-"), 10 * MB4),
            Some((5000, 5000 + MB4 - 1))
        );
    }

    #[test]
    fn closed_ranges_are_clamped_to_a_chunk_and_the_length() {
        assert_eq!(plan_range(Some("bytes=10-19"), 1000), Some((10, 19)));
        assert_eq!(
            plan_range(Some("bytes=0-999999999"), 10 * MB4),
            Some((0, MB4 - 1))
        );
        assert_eq!(plan_range(Some("bytes=990-5000"), 1000), Some((990, 999)));
    }

    #[test]
    fn suffix_malformed_and_missing_ranges_give_the_first_chunk() {
        for header in [
            None,
            Some("bytes=-500"),
            Some("bytes=abc"),
            Some("items=0-10"),
            Some("bytes=0-1,5-9"),
            Some("bytes=20-10"),
        ] {
            assert_eq!(plan_range(header, 1000), Some((0, 999)), "{header:?}");
        }
    }

    #[test]
    fn a_start_past_the_end_is_unsatisfiable() {
        assert_eq!(plan_range(Some("bytes=1000-"), 1000), None);
        assert_eq!(plan_range(Some("bytes=5000-6000"), 1000), None);
        assert_eq!(plan_range(None, 0), None);
    }

    #[test]
    fn paths_name_a_session_and_a_number() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(parse_path(&format!("/{id}/0")), Some((id, 0)));
        assert_eq!(parse_path(&format!("/{id}/42")), Some((id, 42)));
        for bad in [
            "/".to_owned(),
            format!("/{id}"),
            format!("/{id}/x"),
            format!("/{id}/1/2"),
            "/short/1".to_owned(),
            format!("/{}/1", "g".repeat(32)),
        ] {
            assert_eq!(parse_path(&bad), None, "{bad}");
        }
    }

    #[test]
    fn only_app_origins_are_allowed() {
        assert!(allowed_origin("http://tauri.localhost"));
        assert!(allowed_origin("tauri://localhost"));
        assert!(!allowed_origin("http://evil.example.com"));
        assert!(!allowed_origin("null"));
    }
}

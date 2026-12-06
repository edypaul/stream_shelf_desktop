//! 005 T019: playback through the stream gateway against local mock servers
//! (contracts/commands.md `start_playback`, "Stream protocol"; research.md R2–R7).
//! Local data and local servers only.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Env, Recording, at, env, media, serve, serve_delayed, serve_hls_chain, serve_mp4};
use streamshelf_lib::models::playback::{PlaybackKind, PlaybackStart};
use streamshelf_lib::models::scan::{ScanOutcome, ScanState, ScanTrigger};
use streamshelf_lib::playback::STREAM_ORIGIN;
use streamshelf_lib::playback::gateway::{self, RANGE_CHUNK, StreamRequest, StreamResponse};
use wiremock::MockServer;

const UNKNOWN_SESSION: &str = "0123456789abcdef0123456789abcdef";

/// Import one channel and return its ID.
fn channel(env: &Env, name: &str, url: &str) -> String {
    env.add_playlist(&format!("{name}.m3u"), &[(name, url)]);
    env.id_of(name)
}

/// Start playing `channel_id`; it must be ready. Returns `(session_id, kind, path of 0)`.
async fn start(env: &Env, channel_id: &str) -> (String, PlaybackKind, String) {
    match env.state.start_playback(channel_id).await.unwrap() {
        PlaybackStart::Ready {
            session_id,
            kind,
            src,
            ..
        } => {
            let path = src
                .strip_prefix(STREAM_ORIGIN)
                .expect("src is a stream-scheme URL")
                .to_owned();
            assert_eq!(path, format!("/{session_id}/0"));
            (session_id, kind, path)
        }
        other => panic!("expected ready, got {other:?}"),
    }
}

async fn send(env: &Env, request: StreamRequest) -> StreamResponse {
    gateway::serve(
        env.state.playback(),
        env.state.net().map(|n| n.as_ref()),
        request,
    )
    .await
}

async fn get(env: &Env, path: &str) -> StreamResponse {
    send(env, StreamRequest::get(path)).await
}

fn text(r: &StreamResponse) -> String {
    String::from_utf8(r.body.clone()).unwrap()
}

/// Paths of the stream-scheme URLs in a rewritten playlist, in order (URI lines and
/// `URI="…"` attributes).
fn links(playlist: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in playlist.lines() {
        let mut rest = line;
        while let Some(at) = rest.find(STREAM_ORIGIN) {
            let tail = &rest[at + STREAM_ORIGIN.len()..];
            let end = tail.find('"').unwrap_or(tail.len());
            out.push(tail[..end].to_owned());
            rest = &tail[end..];
        }
    }
    out
}

fn assert_common_headers(r: &StreamResponse) {
    assert_eq!(r.header_value("Cache-Control"), Some("no-store"));
    assert_eq!(r.header_value("X-Content-Type-Options"), Some("nosniff"));
}

async fn requests_to(server: &MockServer, path: &str) -> usize {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path() == path)
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn hls_chain_plays_through_the_gateway() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);
    let (_, kind, path) = start(&env, &id).await;
    assert_eq!(kind, PlaybackKind::Hls);

    let master = get(&env, &path).await;
    assert_eq!(master.status, 200);
    assert_eq!(
        master.header_value("Content-Type"),
        Some("application/vnd.apple.mpegurl")
    );
    assert_common_headers(&master);
    let master_text = text(&master);
    assert!(
        !master_text.contains(".test"),
        "no upstream address reaches the player"
    );
    let master_links = links(&master_text);
    assert_eq!(master_links.len(), 3, "audio rendition and two variants");

    // Low variant: relative URI with a query string; AES-128 key on another host.
    let low = get(&env, &master_links[1]).await;
    assert_eq!(low.status, 200);
    let low_text = text(&low);
    assert!(!low_text.contains(".test"));
    assert!(
        low_text.contains("#EXT-X-MEDIA-SEQUENCE:7"),
        "tags are kept"
    );
    let low_links = links(&low_text);
    assert_eq!(low_links.len(), 3, "key and two segments");
    let key = get(&env, &low_links[0]).await;
    assert_eq!((key.status, key.body.clone()), (200, chain.key.clone()));
    for seg in &low_links[1..] {
        let r = get(&env, seg).await;
        assert_eq!((r.status, r.body.clone()), (200, chain.ts_segment.clone()));
        assert_common_headers(&r);
    }

    // High variant: absolute URI on b.test, fMP4 with an init map.
    let high = get(&env, &master_links[2]).await;
    let high_links = links(&text(&high));
    assert_eq!(high_links.len(), 3, "init map and two parts");
    assert_eq!(get(&env, &high_links[0]).await.body, chain.init);
    assert_eq!(get(&env, &high_links[1]).await.body, chain.mp4_segment);

    // The audio rendition.
    let audio = get(&env, &master_links[0]).await;
    let audio_links = links(&text(&audio));
    assert_eq!(get(&env, &audio_links[0]).await.body, chain.mp4_segment);
}

#[tokio::test(flavor = "multi_thread")]
async fn first_playlist_is_not_fetched_twice() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);
    let (_, _, path) = start(&env, &id).await;
    assert_eq!(get(&env, &path).await.status, 200);
    assert_eq!(requests_to(&server, "/live/master.m3u8").await, 1);
    // Later requests reload it (live playlists change).
    assert_eq!(get(&env, &path).await.status, 200);
    assert_eq!(requests_to(&server, "/live/master.m3u8").await, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn progressive_ranges_are_partial_chunks() {
    let server = MockServer::start().await;
    let total = 10 * 1024 * 1024 + 123;
    let body = serve_mp4(&server, "/movie.mp4", total).await;
    let env = env();
    let id = channel(&env, "Movie", &at(&server, "a.test", "/movie.mp4"));
    let (session, kind, path) = start(&env, &id).await;
    assert_eq!(kind, PlaybackKind::Progressive);

    let ranged = |range: &str| StreamRequest {
        range: Some(range.to_owned()),
        ..StreamRequest::get(path.clone())
    };
    let first = send(&env, ranged("bytes=0-")).await;
    assert_eq!(first.status, 206);
    let chunk = RANGE_CHUNK as usize;
    assert_eq!(first.body.len(), chunk);
    assert_eq!(first.body[..], body[..chunk]);
    assert_eq!(
        first.header_value("Content-Range"),
        Some(format!("bytes 0-{}/{total}", chunk - 1).as_str())
    );
    assert_eq!(first.header_value("Accept-Ranges"), Some("bytes"));
    assert_eq!(first.header_value("Content-Type"), Some("video/mp4"));

    let start_at = total - 1000;
    let tail = send(&env, ranged(&format!("bytes={start_at}-"))).await;
    assert_eq!(tail.status, 206);
    assert_eq!(tail.body[..], body[start_at..]);

    let past = send(&env, ranged(&format!("bytes={total}-"))).await;
    assert_eq!(past.status, 416);
    assert_eq!(
        past.header_value("Content-Range"),
        Some(format!("bytes */{total}").as_str())
    );
    env.state.stop_playback_session(&session);
}

#[tokio::test(flavor = "multi_thread")]
async fn new_start_stops_old_session() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let one = channel(&env, "One", &chain.master_url);
    let two = channel(&env, "Two", &at(&server, "b.test", "/live/master.m3u8"));
    let (_, _, old) = start(&env, &one).await;
    let (_, _, new) = start(&env, &two).await;
    assert_eq!(
        get(&env, &old).await.status,
        404,
        "FR-005: one stream at a time"
    );
    assert_eq!(get(&env, &new).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_cancels_in_flight_requests() {
    let server = MockServer::start().await;
    serve(
        &server,
        "/slow/index.m3u8",
        200,
        b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6,\nseg.ts\n".to_vec(),
    )
    .await;
    serve_delayed(
        &server,
        "/slow/seg.ts",
        vec![0x47; 376],
        Duration::from_secs(15),
    )
    .await;
    let env = env();
    let id = channel(&env, "Slow", &at(&server, "a.test", "/slow/index.m3u8"));
    let (session, _, path) = start(&env, &id).await;
    let seg = links(&text(&get(&env, &path).await))[0].clone();

    let service = Arc::clone(env.state.playback());
    let net = env.state.net().cloned();
    let pending = tokio::spawn(async move {
        gateway::serve(&service, net.as_deref(), StreamRequest::get(seg)).await
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    let stopped_at = Instant::now();
    env.state.stop_playback_session(&session);
    let reply = tokio::time::timeout(Duration::from_secs(2), pending)
        .await
        .expect("SC-004: the request ends within 2 s of stop")
        .unwrap();
    assert!(stopped_at.elapsed() < Duration::from_secs(2));
    assert_eq!(reply.status, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_resource_is_404() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);
    let (session, _, path) = start(&env, &id).await;
    for bad in [
        format!("/{UNKNOWN_SESSION}/0"),
        format!("/{session}/999"),
        format!("/{session}/x"),
        "/".to_owned(),
    ] {
        assert_eq!(get(&env, &bad).await.status, 404, "{bad}");
    }
    env.state.stop_playback_session(&session);
    assert_eq!(get(&env, &path).await.status, 404, "a stopped session");
    // Only the start request reached the server.
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn cors_only_for_app_origins() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);
    let (_, _, path) = start(&env, &id).await;
    for origin in ["http://tauri.localhost", "tauri://localhost"] {
        let r = send(
            &env,
            StreamRequest {
                origin: Some(origin.to_owned()),
                ..StreamRequest::get(path.clone())
            },
        )
        .await;
        assert_eq!(r.header_value("Access-Control-Allow-Origin"), Some(origin));
    }
    for origin in ["http://evil.example.com", "null"] {
        let r = send(
            &env,
            StreamRequest {
                origin: Some(origin.to_owned()),
                ..StreamRequest::get(path.clone())
            },
        )
        .await;
        assert_eq!(
            r.header_value("Access-Control-Allow-Origin"),
            None,
            "{origin}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn non_get_is_405() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);
    let (_, _, path) = start(&env, &id).await;
    for method in ["POST", "PUT", "DELETE", "HEAD"] {
        let r = send(
            &env,
            StreamRequest {
                method: method.to_owned(),
                ..StreamRequest::get(path.clone())
            },
        )
        .await;
        assert_eq!(r.status, 405, "{method}");
        assert_eq!(r.header_value("Allow"), Some("GET"));
    }
    let preflight = send(
        &env,
        StreamRequest {
            method: "OPTIONS".to_owned(),
            origin: Some("http://tauri.localhost".to_owned()),
            ..StreamRequest::get(path.clone())
        },
    )
    .await;
    assert_eq!(preflight.status, 204);
    assert_eq!(
        preflight.header_value("Access-Control-Allow-Origin"),
        Some("http://tauri.localhost")
    );
    assert_eq!(
        preflight.header_value("Access-Control-Allow-Headers"),
        Some("Range")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_does_not_delay_segments() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);
    let (_, _, path) = start(&env, &id).await;
    let variant = links(&text(&get(&env, &path).await))[1].clone();
    let segment = links(&text(&get(&env, &variant).await))[1].clone();

    // A scan holds every request permit and check slot for both hosts.
    let gates = env.net.gates();
    let mut held = Vec::new();
    for host in ["a.test", "b.test"] {
        for _ in 0..2 {
            held.push(gates.acquire(host).await);
            held.push(gates.check_slot(host).await);
        }
    }
    let began = Instant::now();
    let r = tokio::time::timeout(Duration::from_secs(2), get(&env, &segment))
        .await
        .expect("FR-016: playback does not wait for scan permits");
    assert_eq!(r.status, 200);
    assert!(began.elapsed() < Duration::from_secs(2));
    drop(held);
}

#[tokio::test(flavor = "multi_thread")]
async fn playback_never_changes_health() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);
    let before = env.health();
    let checks = env.count("SELECT COUNT(*) FROM health_checks");
    let (session, _, path) = start(&env, &id).await;
    get(&env, &path).await;
    get(&env, &format!("/{session}/999")).await;
    env.state.stop_playback_session(&session);
    assert_eq!(env.health(), before, "FR-017");
    assert_eq!(env.count("SELECT COUNT(*) FROM health_checks"), checks);
}

#[tokio::test(flavor = "multi_thread")]
async fn playback_does_not_touch_scans() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);

    // No scan running: playing starts none.
    let (session, _, path) = start(&env, &id).await;
    get(&env, &path).await;
    env.state.stop_playback_session(&session);
    assert!(!env.state.scans().is_running(), "FR-016");
    assert_eq!(env.state.scans().status().state, ScanState::Idle);

    // A scan of slow channels is running: playing neither stops nor restarts it.
    let slow: Vec<(String, String)> = (0..3)
        .map(|i| {
            (
                format!("Slow{i}"),
                at(&server, "a.test", &format!("/slow{i}.ts")),
            )
        })
        .collect();
    for i in 0..3 {
        serve_delayed(
            &server,
            &format!("/slow{i}.ts"),
            media("ts_two_packets.bin"),
            Duration::from_millis(400),
        )
        .await;
    }
    let refs: Vec<(&str, &str)> = slow.iter().map(|(n, u)| (n.as_str(), u.as_str())).collect();
    env.add_playlist("slow.m3u", &refs);
    let rec = Recording::new();
    env.state
        .scans()
        .start(ScanTrigger::Manual, true, rec.clone())
        .unwrap();
    let started_at = env.state.scans().status().started_at.clone();
    assert!(env.state.scans().is_running());

    let (session, _, path) = start(&env, &id).await;
    get(&env, &path).await;
    assert!(
        env.state.scans().is_running(),
        "starting playback leaves the scan running"
    );
    env.state.stop_playback_session(&session);
    env.state.stop_playback();
    let status = env.state.scans().status();
    assert!(
        env.state.scans().is_running(),
        "stopping playback leaves the scan running"
    );
    assert_eq!(
        status.started_at, started_at,
        "the same scan, not a new one"
    );

    tokio::time::timeout(Duration::from_secs(30), env.state.scans().wait_idle())
        .await
        .expect("the scan ends");
    let last = env
        .state
        .scans()
        .status()
        .last_scan
        .expect("a finished scan");
    assert_eq!(last.outcome, ScanOutcome::Finished);
    assert_eq!(last.trigger, ScanTrigger::Manual);
}

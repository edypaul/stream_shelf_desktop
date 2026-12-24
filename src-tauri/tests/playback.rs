//! 005 T019: playback through the stream gateway against local mock servers
//! (contracts/commands.md `start_playback`, "Stream protocol"; research.md R2–R7).
//! Local data and local servers only.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{
    Env, Recording, at, env, logs, media, serve, serve_delayed, serve_hls_chain, serve_mp4,
};
use streamshelf_lib::db::sources;
use streamshelf_lib::models::playback::{PlaybackFailure, PlaybackKind, PlaybackStart};
use streamshelf_lib::models::scan::{ScanOutcome, ScanState, ScanTrigger};
use streamshelf_lib::playback::STREAM_ORIGIN;
use streamshelf_lib::playback::gateway::{self, RANGE_CHUNK, StreamRequest, StreamResponse};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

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

// Byte-range HLS (found during 008 H3 with Apple's example streams): a media playlist that
// points at ranges of one big file with `#EXT-X-BYTERANGE`. The player asks for each range
// with a `Range` header; the gateway must pass it on instead of fetching the whole file,
// which can be larger than the segment cap.
#[tokio::test(flavor = "multi_thread")]
async fn byte_range_segments_are_fetched_as_ranges() {
    let server = MockServer::start().await;
    let media_playlist = "#EXTM3U
#EXT-X-VERSION:7
#EXT-X-TARGETDURATION:6
         #EXT-X-MAP:URI=\"main.mp4\",BYTERANGE=\"100@0\"
         #EXTINF:6.0,
#EXT-X-BYTERANGE:200@100
main.mp4
";
    serve(&server, "/br/index.m3u8", 200, media_playlist.into()).await;
    let file: Vec<u8> = (0..300u32).map(|i| (i % 251) as u8).collect();
    for (range, from, to) in [("bytes=0-99", 0, 100), ("bytes=100-299", 100, 300)] {
        Mock::given(method("GET"))
            .and(path("/br/main.mp4"))
            .and(header("Range", range))
            .respond_with(
                ResponseTemplate::new(206)
                    .insert_header("Content-Range", format!("bytes {from}-{}/300", to - 1))
                    .set_body_bytes(file[from..to].to_vec()),
            )
            .mount(&server)
            .await;
    }
    // A request without the range would get the whole file, which a ranged request must
    // never receive.
    Mock::given(method("GET"))
        .and(path("/br/main.mp4"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let env = env();
    let id = channel(&env, "Ranges", &at(&server, "a.test", "/br/index.m3u8"));
    let (_, kind, playlist_path) = start(&env, &id).await;
    assert_eq!(kind, PlaybackKind::Hls);
    let rewritten = text(&get(&env, &playlist_path).await);
    assert!(
        rewritten.contains("#EXT-X-BYTERANGE:200@100"),
        "{rewritten}"
    );
    let main = links(&rewritten)[0].clone();

    let ranged = |range: &str| StreamRequest {
        range: Some(range.to_owned()),
        ..StreamRequest::get(main.clone())
    };
    let init = send(&env, ranged("bytes=0-99")).await;
    assert_eq!(init.status, 206);
    assert_eq!(init.body[..], file[..100]);
    assert_eq!(init.header_value("Content-Range"), Some("bytes 0-99/*"));
    let segment = send(&env, ranged("bytes=100-299")).await;
    assert_eq!(segment.status, 206);
    assert_eq!(segment.body[..], file[100..300]);
    assert_eq!(
        segment.header_value("Content-Range"),
        Some("bytes 100-299/*")
    );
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

// ---------- 005 T033: failures (US2, research.md R4, R8) ----------

/// Start playing `channel_id`; it must fail. Returns the reason.
async fn start_failure(env: &Env, channel_id: &str) -> PlaybackFailure {
    match env.state.start_playback(channel_id).await.unwrap() {
        PlaybackStart::Failed { failure, .. } => failure,
        other => panic!("expected failed, got {other:?}"),
    }
}

fn redirect(to: &str) -> ResponseTemplate {
    ResponseTemplate::new(302).insert_header("Location", to)
}

const PLAYLIST: &str = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6,\nseg.ts\n";

#[tokio::test(flavor = "multi_thread")]
async fn each_failure_reason_from_the_first_answer() {
    let server = MockServer::start().await;
    serve(&server, "/dash.mpd", 200, media("dash_plain.mpd")).await;
    serve(&server, "/drm.mpd", 200, media("dash_drm.mpd")).await;
    serve(&server, "/raw.ts", 200, media("ts_two_packets.bin")).await;
    serve(&server, "/page", 200, media("page.html")).await;
    serve(&server, "/widevine.m3u8", 200, media("hls_widevine.m3u8")).await;
    serve(&server, "/forbidden.m3u8", 403, PLAYLIST.into()).await;
    serve(&server, "/geo.m3u8", 451, Vec::new()).await;
    serve(&server, "/gone.m3u8", 404, Vec::new()).await;
    serve(&server, "/broken.m3u8", 500, Vec::new()).await;
    let env = env();
    for (name, p, reason) in [
        ("Dash", "/dash.mpd", PlaybackFailure::Unsupported),
        ("DashDrm", "/drm.mpd", PlaybackFailure::Protected),
        ("RawTs", "/raw.ts", PlaybackFailure::Unsupported),
        ("Page", "/page", PlaybackFailure::Unsupported),
        ("Widevine", "/widevine.m3u8", PlaybackFailure::Protected),
        ("Forbidden", "/forbidden.m3u8", PlaybackFailure::Refused),
        ("Geo", "/geo.m3u8", PlaybackFailure::Refused),
        ("Gone", "/gone.m3u8", PlaybackFailure::NotFound),
        ("Broken", "/broken.m3u8", PlaybackFailure::NoAnswer),
    ] {
        let id = channel(&env, name, &at(&server, "a.test", p));
        assert_eq!(start_failure(&env, &id).await, reason, "{name}");
    }
    assert!(
        env.state.playback().current("x").is_none(),
        "a failed start leaves no session"
    );
}

// 007 T042 (research.md R12): a name that isn't found is "couldn't be reached", and so is
// a refused connection; the channel's status is not changed by playing.
#[tokio::test(flavor = "multi_thread")]
async fn unknown_host_is_unreachable() {
    let env = env();
    let id = channel(&env, "Nowhere", "http://nowhere.test/x.m3u8");
    assert_eq!(start_failure(&env, &id).await, PlaybackFailure::Unreachable);
    // A local port that was just freed: nothing listens there, so the connection is refused.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let id = channel(&env, "Closed", &format!("http://e.test:{port}/x.m3u8"));
    assert_eq!(start_failure(&env, &id).await, PlaybackFailure::Unreachable);
    let all = logs().join(
        "
",
    );
    assert!(
        all.contains("playback failed host=nowhere.test reason=unreachable"),
        "{all}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_never_answers_ends_within_the_timeout() {
    let server = MockServer::start().await;
    serve_delayed(
        &server,
        "/slow.m3u8",
        PLAYLIST.into(),
        Duration::from_secs(30),
    )
    .await;
    let env = env();
    env.set("network_timeout_secs", "2");
    let id = channel(&env, "Slow", &at(&server, "a.test", "/slow.m3u8"));
    let began = Instant::now();
    assert_eq!(start_failure(&env, &id).await, PlaybackFailure::NoAnswer);
    assert!(began.elapsed() < Duration::from_secs(4), "FR-010");
}

#[tokio::test(flavor = "multi_thread")]
async fn private_address_blocked() {
    let server = MockServer::start().await;
    let env = env();
    let began = Instant::now();
    for (name, url) in [
        ("Lan", "http://192.168.1.1/live.m3u8".to_owned()),
        ("Ten", "http://10.0.0.1/live.m3u8".to_owned()),
        ("Named", at(&server, "private.test", "/live.m3u8")),
    ] {
        let id = channel(&env, name, &url);
        assert_eq!(
            start_failure(&env, &id).await,
            PlaybackFailure::BlockedAddress,
            "{name}"
        );
    }
    assert!(
        began.elapsed() < Duration::from_millis(500),
        "no connection is tried"
    );
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn redirect_to_private_blocked() {
    // The test policy allows loopback, where the mock servers live, so the targets are a
    // private address and a name that resolves to one (production also blocks loopback).
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/hop.m3u8"))
        .respond_with(redirect("http://192.168.1.1/live.m3u8"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/hop2.m3u8"))
        .respond_with(redirect(&at(&server, "private.test", "/live.m3u8")))
        .mount(&server)
        .await;
    let env = env();
    for name in ["Hop", "Hop2"] {
        let p = format!("/{}.m3u8", name.to_lowercase());
        let id = channel(&env, name, &at(&server, "a.test", &p));
        assert_eq!(
            start_failure(&env, &id).await,
            PlaybackFailure::BlockedAddress,
            "{name}"
        );
    }
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        2,
        "only the first hop of each reached a server"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn drm_key_in_later_playlist_is_403() {
    let server = MockServer::start().await;
    serve(
        &server,
        "/m/master.m3u8",
        200,
        b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000\nvariant.m3u8\n".to_vec(),
    )
    .await;
    serve(&server, "/m/variant.m3u8", 200, media("hls_widevine.m3u8")).await;
    let env = env();
    let id = channel(&env, "Drm", &at(&server, "a.test", "/m/master.m3u8"));
    let (session, kind, path) = start(&env, &id).await;
    assert_eq!(kind, PlaybackKind::Hls);
    let variant = links(&text(&get(&env, &path).await))[0].clone();
    let r = get(&env, &variant).await;
    assert_eq!(r.status, 403);
    assert!(r.body.is_empty());
    assert_eq!(
        env.state.playback_failure(&session),
        Some(PlaybackFailure::Protected)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn segment_404_is_recorded() {
    let server = MockServer::start().await;
    serve(&server, "/s/live.m3u8", 200, PLAYLIST.into()).await;
    // `seg.ts` is not mounted: the server answers 404.
    let env = env();
    let id = channel(&env, "Seg", &at(&server, "a.test", "/s/live.m3u8"));
    let (session, _, path) = start(&env, &id).await;
    assert_eq!(env.state.playback_failure(&session), None);
    let segment = links(&text(&get(&env, &path).await))[0].clone();
    assert_eq!(get(&env, &segment).await.status, 404);
    assert_eq!(
        env.state.playback_failure(&session),
        Some(PlaybackFailure::NotFound)
    );
    // Stopped sessions have no failure to report.
    env.state.stop_playback_session(&session);
    assert_eq!(env.state.playback_failure(&session), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn unreachable_requests_after_the_reconnect_read_as_offline() {
    let server = MockServer::start().await;
    // The variant lives on a host that does not resolve, as with no network.
    serve(
        &server,
        "/o/master.m3u8",
        200,
        b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000\nhttp://nowhere.test/v.m3u8\n".to_vec(),
    )
    .await;
    let env = env();
    let id = channel(&env, "Off", &at(&server, "a.test", "/o/master.m3u8"));
    let (session, _, path) = start(&env, &id).await;
    let variant = links(&text(&get(&env, &path).await))[0].clone();
    assert_eq!(get(&env, &variant).await.status, 502);
    assert_eq!(
        env.state.playback_failure(&session),
        Some(PlaybackFailure::Unreachable),
        "one failure is not offline"
    );
    assert_eq!(get(&env, &variant).await.status, 502);
    assert_eq!(
        env.state.playback_failure(&session),
        Some(PlaybackFailure::Offline)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn logs_contain_hosts_only() {
    let server = MockServer::start().await;
    serve(&server, "/logs-secret/live.m3u8", 200, PLAYLIST.into()).await;
    serve(&server, "/logs-gone/live.m3u8", 404, Vec::new()).await;
    let env = env();
    let ok = channel(
        &env,
        "LogOk",
        &at(&server, "c.test", "/logs-secret/live.m3u8?token=s3cret"),
    );
    let gone = channel(
        &env,
        "LogGone",
        &at(&server, "d.test", "/logs-gone/live.m3u8?token=s3cret"),
    );
    let (session, _, path) = start(&env, &ok).await;
    let segment = links(&text(&get(&env, &path).await))[0].clone();
    get(&env, &segment).await;
    env.state.stop_playback_session(&session);
    start_failure(&env, &gone).await;

    let lines: Vec<String> = logs()
        .into_iter()
        .filter(|l| l.contains("c.test") || l.contains("d.test"))
        .collect();
    let all = lines.join("\n");
    assert!(
        all.contains("playback started host=c.test kind=hls"),
        "{all}"
    );
    assert!(
        all.contains("stream request refused host=c.test reason=not_found"),
        "{all}"
    );
    assert!(all.contains("playback stopped host=c.test"), "{all}");
    assert!(
        all.contains("playback failed host=d.test reason=not_found"),
        "{all}"
    );
    for secret in [
        "s3cret",
        "logs-secret",
        "logs-gone",
        "live.m3u8",
        "seg.ts",
        "http",
    ] {
        assert!(!all.contains(secret), "{secret} leaked: {all}");
    }
}

// ---------- 005 T042: history (US3, research.md R12) ----------

#[tokio::test(flavor = "multi_thread")]
async fn history_only_with_setting_on() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);

    // Unknown and old sessions record nothing.
    env.state.playback_started(UNKNOWN_SESSION).unwrap();
    let (old, _, _) = start(&env, &id).await;
    env.state.stop_playback_session(&old);
    env.state.playback_started(&old).unwrap();
    assert_eq!(env.state.list_recent(0, 50).unwrap().total, 0);

    // Off: nothing is recorded.
    env.set("keep_playback_history", "false");
    let (session, _, _) = start(&env, &id).await;
    env.state.playback_started(&session).unwrap();
    assert_eq!(env.state.list_recent(0, 50).unwrap().total, 0);

    // On (the default): one row per stream, newest first.
    env.set("keep_playback_history", "true");
    env.state.playback_started(&session).unwrap();
    env.state.playback_started(&session).unwrap();
    let page = env.state.list_recent(0, 50).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].channel_id.as_deref(), Some(id.as_str()));
    assert_eq!(page.items[0].name, "Chain");

    env.state.clear_playback_history().unwrap();
    assert_eq!(env.state.list_recent(0, 50).unwrap().total, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn history_keeps_unavailable_entries() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let source = env.add_playlist("news.m3u", &[("Chain", &chain.master_url)]);
    let id = env.id_of("Chain");
    let (session, _, _) = start(&env, &id).await;
    env.state.playback_started(&session).unwrap();

    env.sql(|c| sources::set_enabled(c, &source.id, false).unwrap());
    let page = env.state.list_recent(0, 50).unwrap();
    assert_eq!(page.total, 1, "FR-021: the row is kept");
    let entry = &page.items[0];
    assert_eq!(entry.channel_id, None);
    assert_eq!(entry.name, "Chain");
    assert_eq!(entry.health_status, None);

    env.sql(|c| sources::set_enabled(c, &source.id, true).unwrap());
    let page = env.state.list_recent(0, 50).unwrap();
    assert_eq!(page.items[0].channel_id.as_deref(), Some(id.as_str()));
}

// 007 T043 (research.md R13): what `list_recent` sends to the webview names no stream.
#[tokio::test(flavor = "multi_thread")]
async fn recent_entries_carry_no_stream_keys() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    env.add_playlist("news.m3u", &[("Chain", &chain.master_url)]);
    let id = env.id_of("Chain");
    let (session, _, _) = start(&env, &id).await;
    env.state.playback_started(&session).unwrap();
    let key: String = env.sql(|c| {
        c.query_row("SELECT stream_key FROM playback_history", [], |r| r.get(0))
            .unwrap()
    });

    let page = env.state.list_recent(0, 50).unwrap();
    let json = serde_json::to_string(&page).unwrap();
    for secret in [
        key.as_str(),
        chain.master_url.as_str(),
        "a.test",
        "master.m3u8",
        "streamKey",
    ] {
        assert!(!json.contains(secret), "{secret} in {json}");
    }
    let entry = &page.items[0];
    assert!(
        entry.id.starts_with("re_") && entry.id.len() == 35,
        "{}",
        entry.id
    );
    assert_eq!(
        env.state.list_recent(0, 50).unwrap().items[0].id,
        entry.id,
        "stable across reads"
    );
}

// ---------- 006 T034: playlist entries no source lists (research.md R12) ----------

/// Put `channel_id` in a new playlist, remove its source, and return `(playlist, entry)`.
fn orphaned_entry(env: &Env, channel_id: &str) -> (String, String) {
    let playlist = env.state.create_playlist("Saved", None).unwrap();
    env.state.add_to_playlist(&playlist.id, channel_id).unwrap();
    let source: String = env.sql(|c| {
        c.query_row(
            "SELECT source_id FROM channels WHERE id = ?1",
            [channel_id],
            |r| r.get(0),
        )
        .unwrap()
    });
    env.sql(|c| sources::remove(c, &source)).unwrap();
    let page = env
        .state
        .list_playlist_entries(&playlist.id, 0, 10)
        .unwrap();
    assert_eq!(page.items[0].channel_id, None, "not in your sources");
    (playlist.id, page.items[0].entry_id.clone())
}

#[tokio::test(flavor = "multi_thread")]
async fn unconnected_entry_plays_from_saved_address() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);
    let (playlist, entry) = orphaned_entry(&env, &id);

    let start = env
        .state
        .play_playlist_entry(&playlist, &entry)
        .await
        .unwrap();
    let PlaybackStart::Ready {
        session_id,
        kind,
        src,
        channel,
        ..
    } = start
    else {
        panic!("expected ready, got {start:?}");
    };
    assert_eq!(kind, PlaybackKind::Hls);
    assert!(channel.not_in_sources);
    assert_eq!(channel.id, entry);
    assert_eq!(channel.name, "Chain");
    assert!(!channel.has_logo);

    // The stream plays through the gateway like any channel.
    let path = src.strip_prefix(STREAM_ORIGIN).unwrap().to_owned();
    let first = get(&env, &path).await;
    assert_eq!(first.status, 200);

    // History records it under its stream, named by the saved name.
    env.state.playback_started(&session_id).unwrap();
    let recent = env.state.list_recent(0, 10).unwrap();
    assert_eq!(recent.total, 1);
    assert_eq!(recent.items[0].name, "Chain");
    assert_eq!(recent.items[0].channel_id, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn unconnected_private_address_is_blocked() {
    let env = env();
    let id = channel(&env, "Lan", "http://192.168.1.1/live.m3u8");
    let (playlist, entry) = orphaned_entry(&env, &id);
    let began = Instant::now();
    let start = env
        .state
        .play_playlist_entry(&playlist, &entry)
        .await
        .unwrap();
    let PlaybackStart::Failed {
        failure, channel, ..
    } = start
    else {
        panic!("expected a failure, got {start:?}");
    };
    assert_eq!(failure, PlaybackFailure::BlockedAddress);
    assert!(channel.not_in_sources);
    assert!(
        began.elapsed() < Duration::from_millis(500),
        "no connection is tried"
    );
}

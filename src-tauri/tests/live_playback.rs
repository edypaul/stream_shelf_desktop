//! 010: live transport-stream and radio playback through the stream gateway, against the
//! endless local server (`common::live_server`) and generated streams (`common::ts`).
//! Local data and local servers only.

mod common;

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use common::live_server::{Ending, LiveConfig, LiveServer};
use common::ts::{AUDIO_PID, AUDIO2_PID, Es, PACKET_LEN, TsStream, VIDEO_PID, st};
use common::{Env, env, logs, serve_hls_chain, test_net};
use streamshelf_lib::models::playback::{PlaybackFailure, PlaybackKind, PlaybackStart};
use streamshelf_lib::net::fetch::{FetchError, LiveError, LiveOptions, open_live};
use streamshelf_lib::playback::STREAM_ORIGIN;
use streamshelf_lib::playback::gateway::{self, StreamRequest, StreamResponse};
use tokio_util::sync::CancellationToken;
use url::Url;
use wiremock::MockServer;

/// T003: the server streams without end, counts what it sent, and notices the client leaving.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_server_streams_until_the_client_leaves() {
    let server = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let addr = server.addr;
    let got = tokio::task::spawn_blocking(move || {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(b"GET /live HTTP/1.1\r\nhost: a.test\r\n\r\n")
            .unwrap();
        let mut buf = vec![0u8; 64 * 1024];
        let mut got = Vec::new();
        while got.len() < 100_000 {
            let n = s.read(&mut buf).unwrap();
            assert!(n > 0, "the stream must not end");
            got.extend_from_slice(&buf[..n]);
        }
        got
    })
    .await
    .unwrap();
    let text = String::from_utf8_lossy(&got[..200]);
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(text.contains("content-type: video/mp2t"));
    let body = got.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    assert_eq!(got[body], 0x47);
    assert!(server.wait_closed(Duration::from_secs(2)).await);
    assert_eq!(server.stats.connections(), 1);
    assert!(server.stats.bytes_sent() >= 100_000 - body as u64);
    assert!(server.stats.requests()[0].starts_with("GET /live HTTP/1.1"));
}

/// T003: a stalled stream stops sending but keeps the connection; a closing one ends it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_server_can_stall_or_close() {
    let stalled =
        LiveServer::start(LiveConfig::ts("video/mp2t").with_ending(Ending::StallAfter(10_000)))
            .await;
    let closing =
        LiveServer::start(LiveConfig::ts("video/mp2t").with_ending(Ending::CloseAfter(10_000)))
            .await;
    let (a, b) = (stalled.addr, closing.addr);
    tokio::task::spawn_blocking(move || {
        let mut s = std::net::TcpStream::connect(a).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(1_500)))
            .unwrap();
        s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0;
        let timed_out = loop {
            match s.read(&mut buf) {
                Ok(0) => break false,
                Ok(n) => total += n,
                Err(_) => break true,
            }
        };
        assert!(timed_out, "a stall keeps the connection open");
        assert!(total > 10_000 && total < 11_000);

        let mut s = std::net::TcpStream::connect(b).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        assert!(all.len() > 10_000 && all.len() < 11_000);
    })
    .await
    .unwrap();
    assert_eq!(stalled.stats.bytes_sent(), 10_000);
    assert_eq!(closing.stats.bytes_sent(), 10_000);
}

/// T003: redirects answer 302 with the location and no body.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_server_redirects() {
    let server = LiveServer::start(LiveConfig::redirect("http://private.test/live")).await;
    let addr = server.addr;
    let all = tokio::task::spawn_blocking(move || {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        String::from_utf8(all).unwrap()
    })
    .await
    .unwrap();
    assert!(all.starts_with("HTTP/1.1 302 Found\r\n"));
    assert!(all.contains("location: http://private.test/live\r\n"));
    assert!(all.ends_with("\r\n\r\n"));
}

// ---------- T007: the live connection (research.md R3) ----------

fn live_options(timeout_ms: u64, idle_ms: u64) -> LiveOptions {
    LiveOptions {
        timeout: Duration::from_millis(timeout_ms),
        idle_limit: Duration::from_millis(idle_ms),
    }
}

fn parse(u: &str) -> Url {
    Url::parse(u).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_live_connection_has_no_total_time_limit() {
    let server = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let net = test_net(Duration::ZERO);
    let cancel = CancellationToken::new();
    // The timeout (1 s) is far shorter than the reading time (2.5 s).
    let mut live = open_live(
        &net,
        &parse(&server.url("a.test", "/")),
        &live_options(1_000, 1_000),
        &cancel,
    )
    .await
    .unwrap();
    assert_eq!(live.status, 200);
    assert_eq!(live.content_type.as_deref(), Some("video/mp2t"));
    assert_eq!(live.final_url.path(), "/");
    let began = Instant::now();
    let mut total = 0;
    while began.elapsed() < Duration::from_millis(2_500) {
        let chunk = live.reader.next_chunk().await.unwrap().expect("endless");
        total += chunk.len();
    }
    assert!(total > 50_000, "{total}");
    assert_eq!(server.stats.connections(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn redirects_are_checked_and_credentials_refused() {
    let net = test_net(Duration::ZERO);
    let cancel = CancellationToken::new();
    let opts = live_options(1_000, 1_000);

    let target = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let hop = LiveServer::start(LiveConfig::redirect(&target.url("b.test", "/live"))).await;
    let live = open_live(&net, &parse(&hop.url("a.test", "/")), &opts, &cancel)
        .await
        .unwrap();
    assert_eq!(live.status, 200);
    assert_eq!(live.final_url.host_str(), Some("b.test"));
    drop(live);

    let to_private = LiveServer::start(LiveConfig::redirect("http://private.test/live")).await;
    let blocked = open_live(&net, &parse(&to_private.url("a.test", "/")), &opts, &cancel).await;
    assert_eq!(blocked.err(), Some(FetchError::Blocked));

    let creds = format!("http://user:secret@a.test:{}/", target.addr.port());
    let refused = open_live(&net, &parse(&creds), &opts, &cancel).await;
    assert_eq!(refused.err(), Some(FetchError::InvalidAddress));

    let looping = LiveServer::start(LiveConfig::redirect("/again")).await;
    let too_many = open_live(&net, &parse(&looping.url("a.test", "/")), &opts, &cancel).await;
    assert_eq!(too_many.err(), Some(FetchError::TooManyRedirects));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stall_after_the_start_is_reported_after_the_idle_limit() {
    let server =
        LiveServer::start(LiveConfig::ts("video/mp2t").with_ending(Ending::StallAfter(20_000)))
            .await;
    let net = test_net(Duration::ZERO);
    let mut live = open_live(
        &net,
        &parse(&server.url("a.test", "/")),
        &live_options(2_000, 500),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let mut got = 0;
    let mut last = Instant::now();
    loop {
        match live.reader.next_chunk().await {
            Ok(Some(c)) => {
                got += c.len();
                last = Instant::now();
            }
            Ok(None) => panic!("the stream did not end"),
            Err(e) => {
                assert_eq!(e, LiveError::Stalled);
                break;
            }
        }
    }
    assert_eq!(got, 20_000);
    let gap = last.elapsed();
    assert!(
        gap >= Duration::from_millis(450) && gap < Duration::from_secs(3),
        "{gap:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_first_bytes_within_the_timeout_is_no_answer() {
    let server =
        LiveServer::start(LiveConfig::ts("video/mp2t").with_ending(Ending::StallAfter(0))).await;
    let net = test_net(Duration::ZERO);
    let mut live = open_live(
        &net,
        &parse(&server.url("a.test", "/")),
        &live_options(400, 5_000),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let began = Instant::now();
    assert_eq!(
        live.reader.next_chunk().await.err(),
        Some(LiveError::Fetch(FetchError::Timeout))
    );
    let took = began.elapsed();
    assert!(
        took >= Duration::from_millis(350) && took < Duration::from_secs(3),
        "{took:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_end_of_the_stream_is_reported() {
    let server =
        LiveServer::start(LiveConfig::ts("video/mp2t").with_ending(Ending::CloseAfter(30_000)))
            .await;
    let net = test_net(Duration::ZERO);
    let mut live = open_live(
        &net,
        &parse(&server.url("a.test", "/")),
        &live_options(2_000, 2_000),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let mut got = 0;
    while let Some(c) = live.reader.next_chunk().await.unwrap() {
        got += c.len();
    }
    assert_eq!(got, 30_000);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelling_stops_reading_and_closes_the_connection() {
    let server = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let net = test_net(Duration::ZERO);
    let cancel = CancellationToken::new();
    let mut live = open_live(
        &net,
        &parse(&server.url("a.test", "/")),
        &live_options(2_000, 2_000),
        &cancel,
    )
    .await
    .unwrap();
    assert!(live.reader.next_chunk().await.unwrap().is_some());
    let reader = tokio::spawn(async move {
        loop {
            match live.reader.next_chunk().await {
                Ok(Some(_)) => {}
                other => return other,
            }
        }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    let began = Instant::now();
    cancel.cancel();
    let ended = tokio::time::timeout(Duration::from_secs(1), reader)
        .await
        .expect("reading stops at once")
        .unwrap();
    assert_eq!(ended.err(), Some(LiveError::Cancelled));
    assert!(
        server.wait_closed(Duration::from_secs(2)).await,
        "the server saw the close"
    );
    assert!(began.elapsed() < Duration::from_secs(2));

    // A cancelled token refuses to open.
    let again = open_live(
        &net,
        &parse(&server.url("a.test", "/")),
        &live_options(2_000, 2_000),
        &cancel,
    )
    .await;
    assert_eq!(again.err(), Some(FetchError::Cancelled));
}

// ---------- T010: live transport streams through AppState and the gateway ----------

const HLS_TYPE: &str = "application/vnd.apple.mpegurl";

/// Import one channel and return its ID.
fn channel(env: &Env, name: &str, url: &str) -> String {
    env.add_playlist(&format!("{name}.m3u"), &[(name, url)]);
    env.id_of(name)
}

/// Start `channel_id`; it must be ready. Returns `(session, kind, path of the playlist)`.
async fn start(env: &Env, channel_id: &str) -> (String, PlaybackKind, String) {
    match env.state.start_playback(channel_id).await.unwrap() {
        PlaybackStart::Ready {
            session_id,
            kind,
            src,
            ..
        } => {
            let path = src.strip_prefix(STREAM_ORIGIN).unwrap().to_owned();
            assert_eq!(path, format!("/{session_id}/0"));
            (session_id, kind, path)
        }
        other => panic!("expected ready, got {other:?}"),
    }
}

async fn start_failure(env: &Env, channel_id: &str) -> PlaybackFailure {
    match env.state.start_playback(channel_id).await.unwrap() {
        PlaybackStart::Failed { failure, .. } => failure,
        other => panic!("expected a failure, got {other:?}"),
    }
}

async fn get(env: &Env, path: &str) -> StreamResponse {
    gateway::serve(
        env.state.playback(),
        env.state.net().map(|n| n.as_ref()),
        StreamRequest::get(path),
    )
    .await
}

fn text(r: &StreamResponse) -> String {
    String::from_utf8(r.body.clone()).unwrap()
}

/// Paths of the segments a live playlist names.
fn segment_paths(playlist: &str) -> Vec<String> {
    playlist
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            l.strip_prefix(STREAM_ORIGIN)
                .expect("a stream-scheme URL")
                .to_owned()
        })
        .collect()
}

/// A transport stream sent four times faster than real time, so segments come quickly.
fn fast_ts(content_type: &str) -> LiveConfig {
    LiveConfig::endless(content_type, Duration::from_millis(50), || {
        let mut s = TsStream::h264_aac();
        move || s.seconds(0.2)
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raw_transport_stream_plays_through_a_live_playlist() {
    // FR-001: no file name in the address and a misleading Content-Type.
    let server = LiveServer::start(LiveConfig::ts("text/html")).await;
    let env = env();
    let id = channel(&env, "Novelas", &server.url("a.test", "/"));
    let (_, kind, path) = start(&env, &id).await;
    assert_eq!(kind, PlaybackKind::LiveTs);

    let playlist = get(&env, &path).await;
    assert_eq!(playlist.status, 200);
    assert_eq!(playlist.header_value("Content-Type"), Some(HLS_TYPE));
    assert_eq!(playlist.header_value("Cache-Control"), Some("no-store"));
    assert_eq!(
        playlist.header_value("X-Content-Type-Options"),
        Some("nosniff")
    );
    let body = text(&playlist);
    assert!(body.starts_with("#EXTM3U"));
    assert!(!body.contains("#EXT-X-ENDLIST"));
    assert!(
        !body.contains(".test"),
        "no upstream address reaches the player"
    );
    let segments = segment_paths(&body);
    assert!(!segments.is_empty());

    let segment = get(&env, &segments[0]).await;
    assert_eq!(segment.status, 200);
    assert_eq!(segment.header_value("Content-Type"), Some("video/mp2t"));
    assert_eq!(segment.header_value("Cache-Control"), Some("no-store"));
    assert_eq!(segment.body[0], 0x47);
    assert_eq!(segment.body.len() % PACKET_LEN, 0);

    // One connection fed the start and every answer since.
    let again = get(&env, &path).await;
    assert_eq!(again.status, 200);
    assert_eq!(server.stats.connections(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn dropped_and_future_segments_are_not_found() {
    let server = LiveServer::start(fast_ts("video/mp2t")).await;
    let env = env();
    let id = channel(&env, "Fast", &server.url("a.test", "/live"));
    let (session, kind, path) = start(&env, &id).await;
    assert_eq!(kind, PlaybackKind::LiveTs);
    let first = segment_paths(&text(&get(&env, &path).await))[0].clone();
    assert_eq!(get(&env, &first).await.status, 200);
    assert_eq!(get(&env, &format!("/{session}/9999")).await.status, 404);
    // Keep asking until six more segments were made: the first is gone.
    let began = Instant::now();
    loop {
        let list = segment_paths(&text(&get(&env, &path).await));
        if !list.contains(&first) {
            break;
        }
        assert!(began.elapsed() < Duration::from_secs(10), "segments roll");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(get(&env, &first).await.status, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_stops_the_server_stream_within_two_seconds() {
    let server = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let env = env();
    let id = channel(&env, "Close", &server.url("a.test", "/"));
    let (session, _, path) = start(&env, &id).await;
    assert_eq!(get(&env, &path).await.status, 200);
    let began = Instant::now();
    env.state.stop_playback_session(&session);
    assert!(server.wait_closed(Duration::from_secs(2)).await, "SC-004");
    assert!(began.elapsed() < Duration::from_secs(2));
    assert_eq!(get(&env, &path).await.status, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn starting_another_channel_stops_the_first_stream() {
    let first = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let second = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let env = env();
    let a = channel(&env, "First", &first.url("a.test", "/"));
    let b = channel(&env, "Second", &second.url("b.test", "/"));
    let (_, _, path) = start(&env, &a).await;
    assert_eq!(get(&env, &path).await.status, 200);
    let began = Instant::now();
    let (_, kind, _) = start(&env, &b).await;
    assert_eq!(kind, PlaybackKind::LiveTs);
    assert!(first.wait_closed(Duration::from_secs(2)).await, "SC-004");
    assert!(began.elapsed() < Duration::from_secs(3));
    assert_eq!(second.stats.open(), 1, "the new stream plays on");
}

#[tokio::test(flavor = "multi_thread")]
async fn unsafe_addresses_are_refused_before_any_media() {
    let target = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let hop = LiveServer::start(LiveConfig::redirect("http://private.test/live")).await;
    let env = env();
    let id = channel(&env, "Hop", &hop.url("a.test", "/"));
    assert_eq!(
        start_failure(&env, &id).await,
        PlaybackFailure::BlockedAddress
    );

    // Addresses with a user name or password never get this far: import refuses them, and
    // `open_live` refuses them too (redirects_are_checked_and_credentials_refused).
    assert_eq!(target.stats.connections(), 0, "SC-007: no request was made");
}

#[tokio::test(flavor = "multi_thread")]
async fn logs_name_the_host_only() {
    let server = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let env = env();
    let id = channel(
        &env,
        "Secret",
        &server.url("a.test", "/live/secret-path-1234?token=abcd"),
    );
    let (session, kind, path) = start(&env, &id).await;
    assert_eq!(kind, PlaybackKind::LiveTs);
    get(&env, &path).await;
    env.state.stop_playback_session(&session);
    let all = logs().join("\n");
    assert!(
        all.contains("playback started host=a.test kind=live_ts"),
        "{all}"
    );
    assert!(
        !all.contains("secret-path-1234") && !all.contains("abcd"),
        "{all}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn hls_with_transport_stream_segments_is_still_hls() {
    let server = MockServer::start().await;
    let chain = serve_hls_chain(&server).await;
    let env = env();
    let id = channel(&env, "Chain", &chain.master_url);
    let (_, kind, _) = start(&env, &id).await;
    assert_eq!(kind, PlaybackKind::Hls, "FR-007");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_running_meanwhile_does_not_disturb_live_playback() {
    // F6: checks hold every request permit and check slot for the host; playback is outside.
    let server = LiveServer::start(LiveConfig::ts("video/mp2t")).await;
    let env = env();
    let id = channel(&env, "Busy", &server.url("a.test", "/"));
    let (_, _, path) = start(&env, &id).await;
    let gates = env.net.gates();
    let mut held = Vec::new();
    for _ in 0..2 {
        held.push(gates.acquire("a.test").await);
        held.push(gates.check_slot("a.test").await);
    }
    let r = tokio::time::timeout(Duration::from_secs(9), get(&env, &path))
        .await
        .expect("the playlist does not wait for check permits");
    assert_eq!(r.status, 200);
    let seg = segment_paths(&text(&r))[0].clone();
    assert_eq!(get(&env, &seg).await.status, 200);
    drop(held);
}

// ---------- T017: accurate messages (research.md R4, R6, R7) ----------

async fn start_result(env: &Env, channel_id: &str) -> PlaybackStart {
    env.state.start_playback(channel_id).await.unwrap()
}

/// `make`'s stream, four times faster than real time.
fn fast_with(make: impl Fn() -> TsStream + Send + Sync + 'static) -> LiveConfig {
    LiveConfig::endless("video/mp2t", Duration::from_millis(50), move || {
        let mut s = make();
        move || s.seconds(0.2)
    })
}

fn pids(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks(PACKET_LEN)
        .map(|p| ((p[1] as u16 & 0x1F) << 8) | p[2] as u16)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn unplayable_video_is_named() {
    for (stream_type, name) in [
        (st::HEVC, "H.265 (HEVC) video"),
        (st::MPEG2_VIDEO, "MPEG-2 video"),
    ] {
        let server = LiveServer::start(fast_with(move || TsStream::video_aac(stream_type))).await;
        let env = env();
        let id = channel(&env, "Codec", &server.url("a.test", "/"));
        match start_result(&env, &id).await {
            PlaybackStart::Failed {
                failure, detail, ..
            } => {
                assert_eq!(failure, PlaybackFailure::UnsupportedVideo);
                assert_eq!(detail.as_deref(), Some(name));
            }
            other => panic!("expected a failure, got {other:?}"),
        }
        assert!(
            server.wait_closed(Duration::from_secs(2)).await,
            "no session remains"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn unplayable_sound_plays_the_picture_with_a_note() {
    let server = LiveServer::start(fast_with(|| {
        TsStream::new(vec![
            Es::new(st::H264, VIDEO_PID),
            Es::new(st::PRIVATE_PES, AUDIO_PID).with_descriptor(0x6A, &[0]),
        ])
    }))
    .await;
    let env = env();
    let id = channel(&env, "Dolby", &server.url("a.test", "/"));
    match start_result(&env, &id).await {
        PlaybackStart::Ready {
            kind, sound_note, ..
        } => {
            assert_eq!(kind, PlaybackKind::LiveTs);
            assert_eq!(sound_note.as_deref(), Some("AC-3 (Dolby Digital) audio"));
        }
        other => panic!("expected ready, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_playable_second_sound_track_needs_no_note_and_only_it_is_offered() {
    let server = LiveServer::start(fast_with(|| {
        TsStream::new(vec![
            Es::new(st::H264, VIDEO_PID),
            Es::new(st::AC3, AUDIO_PID),
            Es::new(st::AAC_ADTS, AUDIO2_PID),
        ])
    }))
    .await;
    let env = env();
    let id = channel(&env, "Two", &server.url("a.test", "/"));
    let PlaybackStart::Ready {
        sound_note, src, ..
    } = start_result(&env, &id).await
    else {
        panic!("expected ready");
    };
    assert_eq!(sound_note, None);
    let path = src.strip_prefix(STREAM_ORIGIN).unwrap().to_owned();
    let seg = segment_paths(&text(&get(&env, &path).await))[0].clone();
    let bytes = get(&env, &seg).await.body;
    let all = pids(&bytes);
    assert!(
        !all.contains(&AUDIO_PID),
        "no AC-3 packets reach the engine"
    );
    assert!(all.contains(&AUDIO2_PID));
}

#[tokio::test(flavor = "multi_thread")]
async fn hls_with_only_hevc_variants_is_named() {
    let server = MockServer::start().await;
    let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,CODECS=\"hvc1.1.6.L93.B0,mp4a.40.2\"\nlow.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=3000000,CODECS=\"hev1.1.6.L120.B0,mp4a.40.2\"\nhigh.m3u8\n";
    common::serve(&server, "/hevc.m3u8", 200, master.as_bytes().to_vec()).await;
    let env = env();
    let id = channel(
        &env,
        "HevcHls",
        &common::at(&server, "a.test", "/hevc.m3u8"),
    );
    match start_result(&env, &id).await {
        PlaybackStart::Failed {
            failure, detail, ..
        } => {
            assert_eq!(failure, PlaybackFailure::UnsupportedVideo);
            assert_eq!(detail.as_deref(), Some("H.265 (HEVC) video"));
        }
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn scrambled_streams_are_protected() {
    let server = LiveServer::start(fast_with(|| {
        let mut s = TsStream::h264_aac();
        s.scrambled = true;
        s
    }))
    .await;
    let env = env();
    let id = channel(&env, "Scrambled", &server.url("a.test", "/"));
    assert_eq!(start_failure(&env, &id).await, PlaybackFailure::Protected);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_program_table_within_the_cap_is_unsupported() {
    // Packets but never a PAT or PMT: 64 KB of video packets every 10 ms.
    let config = LiveConfig::endless("video/mp2t", Duration::from_millis(10), || {
        let mut pk = common::ts::Packetizer::new();
        move || {
            let pes = common::ts::pes(0xE0, Some(900_000), &vec![1u8; 64 * 1024]);
            pk.packets(VIDEO_PID, &pes, false, false)
        }
    });
    let server = LiveServer::start(config).await;
    let env = env();
    let id = channel(&env, "NoPmt", &server.url("a.test", "/"));
    assert_eq!(start_failure(&env, &id).await, PlaybackFailure::Unsupported);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_later_switch_to_hevc_ends_playback_with_the_video_message() {
    let config = LiveConfig::endless("video/mp2t", Duration::from_millis(50), || {
        let mut s = TsStream::h264_aac();
        let mut chunks = 0;
        move || {
            chunks += 1;
            if chunks == 20 {
                s.change_streams(vec![
                    Es::new(st::HEVC, VIDEO_PID),
                    Es::new(st::AAC_ADTS, AUDIO_PID),
                ]);
            }
            s.seconds(0.2)
        }
    });
    let server = LiveServer::start(config).await;
    let env = env();
    let id = channel(&env, "Switch", &server.url("a.test", "/"));
    let (session, kind, path) = start(&env, &id).await;
    assert_eq!(kind, PlaybackKind::LiveTs);
    assert_eq!(get(&env, &path).await.status, 200);
    let began = Instant::now();
    loop {
        if get(&env, &path).await.status == 502 {
            break;
        }
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "the switch is noticed"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        env.state.playback_failure(&session),
        Some(PlaybackFailure::UnsupportedVideo)
    );
    assert!(
        server.wait_closed(Duration::from_secs(2)).await,
        "reading stopped"
    );
}

// ---------- 010 T031: internet radio (User Story 4, research.md R5) ----------

/// An endless radio stream sent at about real time: `per_tick` frames every 100 ms, after an
/// ID3 tag as some stations send.
fn radio(frame: Vec<u8>, per_tick: usize) -> LiveConfig {
    LiveConfig::endless("audio/mpeg", Duration::from_millis(100), move || {
        let frame = frame.clone();
        let mut first = true;
        move || {
            let mut out = if first {
                common::ts::id3_tag(64)
            } else {
                Vec::new()
            };
            first = false;
            out.extend(frame.repeat(per_tick));
            out
        }
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn mp3_and_aac_radio_play_as_sound_only_live_streams() {
    for (config, content_type) in [
        // 128 kbit/s MP3 frames last 26 ms; AAC frames at 48 kHz last 21 ms.
        (radio(common::ts::mpeg_audio_frame(3), 4), "audio/mpeg"),
        (radio(common::ts::adts_frame(370), 5), "audio/aac"),
    ] {
        let server = LiveServer::start(config).await;
        let env = env();
        let id = channel(&env, "Radio", &server.url("a.test", "/stream"));
        let began = Instant::now();
        let (session, kind, path) = start(&env, &id).await;
        assert_eq!(kind, PlaybackKind::LiveAudio);

        // SC-004a: the first segment within 5 s (the playlist waits for it).
        let playlist = get(&env, &path).await;
        assert_eq!(playlist.status, 200, "{content_type}");
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "{:?}",
            began.elapsed()
        );
        assert_eq!(playlist.header_value("Content-Type"), Some(HLS_TYPE));
        let segments = segment_paths(&text(&playlist));
        let segment = get(&env, &segments[0]).await;
        assert_eq!(segment.status, 200);
        assert_eq!(segment.header_value("Content-Type"), Some(content_type));
        assert_eq!(
            &segment.body[..3],
            b"ID3",
            "packed audio starts with its timestamp"
        );

        // Close stops reading.
        env.state.stop_playback_session(&session);
        assert!(
            server.wait_closed(Duration::from_secs(2)).await,
            "{content_type}"
        );
        assert_eq!(server.stats.connections(), 1);
    }
}

// ---------- 010 T034: memory and timing over a long play (SC-003) ----------

/// This process's working set in KB, from `tasklist` (Windows only; `None` elsewhere).
fn working_set_kb() -> Option<u64> {
    let out = std::process::Command::new("tasklist")
        .args([
            "/FI",
            &format!("PID eq {}", std::process::id()),
            "/FO",
            "CSV",
            "/NH",
        ])
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout);
    let field = line.trim().rsplit("\",\"").next()?;
    field
        .trim_matches(|c: char| !c.is_ascii_digit())
        .replace([',', '.', '\u{a0}', ' '], "")
        .parse()
        .ok()
}

/// A generated 8 Mbit/s H.264 + AAC transport stream, sent in real time, played through the
/// gateway the way the player does it (the playlist every 2 s, each new segment once).
/// `STREAMSHELF_SOAK_SECS` sets the length (default 600). Run on its own:
/// `cargo test --test live_playback long_play -- --ignored --nocapture`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes 10 minutes; run by hand for specs/010 validation.md"]
async fn long_play_keeps_memory_bounded() {
    let secs: u64 = std::env::var("STREAMSHELF_SOAK_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(600);
    let config = LiveConfig::endless("video/mp2t", Duration::from_millis(200), || {
        let mut s = TsStream::h264_aac();
        s.frame_bytes = 40_000; // 25 pictures a second: 8 Mbit/s of video
        move || s.seconds(0.2)
    });
    let server = LiveServer::start(config).await;
    let env = env();
    let id = channel(&env, "Soak", &server.url("a.test", "/"));
    let (session_id, kind, path) = start(&env, &id).await;
    assert_eq!(kind, PlaybackKind::LiveTs);
    let session = env.state.playback().current(&session_id).unwrap();
    let live = session.live().unwrap().clone();

    let began = Instant::now();
    let mut seen = std::collections::HashSet::new();
    let mut most_held = 0usize;
    let mut segments = 0usize;
    let mut first_kb = None;
    let mut last_report = Instant::now() - Duration::from_secs(60);
    println!("elapsed_s,held_mb,segments_fetched,working_set_mb");
    while began.elapsed() < Duration::from_secs(secs) {
        let playlist = get(&env, &path).await;
        assert_eq!(
            playlist.status,
            200,
            "still playing after {:?}",
            began.elapsed()
        );
        for p in segment_paths(&text(&playlist)) {
            if seen.insert(p.clone()) {
                let seg = get(&env, &p).await;
                assert_eq!(seg.status, 200);
                segments += 1;
            }
        }
        let held = live.held_bytes();
        most_held = most_held.max(held);
        assert!(held <= 36 * 1024 * 1024, "held {held} bytes");
        if last_report.elapsed() >= Duration::from_secs(30) {
            last_report = Instant::now();
            let kb = working_set_kb();
            if began.elapsed() >= Duration::from_secs(60) && first_kb.is_none() {
                first_kb = kb;
            }
            println!(
                "{},{:.1},{segments},{}",
                began.elapsed().as_secs(),
                held as f64 / 1_048_576.0,
                kb.map_or("n/a".to_owned(), |k| format!("{:.1}", k as f64 / 1024.0))
            );
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    println!(
        "most held {:.1} MB; {segments} segments in {} s; working set at 1 min {:?} KB, at end {:?} KB",
        most_held as f64 / 1_048_576.0,
        began.elapsed().as_secs(),
        first_kb,
        working_set_kb()
    );
    // About one segment per 2 s of media.
    assert!(segments as u64 >= secs / 2 - 5, "{segments} segments");
    env.state.stop_playback_session(&session_id);
    assert!(server.wait_closed(Duration::from_secs(2)).await);
}

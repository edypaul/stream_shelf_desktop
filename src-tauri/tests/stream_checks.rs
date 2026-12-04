//! 003 T018: `validation::check_stream` against local `wiremock` servers — one test per
//! reason in research.md R4, plus the stages, retries, redirects, caps and the per-check
//! deadline (SC-001, SC-002). No internet access.

mod common;

use std::time::Duration;

use common::{at, media, serve, serve_delayed, test_net};
use streamshelf_lib::models::channel::HealthStatus;
use streamshelf_lib::models::health::{CheckStage, FailureKind, HealthReason};
use streamshelf_lib::net::Net;
use streamshelf_lib::net::fetch::{FetchOptions, fetch_bounded};
use streamshelf_lib::validation::{CheckContext, CheckOutcome, apply_recent_history, check_stream};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TIMEOUT: Duration = Duration::from_secs(2);

async fn check_with(net: &Net, url: &str, timeout: Duration) -> CheckOutcome {
    let token = CancellationToken::new();
    let ctx = CheckContext {
        net,
        timeout,
        cancel: &token,
        retry_delay: Duration::from_millis(100),
    };
    check_stream(url, &ctx).await.expect("not cancelled")
}

async fn check(url: &str) -> CheckOutcome {
    check_with(&test_net(Duration::ZERO), url, TIMEOUT).await
}

fn assert_fail(o: &CheckOutcome, reason: HealthReason, stage: CheckStage) {
    assert_eq!(o.status, HealthStatus::Unavailable, "{o:?}");
    assert_eq!(o.reason, Some(reason), "{o:?}");
    assert_eq!(o.stage, Some(stage), "{o:?}");
    assert_eq!(o.failure_kind, reason.kind(), "{o:?}");
}

fn assert_working(o: &CheckOutcome) {
    assert_eq!(o.status, HealthStatus::Healthy, "{o:?}");
    assert_eq!(o.reason, None);
    assert_eq!(o.stage, None);
    assert!(o.time_to_media_ms.is_some());
}

async fn status_test(status: u16, reason: HealthReason) {
    let server = MockServer::start().await;
    serve(&server, "/live.ts", status, Vec::new()).await;
    let o = check(&at(&server, "a.test", "/live.ts")).await;
    assert_fail(&o, reason, CheckStage::Response);
}

#[tokio::test(flavor = "multi_thread")]
async fn not_found() {
    status_test(404, HealthReason::NotFound).await;
    status_test(410, HealthReason::NotFound).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn access_denied() {
    status_test(403, HealthReason::AccessDenied).await;
    status_test(401, HealthReason::AccessDenied).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn http_error() {
    status_test(400, HealthReason::HttpError).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn rate_limited_is_temporary() {
    status_test(429, HealthReason::RateLimited).await;
    let o = {
        let server = MockServer::start().await;
        serve(&server, "/x", 408, Vec::new()).await;
        check(&at(&server, "a.test", "/x")).await
    };
    assert_eq!(o.failure_kind, Some(FailureKind::Temporary));
}

#[tokio::test(flavor = "multi_thread")]
async fn server_error() {
    status_test(503, HealthReason::ServerError).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn timeout() {
    let server = MockServer::start().await;
    serve_delayed(
        &server,
        "/slow.ts",
        media("ts_two_packets.bin"),
        Duration::from_secs(5),
    )
    .await;
    let started = std::time::Instant::now();
    let o = check_with(
        &test_net(Duration::ZERO),
        &at(&server, "a.test", "/slow.ts"),
        Duration::from_secs(1),
    )
    .await;
    assert_eq!(o.reason, Some(HealthReason::Timeout), "{o:?}");
    assert_eq!(o.failure_kind, Some(FailureKind::Temporary));
    assert!(started.elapsed() < Duration::from_millis(2500));
}

#[tokio::test(flavor = "multi_thread")]
async fn connection_failed() {
    // A port that was free a moment ago: nothing listens there.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    // Windows retries a refused loopback connection for about 2 s, so allow time for the
    // refusal itself to surface instead of the timeout.
    let o = check_with(
        &test_net(Duration::ZERO),
        &format!("http://a.test:{port}/live.ts"),
        Duration::from_secs(10),
    )
    .await;
    assert_fail(&o, HealthReason::ConnectionFailed, CheckStage::Response);
}

#[tokio::test(flavor = "multi_thread")]
async fn dns_failed() {
    let o = check("http://missing.test/live.m3u8").await;
    assert_fail(&o, HealthReason::DnsFailed, CheckStage::Response);
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_address() {
    for url in [
        "rtmp://example.com/live",
        "not a url",
        "http://u:p@a.test/x",
    ] {
        let o = check(url).await;
        assert_fail(&o, HealthReason::InvalidAddress, CheckStage::Address);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn blocked_address_is_never_contacted() {
    let started = std::time::Instant::now();
    for url in ["http://10.0.0.1/live.m3u8", "http://192.168.1.1/live.m3u8"] {
        let o = check(url).await;
        assert_fail(&o, HealthReason::BlockedAddress, CheckStage::Safety);
    }
    // The test policy allows loopback (the mock servers live there); production does not.
    let strict = Net::strict().unwrap();
    for url in [
        "http://localhost/live.m3u8",
        "http://127.0.0.1/live.m3u8",
        "http://[::1]/x",
    ] {
        let o = check_with(&strict, url, TIMEOUT).await;
        assert_fail(&o, HealthReason::BlockedAddress, CheckStage::Safety);
    }
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "no network wait"
    );

    // A name that resolves only to a private address is blocked by the resolver.
    let server = MockServer::start().await;
    let o = check(&at(&server, "private.test", "/x")).await;
    assert_fail(&o, HealthReason::BlockedAddress, CheckStage::Safety);
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn not_media_for_an_html_page_with_status_200() {
    let server = MockServer::start().await;
    serve(&server, "/", 200, media("page.html")).await;
    serve(&server, "/empty", 200, Vec::new()).await;
    let o = check(&at(&server, "a.test", "/")).await;
    assert_fail(&o, HealthReason::NotMedia, CheckStage::Media);
    let o = check(&at(&server, "a.test", "/empty")).await;
    assert_fail(&o, HealthReason::NotMedia, CheckStage::Media);
}

#[tokio::test(flavor = "multi_thread")]
async fn unsupported_format() {
    let server = MockServer::start().await;
    serve(&server, "/m.mpd", 200, media("dash_unresolvable.mpd")).await;
    serve(
        &server,
        "/empty.m3u8",
        200,
        b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n".to_vec(),
    )
    .await;
    let o = check(&at(&server, "a.test", "/m.mpd")).await;
    assert_fail(&o, HealthReason::UnsupportedFormat, CheckStage::Media);
    let o = check(&at(&server, "a.test", "/empty.m3u8")).await;
    assert_fail(&o, HealthReason::UnsupportedFormat, CheckStage::Media);
}

#[tokio::test(flavor = "multi_thread")]
async fn protected_hls_and_dash() {
    let server = MockServer::start().await;
    serve(&server, "/drm.m3u8", 200, media("hls_widevine.m3u8")).await;
    serve(&server, "/drm.mpd", 200, media("dash_drm.mpd")).await;
    for p in ["/drm.m3u8", "/drm.mpd"] {
        let o = check(&at(&server, "a.test", p)).await;
        assert_fail(&o, HealthReason::Protected, CheckStage::Media);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn working_hls_master_variant_segment() {
    let server = MockServer::start().await;
    serve(&server, "/live/master.m3u8", 200, media("hls_master.m3u8")).await;
    serve(
        &server,
        "/live/low/index.m3u8",
        200,
        media("hls_media.m3u8"),
    )
    .await;
    serve(
        &server,
        "/live/low/seg-102.ts",
        200,
        media("ts_two_packets.bin"),
    )
    .await;
    let o = check(&at(&server, "a.test", "/live/master.m3u8")).await;
    assert_working(&o);
    let paths: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| r.url.path().to_owned())
        .collect();
    assert_eq!(
        paths,
        [
            "/live/master.m3u8",
            "/live/low/index.m3u8",
            "/live/low/seg-102.ts"
        ],
        "first variant, last segment"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn working_direct_streams_and_dash_and_aes128() {
    let server = MockServer::start().await;
    serve(&server, "/direct.ts", 200, media("ts_two_packets.bin")).await;
    serve(&server, "/aac", 200, media("aac_adts.bin")).await;
    serve(&server, "/webm", 200, media("webm_header.bin")).await;
    serve(
        &server,
        "/dash/live/manifest.mpd",
        200,
        media("dash_plain.mpd"),
    )
    .await;
    serve(
        &server,
        "/dash/live/video/v720/init-2500000.mp4",
        200,
        media("fmp4_init.bin"),
    )
    .await;
    serve(&server, "/enc/index.m3u8", 200, media("hls_aes128.m3u8")).await;
    serve(&server, "/enc/enc-2.ts", 200, vec![0x5A; 2048]).await;
    for p in [
        "/direct.ts",
        "/aac",
        "/webm",
        "/dash/live/manifest.mpd",
        "/enc/index.m3u8",
    ] {
        let o = check(&at(&server, "a.test", p)).await;
        assert_working(&o);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn slow_first_media_byte_is_unstable() {
    let server = MockServer::start().await;
    serve_delayed(
        &server,
        "/slow.ts",
        media("ts_two_packets.bin"),
        Duration::from_millis(1300),
    )
    .await;
    let o = check(&at(&server, "a.test", "/slow.ts")).await;
    assert_eq!(o.status, HealthStatus::Degraded, "{o:?}");
    assert_eq!(o.reason, Some(HealthReason::Slow));
    assert_eq!(o.failure_kind, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn recently_unreachable() {
    let server = MockServer::start().await;
    serve(&server, "/ok.ts", 200, media("ts_two_packets.bin")).await;
    let mut o = check(&at(&server, "a.test", "/ok.ts")).await;
    assert_working(&o);
    apply_recent_history(&mut o, &[None, Some(FailureKind::Temporary)]);
    assert_eq!(o.status, HealthStatus::Degraded);
    assert_eq!(o.reason, Some(HealthReason::RecentlyUnreachable));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_temporary_failure_is_retried_once_and_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/flaky.ts"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    serve(&server, "/flaky.ts", 200, media("ts_two_packets.bin")).await;
    let o = check(&at(&server, "a.test", "/flaky.ts")).await;
    assert_working(&o);
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn confirmed_failures_are_not_retried() {
    let server = MockServer::start().await;
    serve(&server, "/gone.ts", 404, Vec::new()).await;
    check(&at(&server, "a.test", "/gone.ts")).await;
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

fn redirect(to: &str) -> ResponseTemplate {
    ResponseTemplate::new(302).insert_header("Location", to)
}

#[tokio::test(flavor = "multi_thread")]
async fn redirect_to_private_address_is_blocked() {
    let server = MockServer::start().await;
    for (p, to) in [
        ("/to-ip", "http://10.0.0.1/live.ts".to_owned()),
        ("/to-name", at(&server, "private.test", "/live.ts")),
        ("/to-localhost", "http://localhost/live.ts".to_owned()),
    ] {
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(redirect(&to))
            .mount(&server)
            .await;
        let o = check(&at(&server, "a.test", p)).await;
        assert_fail(&o, HealthReason::BlockedAddress, CheckStage::Safety);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn at_most_five_redirects() {
    let server = MockServer::start().await;
    for i in 0..6 {
        Mock::given(method("GET"))
            .and(path(format!("/r{i}")))
            .respond_with(redirect(&format!("/r{}", i + 1)))
            .mount(&server)
            .await;
    }
    serve(&server, "/r6", 200, media("ts_two_packets.bin")).await;
    // r1 → r6 is five redirects: allowed.
    assert_working(&check(&at(&server, "a.test", "/r1")).await);
    // r0 → r6 is six: refused.
    let o = check(&at(&server, "a.test", "/r0")).await;
    assert_fail(&o, HealthReason::TooManyRedirects, CheckStage::Response);
}

#[tokio::test(flavor = "multi_thread")]
async fn size_caps_are_enforced() {
    let server = MockServer::start().await;
    let mut huge = b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n".to_vec();
    huge.resize(3 * 1024 * 1024, b'#');
    serve(&server, "/huge.m3u8", 200, huge).await;
    let net = test_net(Duration::ZERO);
    let url = url::Url::parse(&at(&server, "a.test", "/huge.m3u8")).unwrap();
    for cap in [2 * 1024 * 1024, 1024 * 1024] {
        let resp = fetch_bounded(
            &net,
            &url,
            &FetchOptions::new(cap, TIMEOUT),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(resp.body.len(), cap);
        assert!(resp.truncated);
    }
    // The check reads at most 2 MB of it and finds no segment.
    let o = check(&at(&server, "a.test", "/huge.m3u8")).await;
    assert_fail(&o, HealthReason::UnsupportedFormat, CheckStage::Media);
}

#[tokio::test(flavor = "multi_thread")]
async fn check_respects_total_deadline() {
    let server = MockServer::start().await;
    serve_delayed(
        &server,
        "/d/master.m3u8",
        media("hls_master.m3u8"),
        Duration::from_millis(400),
    )
    .await;
    serve_delayed(
        &server,
        "/d/low/index.m3u8",
        media("hls_media.m3u8"),
        Duration::from_millis(900),
    )
    .await;
    serve_delayed(
        &server,
        "/d/low/seg-102.ts",
        media("ts_two_packets.bin"),
        Duration::from_millis(900),
    )
    .await;
    let started = std::time::Instant::now();
    // Each request fits in the 1 s timeout, but together they exceed 2 × 1 s.
    let o = check_with(
        &test_net(Duration::ZERO),
        &at(&server, "a.test", "/d/master.m3u8"),
        Duration::from_secs(1),
    )
    .await;
    assert_eq!(o.reason, Some(HealthReason::Timeout), "{o:?}");
    assert_eq!(o.failure_kind, Some(FailureKind::Temporary));
    assert!(
        started.elapsed() < Duration::from_millis(2300),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn status_200_alone_is_never_working() {
    let server = MockServer::start().await;
    // A playlist that answers 200 but whose segment has expired.
    serve(&server, "/exp/index.m3u8", 200, media("hls_media.m3u8")).await;
    serve(&server, "/exp/seg-102.ts", 404, Vec::new()).await;
    // A playlist whose segment is an error page served with 200.
    serve(&server, "/page/index.m3u8", 200, media("hls_media.m3u8")).await;
    serve(&server, "/page/seg-102.ts", 200, media("page.html")).await;
    let o = check(&at(&server, "a.test", "/exp/index.m3u8")).await;
    assert_fail(&o, HealthReason::NotFound, CheckStage::Sample);
    let o = check(&at(&server, "a.test", "/page/index.m3u8")).await;
    assert_fail(&o, HealthReason::NotMedia, CheckStage::Sample);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancellation_ends_a_check_without_a_result() {
    let server = MockServer::start().await;
    serve_delayed(
        &server,
        "/slow.ts",
        media("ts_two_packets.bin"),
        Duration::from_secs(10),
    )
    .await;
    let net = test_net(Duration::ZERO);
    let token = CancellationToken::new();
    let ctx = CheckContext {
        net: &net,
        timeout: Duration::from_secs(20),
        cancel: &token,
        retry_delay: Duration::from_millis(100),
    };
    let url = at(&server, "a.test", "/slow.ts");
    let t = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        t.cancel();
    });
    let started = std::time::Instant::now();
    assert!(check_stream(&url, &ctx).await.is_err());
    assert!(started.elapsed() < Duration::from_secs(1));
}

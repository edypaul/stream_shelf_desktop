//! 003 T019, T034, T042: the scan engine end to end, against local `wiremock` servers
//! (no internet). Covers storage, de-duplication, host politeness, scheduling, stop,
//! the offline guard, mid-scan source changes, events, logs and single-channel checks.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Env, Recording, at, env, env_with, fast_tuning, logs, media, serve, serve_delayed};
use common::{serve_stamped, test_net};
use streamshelf_lib::db::{channels, sources};
use streamshelf_lib::models::channel::HealthStatus;
use streamshelf_lib::models::health::{FailureKind, HealthFilter, HealthReason};
use streamshelf_lib::models::scan::{
    NOTICE_NOTHING_DUE, NOTICE_OFFLINE, NOTICE_STOPPED, ScanOutcome, ScanPhase, ScanState,
    ScanStatus, ScanTrigger,
};
use wiremock::MockServer;

const OLD: &str = "2000-01-01T00:00:00.000Z";

fn ts() -> Vec<u8> {
    media("ts_two_packets.bin")
}

async fn wait(env: &Env) -> ScanStatus {
    tokio::time::timeout(Duration::from_secs(60), env.state.scans().wait_idle())
        .await
        .expect("the scan ends");
    env.state.scans().status()
}

async fn scan_as(env: &Env, rec: &Arc<Recording>, trigger: ScanTrigger, force: bool) -> ScanStatus {
    env.state
        .scans()
        .start(trigger, force, rec.clone())
        .unwrap();
    wait(env).await
}

async fn scan(env: &Env, force: bool) -> ScanStatus {
    scan_as(env, &Recording::new(), ScanTrigger::Manual, force).await
}

async fn paths(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| r.url.path().to_owned())
        .collect()
}

fn scans_rows(env: &Env) -> i64 {
    env.count("SELECT COUNT(*) FROM scans")
}

fn source_id(env: &Env) -> String {
    env.sql(|c| {
        c.query_row("SELECT id FROM sources", [], |r| r.get(0))
            .unwrap()
    })
}

// ---------------------------------------------------------------- T019 (US1)

#[tokio::test(flavor = "multi_thread")]
async fn forced_manual_scan_stores_results() {
    let server = MockServer::start().await;
    serve(&server, "/ok.ts", 200, ts()).await;
    serve(&server, "/gone.ts", 404, Vec::new()).await;
    let env = env();
    env.add_playlist(
        "p.m3u",
        &[
            ("Good", &at(&server, "a.test", "/ok.ts")),
            ("Gone", &at(&server, "b.test", "/gone.ts")),
        ],
    );

    let status = scan(&env, true).await;
    assert_eq!(status.state, ScanState::Idle);
    assert_eq!(status.notice, None);
    let last = status.last_scan.unwrap();
    assert_eq!(last.outcome, ScanOutcome::Finished);
    assert_eq!((last.checked, last.healthy, last.unavailable), (2, 1, 1));

    assert_eq!(
        env.health(),
        [
            (
                "Gone".to_owned(),
                "unavailable".to_owned(),
                Some(HealthReason::NotFound.as_db().to_owned()),
                Some(FailureKind::Confirmed.as_db().to_owned()),
                true
            ),
            ("Good".to_owned(), "healthy".to_owned(), None, None, true),
        ]
    );
    assert_eq!(env.count("SELECT COUNT(*) FROM health_checks"), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn same_stream_in_two_sources_is_checked_once() {
    let server = MockServer::start().await;
    serve(&server, "/shared.ts", 200, ts()).await;
    let env = env();
    let url = at(&server, "a.test", "/shared.ts");
    env.add_playlist("one.m3u", &[("One", &url)]);
    env.add_playlist("two.m3u", &[("Two", &url)]);

    let status = scan(&env, true).await;
    assert_eq!(paths(&server).await.len(), 1, "FR-021");
    assert_eq!(status.last_scan.unwrap().checked, 1);
    assert_eq!(env.health_of("One").0, "healthy");
    assert_eq!(env.health_of("Two").0, "healthy");
    assert_eq!(env.count("SELECT COUNT(*) FROM health_checks"), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn host_never_gets_more_than_two_concurrent_or_closer_than_half_a_second() {
    let server = MockServer::start().await;
    let delay = Duration::from_millis(1200);
    let arrivals = serve_stamped(&server, ts(), delay).await;
    let env = env_with(test_net(Duration::from_millis(500)), fast_tuning());
    let entries: Vec<(String, String)> = (0..5)
        .map(|i| (format!("S{i}"), at(&server, "a.test", &format!("/s{i}.ts"))))
        .collect();
    let refs: Vec<(&str, &str)> = entries
        .iter()
        .map(|(n, u)| (n.as_str(), u.as_str()))
        .collect();
    env.add_playlist("p.m3u", &refs);

    scan(&env, true).await;
    let mut starts: Vec<Instant> = arrivals.lock().unwrap().iter().map(|(t, _)| *t).collect();
    starts.sort();
    assert_eq!(starts.len(), 5);
    let tolerance = Duration::from_millis(60);
    for w in starts.windows(2) {
        assert!(
            w[1] - w[0] + tolerance >= Duration::from_millis(500),
            "SC-006 spacing"
        );
    }
    // With two in flight, a third request waits for one of them to finish.
    for i in 2..starts.len() {
        assert!(
            starts[i] - starts[i - 2] + tolerance >= delay,
            "SC-006: at most two concurrent requests per host"
        );
    }
}

/// 004 validation M1: channels queued behind other checks of the same busy server are not
/// marked Unstable (slow) or timed out because of the wait.
#[tokio::test(flavor = "multi_thread")]
async fn waiting_for_a_busy_server_is_not_slowness() {
    let server = MockServer::start().await;
    // Each answer takes 0.4 s; at most 2 checks of the server run at once, so the last of 12
    // would start about 2 s after the first.
    serve_stamped(&server, ts(), Duration::from_millis(400)).await;
    let env = env();
    env.set("network_timeout_secs", "2"); // slow above 1 s, time limit 4 s
    env.set("max_concurrent_checks", "12");
    let entries: Vec<(String, String)> = (0..12)
        .map(|i| {
            (
                format!("Q{i:02}"),
                at(&server, "a.test", &format!("/q{i}.ts")),
            )
        })
        .collect();
    let refs: Vec<(&str, &str)> = entries
        .iter()
        .map(|(n, u)| (n.as_str(), u.as_str()))
        .collect();
    env.add_playlist("busy.m3u", &refs);

    let status = scan(&env, true).await;
    let summary = status.last_scan.expect("a summary");
    assert_eq!(summary.checked, 12);
    assert_eq!(
        (summary.healthy, summary.degraded, summary.unavailable),
        (12, 0, 0),
        "queuing for the server is not counted"
    );
    let slowest: i64 = env.sql(|c| {
        c.query_row("SELECT max(duration_ms) FROM health_checks", [], |r| {
            r.get(0)
        })
        .unwrap()
    });
    assert!(slowest < 1000, "each check's own time only: {slowest} ms");
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrency_respects_setting() {
    let server = MockServer::start().await;
    let delay = Duration::from_millis(400);
    let arrivals = serve_stamped(&server, ts(), delay).await;
    let env = env();
    env.add_playlist(
        "p.m3u",
        &[
            ("A", &at(&server, "a.test", "/a.ts")),
            ("B", &at(&server, "b.test", "/b.ts")),
            ("C", &at(&server, "c.test", "/c.ts")),
        ],
    );

    env.set("max_concurrent_checks", "1");
    scan(&env, true).await;
    let mut one: Vec<Instant> = arrivals.lock().unwrap().drain(..).map(|(t, _)| t).collect();
    one.sort();
    for w in one.windows(2) {
        assert!(
            w[1] - w[0] + Duration::from_millis(60) >= delay,
            "one at a time"
        );
    }

    env.set("max_concurrent_checks", "3");
    scan(&env, true).await;
    let mut three: Vec<Instant> = arrivals.lock().unwrap().drain(..).map(|(t, _)| t).collect();
    three.sort();
    assert_eq!(three.len(), 3);
    assert!(three[2] - three[0] < delay, "all three together");
}

#[tokio::test(flavor = "multi_thread")]
async fn history_is_pruned_to_20_rows() {
    let server = MockServer::start().await;
    serve(&server, "/ok.ts", 200, ts()).await;
    let env = env();
    env.add_playlist("p.m3u", &[("Only", &at(&server, "a.test", "/ok.ts"))]);
    // An old row is pruned by age as soon as the channel is checked again.
    let id = env.id_of("Only");
    env.sql(|c| {
        c.execute(
            "INSERT INTO health_checks (channel_id, checked_at, status, duration_ms)
             VALUES (?1, ?2, 'healthy', 5)",
            [&id, OLD],
        )
        .unwrap()
    });
    for _ in 0..22 {
        scan(&env, true).await;
    }
    assert_eq!(env.count("SELECT COUNT(*) FROM health_checks"), 20);
    assert_eq!(
        env.count(&format!(
            "SELECT COUNT(*) FROM health_checks WHERE checked_at = '{OLD}'"
        )),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn checking_is_never_stored() {
    let server = MockServer::start().await;
    serve_delayed(&server, "/slow.ts", ts(), Duration::from_millis(1000)).await;
    let env = env();
    env.add_playlist("p.m3u", &[("Slow", &at(&server, "a.test", "/slow.ts"))]);
    let rec = Recording::new();
    env.state
        .scans()
        .start(ScanTrigger::Manual, true, rec.clone())
        .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        env.count("SELECT COUNT(*) FROM channels WHERE health_status <> 'unknown'"),
        0
    );
    assert!(
        rec.updates
            .lock()
            .unwrap()
            .iter()
            .any(|u| u.health == HealthStatus::Checking),
        "the UI was told the channel is being checked"
    );
    wait(&env).await;
    assert_eq!(
        env.count("SELECT COUNT(*) FROM channels WHERE health_status = 'checking'"),
        0
    );
    assert_eq!(
        env.count("SELECT COUNT(*) FROM health_checks WHERE status = 'checking'"),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn no_requests_besides_checks() {
    let server = MockServer::start().await;
    serve(&server, "/live.ts", 200, ts()).await;
    let env = env();
    let logo = at(&server, "a.test", "/logo.png");
    let stream = at(&server, "a.test", "/live.ts");
    env.add_m3u(
        "p.m3u",
        &format!("#EXTM3U\n#EXTINF:-1 tvg-logo=\"{logo}\",With Logo\n{stream}\n"),
    );
    scan(&env, true).await;
    assert_eq!(
        paths(&server).await,
        ["/live.ts"],
        "FR-037: no logo requests"
    );
}

// ---------------------------------------------------------------- T034 (US2)

#[tokio::test(flavor = "multi_thread")]
async fn nothing_due_means_no_requests() {
    let server = MockServer::start().await;
    serve(&server, "/ok.ts", 200, ts()).await;
    let env = env();
    env.add_playlist("p.m3u", &[("Ok", &at(&server, "a.test", "/ok.ts"))]);
    scan(&env, true).await;
    let before = paths(&server).await.len();

    let status = scan(&env, false).await;
    assert_eq!(status.notice.as_deref(), Some(NOTICE_NOTHING_DUE));
    assert_eq!(paths(&server).await.len(), before, "SC-007");
    assert_eq!(status.last_scan.unwrap().checked, 0);
}

// "All channels were checked recently." describes the last check; once sources change (a new
// or turned-on source may bring channels that are due), it no longer holds and is cleared.
// Other notices stay. Found during 008 manual check H2.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_due_is_cleared_when_sources_change() {
    let server = MockServer::start().await;
    serve(&server, "/ok.ts", 200, ts()).await;
    let env = env();
    env.add_playlist("p.m3u", &[("Ok", &at(&server, "a.test", "/ok.ts"))]);
    scan(&env, true).await;
    let status = scan(&env, false).await;
    assert_eq!(status.notice.as_deref(), Some(NOTICE_NOTHING_DUE));

    env.state.scans().sources_changed();
    let status = env.state.scans().status();
    assert_eq!(status.notice, None);
    assert_eq!(status.state, ScanState::Idle);
    assert!(
        status.last_scan.is_some(),
        "the last check's summary is kept"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_due_channels_are_checked() {
    let server = MockServer::start().await;
    serve(&server, "/one.ts", 200, ts()).await;
    serve(&server, "/two.ts", 200, ts()).await;
    let env = env();
    env.add_playlist(
        "p.m3u",
        &[
            ("One", &at(&server, "a.test", "/one.ts")),
            ("Two", &at(&server, "a.test", "/two.ts")),
        ],
    );
    scan(&env, true).await;
    server.reset().await;
    serve(&server, "/one.ts", 200, ts()).await;
    serve(&server, "/two.ts", 200, ts()).await;
    env.sql(|c| {
        c.execute(
            "UPDATE channels SET last_checked_at = ?1 WHERE name = 'One'",
            [OLD],
        )
        .unwrap()
    });

    let status = scan(&env, false).await;
    assert_eq!(paths(&server).await, ["/one.ts"]);
    assert_eq!(status.last_scan.unwrap().checked, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_ends_within_five_seconds_and_keeps_results() {
    let server = MockServer::start().await;
    serve(&server, "/fast.ts", 200, ts()).await;
    for i in 0..4 {
        serve_delayed(
            &server,
            &format!("/slow{i}.ts"),
            ts(),
            Duration::from_secs(30),
        )
        .await;
    }
    let env = env();
    let mut entries = vec![("Fast".to_owned(), at(&server, "a.test", "/fast.ts"))];
    for (i, host) in ["b.test", "c.test", "d.test", "e.test"].iter().enumerate() {
        entries.push((
            format!("Slow{i}"),
            at(&server, host, &format!("/slow{i}.ts")),
        ));
    }
    let refs: Vec<(&str, &str)> = entries
        .iter()
        .map(|(n, u)| (n.as_str(), u.as_str()))
        .collect();
    env.add_playlist("p.m3u", &refs);

    let rec = Recording::new();
    env.state
        .scans()
        .start(ScanTrigger::Manual, true, rec.clone())
        .unwrap();
    tokio::time::sleep(Duration::from_millis(700)).await;
    let stopping = env.state.scans().cancel(rec.as_ref());
    assert_eq!(stopping.state, ScanState::Stopping);
    let asked = Instant::now();
    let status = wait(&env).await;
    assert!(asked.elapsed() < Duration::from_secs(5), "SC-005");

    assert_eq!(status.notice.as_deref(), Some(NOTICE_STOPPED));
    assert_eq!(status.last_scan.unwrap().outcome, ScanOutcome::Stopped);
    assert_eq!(
        env.health_of("Fast").0,
        "healthy",
        "results so far are kept"
    );
    for i in 0..4 {
        assert_eq!(
            env.health_of(&format!("Slow{i}")),
            ("unknown".to_owned(), None)
        );
    }
    // Channels shown as checking were told their stored health again.
    let updates = rec.updates.lock().unwrap();
    let slow_id = env.id_of("Slow0");
    let last = updates
        .iter()
        .rev()
        .find(|u| u.channel_id == slow_id)
        .unwrap();
    assert_eq!(last.health, HealthStatus::Unknown);
}

#[tokio::test(flavor = "multi_thread")]
async fn second_start_returns_running_status() {
    let server = MockServer::start().await;
    serve_delayed(&server, "/slow.ts", ts(), Duration::from_secs(30)).await;
    let env = env();
    env.add_playlist("p.m3u", &[("Slow", &at(&server, "a.test", "/slow.ts"))]);
    let rec = Recording::new();
    let first = env
        .state
        .scans()
        .start(ScanTrigger::Manual, true, rec.clone())
        .unwrap();
    let second = env
        .state
        .scans()
        .start(ScanTrigger::Manual, true, rec.clone())
        .unwrap();
    assert_eq!(second.state, ScanState::Running);
    assert_eq!(second.started_at, first.started_at);
    env.state.scans().cancel(rec.as_ref());
    wait(&env).await;
    assert_eq!(scans_rows(&env), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn startup_request_runs_once_per_process() {
    let server = MockServer::start().await;
    serve(&server, "/ok.ts", 200, ts()).await;
    let env = env();
    env.add_playlist("p.m3u", &[("Ok", &at(&server, "a.test", "/ok.ts"))]);
    let rec = Recording::new();

    let first = env
        .state
        .scans()
        .start(ScanTrigger::Startup, false, rec.clone())
        .unwrap();
    assert_eq!(first.state, ScanState::Running);
    wait(&env).await;
    let again = env
        .state
        .scans()
        .start(ScanTrigger::Startup, false, rec.clone())
        .unwrap();
    assert_eq!(again.state, ScanState::Idle);
    wait(&env).await;
    assert_eq!(scans_rows(&env), 1);

    // A manual scan is still possible.
    scan(&env, true).await;
    assert_eq!(scans_rows(&env), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn startup_request_ignored_when_scan_on_startup_off() {
    let server = MockServer::start().await;
    serve(&server, "/ok.ts", 200, ts()).await;
    let env = env();
    env.add_playlist("p.m3u", &[("Ok", &at(&server, "a.test", "/ok.ts"))]);
    env.set("scan_on_startup", "false");
    let status = env
        .state
        .scans()
        .start(ScanTrigger::Startup, false, Recording::new())
        .unwrap();
    assert_eq!(status.state, ScanState::Idle);
    wait(&env).await;
    assert_eq!(scans_rows(&env), 0);
    assert!(paths(&server).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_scan_changes_no_health() {
    let env = env();
    // Names the test resolver does not know: every check fails with a DNS error.
    env.add_playlist(
        "p.m3u",
        &[
            ("One", "http://gone1.test/live.m3u8"),
            ("Two", "http://gone2.test/live.m3u8"),
            ("Three", "http://gone3.test/live.m3u8"),
        ],
    );
    env.sql(|c| {
        c.execute(
            "UPDATE channels SET health_status = 'healthy', last_checked_at = ?1",
            [OLD],
        )
        .unwrap()
    });

    let status = scan(&env, true).await;
    assert_eq!(status.notice.as_deref(), Some(NOTICE_OFFLINE));
    assert_eq!(status.last_scan.unwrap().outcome, ScanOutcome::Offline);
    for name in ["One", "Two", "Three"] {
        assert_eq!(env.health_of(name), ("healthy".to_owned(), None), "SC-009");
    }
    assert_eq!(env.count("SELECT COUNT(*) FROM health_checks"), 0);
    assert_eq!(
        env.count(&format!(
            "SELECT COUNT(*) FROM channels WHERE last_checked_at = '{OLD}'"
        )),
        3
    );
}

/// 25 due channels on 25 servers that do not exist, plus one channel that is not due and was
/// Working a moment ago at `probe_url`.
fn dead_servers_and_one_recent(env: &Env, probe_url: &str) {
    let dead: Vec<(String, String)> = (0..25)
        .map(|i| {
            (
                format!("Dead{i:02}"),
                format!("http://gone{i:02}.test/live.m3u8"),
            )
        })
        .collect();
    let mut entries: Vec<(&str, &str)> =
        dead.iter().map(|(n, u)| (n.as_str(), u.as_str())).collect();
    entries.push(("Recent", probe_url));
    env.add_playlist("p.m3u", &entries);
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    env.sql(|c| {
        c.execute(
            "UPDATE channels SET health_status = 'healthy', last_checked_at = ?1
             WHERE name = 'Recent'",
            [now],
        )
        .unwrap()
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn dead_servers_first_are_not_mistaken_for_offline() {
    let server = MockServer::start().await;
    serve(&server, "/recent.ts", 200, ts()).await;
    let env = env();
    dead_servers_and_one_recent(&env, &at(&server, "a.test", "/recent.ts"));

    let status = scan(&env, false).await;
    let last = status.last_scan.unwrap();
    assert_eq!(
        last.outcome,
        ScanOutcome::Finished,
        "FR-017: a Working channel answered"
    );
    assert_eq!(status.notice, None);
    assert_eq!(last.checked, 25);
    assert_eq!(
        env.count("SELECT COUNT(*) FROM channels WHERE health_status = 'unavailable'"),
        25
    );
    // The probe was asked once and its result was not stored.
    assert_eq!(paths(&server).await, ["/recent.ts"]);
    assert_eq!(
        env.count(
            "SELECT COUNT(*) FROM health_checks h JOIN channels c ON c.id = h.channel_id
             WHERE c.name = 'Recent'"
        ),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_when_recent_working_channels_also_fail() {
    let env = env();
    dead_servers_and_one_recent(&env, "http://gone-too.test/recent.ts");

    let status = scan(&env, false).await;
    assert_eq!(status.notice.as_deref(), Some(NOTICE_OFFLINE));
    assert_eq!(status.last_scan.unwrap().outcome, ScanOutcome::Offline);
    assert_eq!(env.count("SELECT COUNT(*) FROM health_checks"), 0, "SC-009");
    assert_eq!(
        env.count("SELECT COUNT(*) FROM channels WHERE health_status = 'unknown'"),
        25
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn blocked_addresses_do_not_hide_a_lost_connection() {
    let env = env();
    // A blocked address is refused without any request, so it proves nothing about the
    // connection; the other checks all fail to resolve.
    env.add_playlist(
        "p.m3u",
        &[
            ("Local", "http://private.test/live.m3u8"),
            ("One", "http://gone1.test/live.m3u8"),
            ("Two", "http://gone2.test/live.m3u8"),
        ],
    );
    env.sql(|c| {
        c.execute(
            "UPDATE channels SET health_status = 'healthy', last_checked_at = ?1",
            [OLD],
        )
        .unwrap()
    });

    let status = scan(&env, true).await;
    assert_eq!(status.last_scan.unwrap().outcome, ScanOutcome::Offline);
    assert_eq!(env.count("SELECT COUNT(*) FROM health_checks"), 0, "SC-009");
    for name in ["Local", "One", "Two"] {
        assert_eq!(env.health_of(name), ("healthy".to_owned(), None));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_blocked_addresses_are_recorded_normally() {
    let env = env();
    env.add_playlist("p.m3u", &[("Local", "http://private.test/live.m3u8")]);

    let status = scan(&env, true).await;
    assert_eq!(status.last_scan.unwrap().outcome, ScanOutcome::Finished);
    assert_eq!(
        env.health_of("Local"),
        ("unavailable".to_owned(), Some("blocked_address".to_owned()))
    );
}

/// A source of slow channels and a scan in progress.
async fn slow_scan(server: &MockServer, n: usize) -> (Env, String) {
    serve_stamped(server, ts(), Duration::from_millis(1200)).await;
    let env = env();
    let entries: Vec<(String, String)> = (0..n)
        .map(|i| (format!("Ch{i}"), at(server, "a.test", &format!("/c{i}.ts"))))
        .collect();
    let refs: Vec<(&str, &str)> = entries
        .iter()
        .map(|(n, u)| (n.as_str(), u.as_str()))
        .collect();
    env.add_playlist("p.m3u", &refs);
    let id = source_id(&env);
    env.state
        .scans()
        .start(ScanTrigger::Manual, true, Recording::new())
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    (env, id)
}

#[tokio::test(flavor = "multi_thread")]
async fn source_disabled_mid_scan_is_not_updated() {
    let server = MockServer::start().await;
    let (env, id) = slow_scan(&server, 2).await;
    env.sql(|c| sources::set_enabled(c, &id, false).unwrap());
    let status = wait(&env).await;
    assert_eq!(status.last_scan.unwrap().outcome, ScanOutcome::Finished);
    for name in ["Ch0", "Ch1"] {
        assert_eq!(env.health_of(name), ("unknown".to_owned(), None), "FR-020");
    }
    assert_eq!(env.count("SELECT COUNT(*) FROM health_checks"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn source_removed_mid_scan_is_skipped() {
    let server = MockServer::start().await;
    let (env, id) = slow_scan(&server, 2).await;
    env.sql(|c| sources::remove(c, &id).unwrap());
    let status = wait(&env).await;
    let last = status.last_scan.unwrap();
    assert_eq!(last.outcome, ScanOutcome::Finished);
    assert_eq!(last.checked, 0);
    assert_eq!(env.count("SELECT COUNT(*) FROM channels"), 0);
    assert_eq!(env.count("SELECT COUNT(*) FROM health_checks"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn source_updated_mid_scan_keeps_new_channels_unchecked() {
    let server = MockServer::start().await;
    let (env, id) = slow_scan(&server, 2).await;
    let c0 = at(&server, "a.test", "/c0.ts");
    let c1 = at(&server, "a.test", "/c1.ts");
    let new = at(&server, "a.test", "/new.ts");
    env.update_playlist(
        &id,
        "p2.m3u",
        &[("Ch0", &c0), ("Ch1", &c1), ("Added", &new)],
    );
    wait(&env).await;
    for name in ["Ch0", "Ch1"] {
        assert_ne!(env.health_of(name).0, "unknown", "{name} was checked");
    }
    assert_eq!(env.health_of("Added"), ("unknown".to_owned(), None));
    let added = env.id_of("Added");
    assert_eq!(
        env.count(&format!(
            "SELECT COUNT(*) FROM channels WHERE id = '{added}' AND last_checked_at IS NULL"
        )),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn stored_health_pages_load_quickly() {
    let env = env();
    let mut text = String::from("#EXTM3U\n");
    for i in 0..10_000 {
        text.push_str(&format!(
            "#EXTINF:-1,Channel {i:05}\nhttp://h{}.example/live{i}.m3u8\n",
            i % 97
        ));
    }
    let source = env.add_m3u("big.m3u", &text);
    assert_eq!(source.channel_count, 10_000);
    env.sql(|c| {
        c.execute(
            "UPDATE channels SET
                 last_checked_at = '2026-01-01T00:00:00.000Z',
                 health_status = CASE rowid % 3 WHEN 0 THEN 'healthy'
                                                WHEN 1 THEN 'degraded' ELSE 'unavailable' END,
                 last_error = CASE rowid % 3 WHEN 1 THEN 'slow'
                                             WHEN 2 THEN 'not_found' END,
                 failure_kind = CASE rowid % 3 WHEN 2 THEN 'confirmed' END",
            [],
        )
        .unwrap()
    });

    env.sql(|c| {
        let started = Instant::now();
        let list = sources::list(c).unwrap();
        let listed = started.elapsed();
        let totals = list[0].health_totals;
        assert_eq!(
            totals.healthy + totals.degraded + totals.unavailable + totals.unknown,
            10_000
        );
        let started = Instant::now();
        let page = channels::page(c, &source.id, 0, 100, HealthFilter::Playable).unwrap();
        let paged = started.elapsed();
        assert_eq!(page.items.len(), 100);
        assert!(
            listed < Duration::from_millis(250),
            "list_sources took {listed:?}"
        );
        assert!(
            paged < Duration::from_millis(250),
            "first page took {paged:?}"
        );
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_row_records_outcome_and_counts() {
    let server = MockServer::start().await;
    serve(&server, "/ok1.ts", 200, ts()).await;
    serve(&server, "/ok2.ts", 200, ts()).await;
    serve(&server, "/gone.ts", 404, Vec::new()).await;
    let env = env();
    env.add_playlist(
        "p.m3u",
        &[
            ("Ok1", &at(&server, "a.test", "/ok1.ts")),
            ("Ok2", &at(&server, "b.test", "/ok2.ts")),
            ("Gone", &at(&server, "c.test", "/gone.ts")),
        ],
    );
    let status = scan(&env, true).await;
    let row: (String, Option<String>, String, i64, i64, i64, i64) = env.sql(|c| {
        c.query_row(
            "SELECT trigger, ended_at, outcome, checked, healthy, degraded, unavailable
             FROM scans",
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .unwrap()
    });
    assert_eq!(row.0, "manual");
    assert!(row.1.is_some());
    assert_eq!(
        (row.2.as_str(), row.3, row.4, row.5, row.6),
        ("finished", 3, 2, 0, 1)
    );
    let last = status.last_scan.unwrap();
    assert_eq!(last.trigger, ScanTrigger::Manual);
    assert_eq!((last.checked, last.healthy, last.unavailable), (3, 2, 1));
    assert!(last.ended_at.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn progress_events_about_once_per_second() {
    let server = MockServer::start().await;
    serve_delayed(&server, "/slow.ts", ts(), Duration::from_millis(3600)).await;
    let env = env();
    env.add_playlist("p.m3u", &[("Slow", &at(&server, "a.test", "/slow.ts"))]);
    let rec = Recording::new();
    scan_as(&env, &rec, ScanTrigger::Manual, true).await;

    let statuses = rec.statuses.lock().unwrap();
    let progress: Vec<_> = statuses
        .iter()
        .filter(|(_, s)| s.state == ScanState::Running && s.phase == Some(ScanPhase::Checking))
        .map(|(t, _)| *t)
        .collect();
    assert!(progress.len() >= 3, "{} progress events", progress.len());
    for w in progress.windows(2) {
        let gap = w[1] - w[0];
        assert!(
            gap >= Duration::from_millis(900) && gap <= Duration::from_millis(1500),
            "gap {gap:?}"
        );
    }
    assert_eq!(statuses.last().unwrap().1.state, ScanState::Idle);
}

#[tokio::test(flavor = "multi_thread")]
async fn logs_contain_no_stream_addresses() {
    let server = MockServer::start().await;
    serve(&server, "/tok-9f3k2/live.ts", 200, ts()).await;
    serve(&server, "/tok-9f3k2/gone.ts", 404, Vec::new()).await;
    let env = env();
    env.add_playlist(
        "p.m3u",
        &[
            ("Ok", &at(&server, "a.test", "/tok-9f3k2/live.ts?key=zz81q")),
            (
                "Gone",
                &at(&server, "b.test", "/tok-9f3k2/gone.ts?key=zz81q"),
            ),
        ],
    );
    scan(&env, true).await;
    env.state
        .scans()
        .check_channel(&env.id_of("Gone"), &*Recording::new())
        .await
        .unwrap();

    let logs = logs();
    assert!(
        logs.iter().any(|l| l.contains("scan ended")),
        "logs are captured"
    );
    for line in &logs {
        assert!(
            !line.contains("tok-9f3k2") && !line.contains("zz81q"),
            "SC-008: {line}"
        );
    }
}

// ---------------------------------------------------------------- T042 (US3)

#[tokio::test(flavor = "multi_thread")]
async fn check_channel_updates_one_channel() {
    let server = MockServer::start().await;
    serve(&server, "/one.ts", 200, ts()).await;
    serve(&server, "/two.ts", 200, ts()).await;
    let env = env();
    env.add_playlist(
        "p.m3u",
        &[
            ("One", &at(&server, "a.test", "/one.ts")),
            ("Two", &at(&server, "a.test", "/two.ts")),
        ],
    );
    let rec = Recording::new();
    let detail = env
        .state
        .scans()
        .check_channel(&env.id_of("One"), rec.as_ref())
        .await
        .unwrap();
    assert_eq!(detail.summary.health_status, HealthStatus::Healthy);
    assert!(detail.summary.last_checked_at.is_some());
    assert_eq!(detail.recent_checks.len(), 1);
    assert_eq!(env.health_of("Two"), ("unknown".to_owned(), None));
    assert_eq!(paths(&server).await, ["/one.ts"]);
    let updates = rec.updates.lock().unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].channel_id, env.id_of("One"));
    assert_eq!(scans_rows(&env), 0, "a single check is not a scan");
}

#[tokio::test(flavor = "multi_thread")]
async fn check_channel_works_during_scan() {
    let server = MockServer::start().await;
    serve_delayed(&server, "/slow.ts", ts(), Duration::from_secs(30)).await;
    serve(&server, "/fast.ts", 200, ts()).await;
    let env = env();
    env.set("max_concurrent_checks", "1");
    env.add_playlist("slow.m3u", &[("Slow", &at(&server, "a.test", "/slow.ts"))]);
    let rec = Recording::new();
    env.state
        .scans()
        .start(ScanTrigger::Manual, true, rec.clone())
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    env.add_playlist("fast.m3u", &[("Fast", &at(&server, "b.test", "/fast.ts"))]);

    let started = Instant::now();
    let detail = env
        .state
        .scans()
        .check_channel(&env.id_of("Fast"), rec.as_ref())
        .await
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(detail.summary.health_status, HealthStatus::Healthy);
    assert!(
        env.state.scans().is_running(),
        "FR-025: the scan keeps going"
    );
    env.state.scans().cancel(rec.as_ref());
    wait(&env).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn check_channel_on_disabled_source_is_rejected() {
    let server = MockServer::start().await;
    serve(&server, "/ok.ts", 200, ts()).await;
    let env = env();
    let source = env.add_playlist("p.m3u", &[("Ok", &at(&server, "a.test", "/ok.ts"))]);
    env.sql(|c| sources::set_enabled(c, &source.id, false).unwrap());
    let result = env
        .state
        .scans()
        .check_channel(&env.id_of("Ok"), &*Recording::new())
        .await;
    assert!(result.is_err());
    assert!(paths(&server).await.is_empty());
    assert_eq!(env.health_of("Ok"), ("unknown".to_owned(), None));
}

#[tokio::test(flavor = "multi_thread")]
async fn detail_has_next_check_and_last_five_checks() {
    let server = MockServer::start().await;
    serve(&server, "/ok.ts", 200, ts()).await;
    let env = env();
    let source = env.add_playlist("p.m3u", &[("Ok", &at(&server, "a.test", "/ok.ts"))]);
    let id = env.id_of("Ok");

    let before = env.sql(|c| channels::detail(c, &id).unwrap());
    assert!(before.next_check_at.is_some(), "never checked: due now");
    assert!(before.recent_checks.is_empty());

    let mut detail = None;
    for _ in 0..7 {
        detail = Some(
            env.state
                .scans()
                .check_channel(&id, &*Recording::new())
                .await
                .unwrap(),
        );
    }
    let detail = detail.unwrap();
    assert_eq!(detail.recent_checks.len(), 5);
    assert!(
        detail
            .recent_checks
            .windows(2)
            .all(|w| w[0].checked_at >= w[1].checked_at),
        "newest first"
    );
    let next = detail.next_check_at.clone().unwrap();
    assert!(next > detail.summary.last_checked_at.clone().unwrap());

    env.sql(|c| sources::set_enabled(c, &source.id, false).unwrap());
    let off = env.sql(|c| channels::detail(c, &id).unwrap());
    assert_eq!(
        off.next_check_at, None,
        "no next check while the source is off"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_changes_apply_to_next_scan() {
    let server = MockServer::start().await;
    serve_delayed(&server, "/slow.ts", ts(), Duration::from_millis(3000)).await;
    let env = env();
    env.add_playlist("p.m3u", &[("Slow", &at(&server, "a.test", "/slow.ts"))]);

    env.set("network_timeout_secs", "2");
    scan(&env, true).await;
    assert_eq!(
        env.health_of("Slow"),
        (
            "unavailable".to_owned(),
            Some(HealthReason::Timeout.as_db().to_owned())
        )
    );

    env.set("network_timeout_secs", "10");
    scan(&env, true).await;
    let (status, reason) = env.health_of("Slow");
    assert_eq!(status, "degraded");
    assert_ne!(reason.as_deref(), Some(HealthReason::Timeout.as_db()));
    // Concurrency changes are covered by `concurrency_respects_setting`.
}

/// 004 T008: data-model.md `Channel.recentOk` and `Channel.recentTotal` follow the kept
/// history: Working and Unstable count as ok, and pruning to 20 checks lowers the total.
#[test]
fn recording_results_keeps_success_counters() {
    use common::Check;
    let env = common::env();
    env.add_playlist(
        "c.m3u",
        &[
            ("Counter", "https://counter.invalid/live.m3u8"),
            ("Pruned", "https://pruned.invalid/live.m3u8"),
        ],
    );
    let counters = |name: &str| -> (i64, i64) {
        env.sql(|c| {
            c.query_row(
                "SELECT recent_ok, recent_total FROM channels WHERE name = ?1",
                [name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        })
    };
    assert_eq!(counters("Counter"), (0, 0));
    env.record_history(
        &env.id_of("Counter"),
        &[Check::Ok, Check::Slow, Check::Fail],
    );
    assert_eq!(counters("Counter"), (2, 3), "Unstable counts as ok");

    // 21 checks, oldest first: the Ok is pruned, the Slow and 19 Fails are kept.
    let mut checks = vec![Check::Ok, Check::Slow];
    checks.extend([Check::Fail; 19]);
    env.record_history(&env.id_of("Pruned"), &checks);
    assert_eq!(counters("Pruned"), (1, 20), "history is pruned to 20");
}

// ---------------------------------------------------------------- 007 T014 (US2)
// Scans across network loss and sleep (007 research.md R6, data-model.md "Scan results across
// gaps").

const HOSTS: [&str; 5] = ["a.test", "b.test", "c.test", "d.test", "e.test"];

/// `n` channels spread over the five test hosts, all on `server`.
fn spread_channels(env: &Env, server: &MockServer, n: usize) {
    let entries: Vec<(String, String)> = (0..n)
        .map(|i| {
            (
                format!("Ch{i:03}"),
                at(server, HOSTS[i % HOSTS.len()], &format!("/c{i}.ts")),
            )
        })
        .collect();
    let refs: Vec<(&str, &str)> = entries
        .iter()
        .map(|(n, u)| (n.as_str(), u.as_str()))
        .collect();
    env.add_playlist("p.m3u", &refs);
}

/// A forced scan of 80 channels whose server shuts down once 25 results are stored. A
/// non-pooled server is used because dropping it really closes the port.
async fn lose_network_mid_scan() -> (Env, Arc<Recording>) {
    let server = MockServer::builder().start().await;
    serve_stamped(&server, ts(), Duration::from_millis(300)).await;
    let env = env();
    spread_channels(&env, &server, 80);
    let rec = Recording::new();
    env.state
        .scans()
        .start(ScanTrigger::Manual, true, rec.clone())
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while env.state.scans().status().checked < 25 {
        assert!(Instant::now() < deadline, "25 results stored in time");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(server);
    wait(&env).await;
    (env, rec)
}

#[tokio::test(flavor = "multi_thread")]
async fn network_loss_mid_scan_ends_offline_without_failures() {
    let (env, _rec) = lose_network_mid_scan().await;
    let last = env.state.scans().status().last_scan.unwrap();
    assert_eq!(last.outcome, ScanOutcome::Offline, "FR-011");
    assert_eq!(
        env.state.scans().status().notice.as_deref(),
        Some(NOTICE_OFFLINE)
    );
    assert_eq!(
        env.count("SELECT COUNT(*) FROM channels WHERE health_status = 'unavailable'"),
        0,
        "SC-007: no channel marked not working because the network went away"
    );
    let healthy = env.count("SELECT COUNT(*) FROM channels WHERE health_status = 'healthy'");
    assert!(
        healthy >= 25,
        "results before the loss are kept ({healthy})"
    );
    assert_eq!(
        env.count("SELECT COUNT(*) FROM health_checks"),
        healthy,
        "only the successes were stored"
    );
    assert_eq!(
        env.count("SELECT COUNT(*) FROM channels WHERE health_status = 'unknown'"),
        80 - healthy,
        "the rest keep their stored health"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn no_channel_left_checking() {
    let (env, rec) = lose_network_mid_scan().await;
    let mut last: std::collections::HashMap<String, HealthStatus> = Default::default();
    for u in rec.updates.lock().unwrap().iter() {
        last.insert(u.channel_id.clone(), u.health);
    }
    assert!(!last.is_empty());
    let stuck: Vec<_> = last
        .iter()
        .filter(|(_, h)| **h == HealthStatus::Checking)
        .collect();
    assert!(stuck.is_empty(), "left checking: {stuck:?}");
    assert_eq!(
        env.count("SELECT COUNT(*) FROM channels WHERE health_status = 'checking'"),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn brief_failures_mid_scan_are_kept() {
    let server = MockServer::start().await;
    serve_stamped(&server, ts(), Duration::ZERO).await;

    // Fewer than 20 failures in all, on many hosts: never a streak.
    let env = env();
    let working: Vec<(String, String)> = (0..30)
        .map(|i| {
            (
                format!("Ok{i:02}"),
                at(&server, HOSTS[i % 5], &format!("/c{i}.ts")),
            )
        })
        .collect();
    let dead: Vec<(String, String)> = (0..15)
        .map(|i| {
            (
                format!("Dead{i:02}"),
                format!("http://gone{i:02}.test/live.m3u8"),
            )
        })
        .collect();
    let refs: Vec<(&str, &str)> = working
        .iter()
        .chain(&dead)
        .map(|(n, u)| (n.as_str(), u.as_str()))
        .collect();
    env.add_playlist("p.m3u", &refs);
    let status = scan(&env, true).await;
    assert_eq!(status.last_scan.unwrap().outcome, ScanOutcome::Finished);
    assert_eq!(
        env.count("SELECT COUNT(*) FROM channels WHERE health_status = 'unavailable'"),
        15
    );
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        30,
        "no offline check ran"
    );

    // Many failures in a row, but all on one host: ordinary dead streams.
    let server = MockServer::start().await;
    serve_stamped(&server, ts(), Duration::ZERO).await;
    let env = self::env();
    let working: Vec<(String, String)> = (0..25)
        .map(|i| {
            (
                format!("Ok{i:02}"),
                at(&server, HOSTS[i % 5], &format!("/c{i}.ts")),
            )
        })
        .collect();
    let dead: Vec<(String, String)> = (0..40)
        .map(|i| {
            (
                format!("Dead{i:02}"),
                format!("http://gone.test/live{i}.m3u8"),
            )
        })
        .collect();
    let refs: Vec<(&str, &str)> = working
        .iter()
        .chain(&dead)
        .map(|(n, u)| (n.as_str(), u.as_str()))
        .collect();
    env.add_playlist("p.m3u", &refs);
    let status = scan(&env, true).await;
    assert_eq!(status.last_scan.unwrap().outcome, ScanOutcome::Finished);
    assert_eq!(
        env.count("SELECT COUNT(*) FROM channels WHERE health_status = 'unavailable'"),
        40
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 25);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_suspended_check_is_dropped() {
    let server = MockServer::start().await;
    serve(&server, "/recent.ts", 200, ts()).await;
    serve(&server, "/quick.ts", 200, ts()).await;
    serve_delayed(&server, "/slow.ts", ts(), Duration::from_millis(1500)).await;
    serve_delayed(&server, "/slow2.ts", ts(), Duration::from_millis(1500)).await;
    serve_delayed(&server, "/slow3.ts", ts(), Duration::from_millis(1500)).await;
    let clock = streamshelf_lib::scan::WallClock::adjustable();
    let env = env_with(
        test_net(Duration::ZERO),
        streamshelf_lib::scan::ScanTuning {
            wall_clock: clock.clone(),
            ..fast_tuning()
        },
    );
    env.add_playlist(
        "p.m3u",
        &[
            ("Recent", &at(&server, "a.test", "/recent.ts")),
            ("Quick", &at(&server, "b.test", "/quick.ts")),
            ("Slow", &at(&server, "c.test", "/slow.ts")),
            ("Slow2", &at(&server, "d.test", "/slow2.ts")),
            ("Slow3", &at(&server, "e.test", "/slow3.ts")),
        ],
    );
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    env.sql(|c| {
        c.execute(
            "UPDATE channels SET health_status = 'healthy', last_checked_at = ?1
             WHERE name = 'Recent'",
            [now],
        )
        .unwrap()
    });

    env.state
        .scans()
        .start(ScanTrigger::Manual, false, Recording::new())
        .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    // The machine "sleeps" for ten minutes while Slow is being checked.
    clock.advance(Duration::from_secs(600));
    let status = wait(&env).await;

    assert_eq!(status.last_scan.unwrap().outcome, ScanOutcome::Finished);
    assert_eq!(
        env.health_of("Slow"),
        ("unknown".to_owned(), None),
        "the suspended check is dropped; the channel stays due"
    );
    assert_eq!(env.health_of("Quick").0, "healthy");
    assert_eq!(
        env.count(
            "SELECT COUNT(*) FROM health_checks h JOIN channels c ON c.id = h.channel_id
             WHERE c.name = 'Slow'"
        ),
        0
    );
    assert_eq!(
        paths(&server)
            .await
            .iter()
            .filter(|p| *p == "/recent.ts")
            .count(),
        1,
        "the connection was checked once for all the checks that spanned the suspend"
    );
    for name in ["Slow2", "Slow3"] {
        assert_eq!(env.health_of(name), ("unknown".to_owned(), None), "{name}");
    }
}

/// 007: closing the app during a scan stops it and records its end before the data store
/// closes, instead of failing its last writes.
#[tokio::test(flavor = "multi_thread")]
async fn closing_during_a_scan_records_it_as_stopped() {
    let server = MockServer::start().await;
    let (env, _id) = slow_scan(&server, 30).await;
    assert!(env.state.scans().is_running());

    let started = Instant::now();
    env.state.close();
    assert!(
        !env.state.scans().is_running(),
        "close waited for the scan to end"
    );
    assert!(started.elapsed() < Duration::from_secs(6));

    let reopened = streamshelf_lib::state::AppState::initialize_with(
        &env.dir.path().join("data"),
        "0.1.0".into(),
        Some(test_net(Duration::ZERO)),
        fast_tuning(),
    );
    let (outcome, own_end): (String, bool) = reopened
        .with_db(|c| {
            Ok(c.query_row(
                "SELECT outcome, ended_at > started_at FROM scans ORDER BY rowid DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?)
        })
        .unwrap();
    assert_eq!(outcome, "stopped");
    // An interrupted scan is closed on the next start with ended_at = started_at.
    assert!(own_end, "the scan recorded its own end");
    reopened.close();
}

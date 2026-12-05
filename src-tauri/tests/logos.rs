//! 004 T042: opt-in channel logos against a local mock server (research.md R6–R8,
//! contracts/commands.md "Logo protocol"). Local data and local servers only.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Entry, Env, at, entry, env, env_with, fast_tuning, logs, serve, test_net};
use streamshelf_lib::logos::LogoResponse;
use streamshelf_lib::logos::fetch::MAX_LOGO_BYTES;
use streamshelf_lib::models::settings::SettingsPatch;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A PNG header of the given size (enough for the signature and dimension checks).
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    b.extend_from_slice(&13u32.to_be_bytes());
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&width.to_be_bytes());
    b.extend_from_slice(&height.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    b
}

fn logos_on(env: &Env, on: bool) {
    env.state
        .update_settings(&SettingsPatch {
            show_channel_logos: Some(on),
            ..SettingsPatch::default()
        })
        .unwrap();
}

/// Import channels and return their IDs in order.
fn channels(env: &Env, entries: &[Entry]) -> Vec<String> {
    let source = env.add_library("logos.m3u", entries);
    let ids = env.ids_by_name(&source.id);
    entries
        .iter()
        .map(|e| ids[e.name.as_str()].clone())
        .collect()
}

fn one(env: &Env, logo: &str) -> String {
    channels(
        env,
        &[entry("Logo TV", "https://stream.invalid/x").logo(logo)],
    )
    .remove(0)
}

async fn get(env: &Env, id: &str) -> LogoResponse {
    env.state.logos().respond("GET", &format!("/{id}")).await
}

async fn requests(server: &MockServer) -> usize {
    server.received_requests().await.unwrap_or_default().len()
}

fn cached_rows(env: &Env) -> i64 {
    env.count("SELECT count(*) FROM logo_cache")
}

#[tokio::test(flavor = "multi_thread")]
async fn setting_off_makes_no_requests() {
    let server = MockServer::start().await;
    serve(&server, "/a.png", 200, png(64, 64)).await;
    let env = env();
    let id = one(&env, &at(&server, "a.test", "/a.png"));
    for _ in 0..3 {
        assert_eq!(get(&env, &id).await.status, 404);
    }
    assert_eq!(requests(&server).await, 0, "SC-008");
    assert_eq!(cached_rows(&env), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn served_bytes_have_the_detected_type_and_are_cached() {
    let server = MockServer::start().await;
    // The server claims HTML; only the bytes count.
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(png(64, 64))
                .insert_header("content-type", "text/html"),
        )
        .mount(&server)
        .await;
    let env = env();
    logos_on(&env, true);
    let id = one(&env, &at(&server, "a.test", "/a.png"));

    let reply = get(&env, &id).await;
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, png(64, 64));
    assert_eq!(reply.header("content-type"), Some("image/png"));
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        reply.header("cache-control"),
        Some("private, max-age=604800")
    );
    let accept = server.received_requests().await.unwrap()[0]
        .headers
        .get("accept")
        .map(|v| v.to_str().unwrap().to_owned());
    assert_eq!(accept.as_deref(), Some("image/*"));

    // Served again from the cache, without network.
    assert_eq!(get(&env, &id).await.body, png(64, 64));
    assert_eq!(requests(&server).await, 1);
    assert_eq!(cached_rows(&env), 1);
    assert_eq!(
        std::fs::read_dir(env.state.logos().dir()).unwrap().count(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn shared_logo_downloads_once() {
    let server = MockServer::start().await;
    common::serve_delayed(&server, "/s.png", png(8, 8), Duration::from_millis(300)).await;
    let env = env();
    logos_on(&env, true);
    let logo = at(&server, "a.test", "/s.png");
    let ids = channels(
        &env,
        &[
            entry("One", "https://one.invalid/x").logo(&logo),
            entry("Two", "https://two.invalid/x").logo(&logo),
        ],
    );
    let (a, b) = tokio::join!(get(&env, &ids[0]), get(&env, &ids[1]));
    assert_eq!((a.status, b.status), (200, 200));
    assert_eq!(requests(&server).await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_logos_are_remembered() {
    let server = MockServer::start().await;
    let mut too_big = png(10, 10);
    too_big.resize(MAX_LOGO_BYTES + 1, 0);
    let cases: [(&str, Vec<u8>); 5] = [
        ("/big.png", too_big),
        (
            "/logo.svg",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
        ),
        ("/page.html", b"<!DOCTYPE html><html></html>".to_vec()),
        ("/huge.png", png(5000, 5000)),
        ("/empty.png", Vec::new()),
    ];
    for (p, body) in &cases {
        Mock::given(wiremock::matchers::path(*p))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_bytes(body.clone())
                    .insert_header("content-type", "image/png"),
            )
            .mount(&server)
            .await;
    }
    serve(&server, "/missing.png", 404, Vec::new()).await;
    let env = env();
    logos_on(&env, true);
    let entries: Vec<Entry> = cases
        .iter()
        .map(|(p, _)| *p)
        .chain(["/missing.png"])
        .enumerate()
        .map(|(i, p)| {
            entry(&format!("Bad {i}"), &format!("https://bad{i}.invalid/x"))
                .logo(&at(&server, "a.test", p))
        })
        .collect();
    let ids = channels(&env, &entries);
    for id in &ids {
        assert_eq!(get(&env, id).await.status, 404);
    }
    assert_eq!(requests(&server).await, ids.len());
    // Remembered for 24 h: no new requests.
    for id in &ids {
        assert_eq!(get(&env, id).await.status, 404);
    }
    assert_eq!(requests(&server).await, ids.len());
    assert_eq!(
        env.count(
            "SELECT count(*) FROM logo_cache WHERE format IS NULL AND failed_until IS NOT NULL"
        ),
        ids.len() as i64
    );
    assert_eq!(
        std::fs::read_dir(env.state.logos().dir()).map_or(0, |d| d.count()),
        0,
        "nothing refused is stored"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn private_addresses_are_blocked_also_after_a_redirect() {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::path("/hop.png"))
        .respond_with(
            ResponseTemplate::new(302).insert_header("location", "http://private.test/x.png"),
        )
        .mount(&server)
        .await;
    let env = env();
    logos_on(&env, true);
    let ids = channels(
        &env,
        &[
            entry("Private", "https://p.invalid/x").logo("http://private.test/x.png"),
            entry("Ten", "https://t.invalid/x").logo("http://10.1.2.3/x.png"),
            entry("Hop", "https://h.invalid/x").logo(&at(&server, "a.test", "/hop.png")),
        ],
    );
    for id in &ids {
        assert_eq!(get(&env, id).await.status, 404);
    }
    assert_eq!(
        requests(&server).await,
        1,
        "only the first hop reached the server"
    );
    let log = logs().join("\n");
    assert!(log.contains("logo refused host=private.test reason=blocked"));
    assert!(log.contains("logo refused host=10.1.2.3 reason=blocked"));
    assert!(log.contains("logo refused host=a.test reason=blocked"));
}

/// Most arrivals within `window` of each other.
fn peak(times: &[Instant], window: Duration) -> usize {
    let mut sorted = times.to_vec();
    sorted.sort();
    (0..sorted.len())
        .map(|i| {
            sorted[i..]
                .iter()
                .take_while(|t| **t - sorted[i] < window)
                .count()
        })
        .max()
        .unwrap_or(0)
}

/// Request `per_host` logos from each host at once; returns the arrival times.
async fn load_many(hosts: &[&str], per_host: usize) -> Vec<Instant> {
    let server = MockServer::start().await;
    let arrivals = common::serve_stamped(&server, png(8, 8), Duration::from_millis(400)).await;
    let env = env();
    logos_on(&env, true);
    let entries: Vec<Entry> = hosts
        .iter()
        .flat_map(|h| (0..per_host).map(move |i| (*h, i)))
        .map(|(h, i)| {
            entry(&format!("{h} {i}"), &format!("https://{h}-{i}.invalid/x")).logo(&at(
                &server,
                h,
                &format!("/{i}.png"),
            ))
        })
        .collect();
    let ids = channels(&env, &entries);
    let tasks: Vec<_> = ids
        .iter()
        .map(|id| {
            let logos = Arc::clone(env.state.logos());
            let path = format!("/{id}");
            tokio::spawn(async move { logos.respond("GET", &path).await })
        })
        .collect();
    for task in tasks {
        assert_eq!(task.await.unwrap().status, 200);
    }
    let times: Vec<Instant> = arrivals.lock().unwrap().iter().map(|(t, _)| *t).collect();
    assert_eq!(times.len(), ids.len());
    times
}

#[tokio::test(flavor = "multi_thread")]
async fn at_most_four_downloads_at_once() {
    let times = load_many(&["a.test", "b.test", "c.test", "d.test", "e.test"], 2).await;
    assert_eq!(peak(&times, Duration::from_millis(300)), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn per_host_gates_are_respected() {
    let times = load_many(&["a.test"], 6).await;
    assert_eq!(
        peak(&times, Duration::from_millis(300)),
        2,
        "2 per host at a time"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn per_host_spacing_is_respected() {
    let server = MockServer::start().await;
    let at_log = common::serve_stamped(&server, png(8, 8), Duration::ZERO).await;
    let env = env_with(test_net(Duration::from_millis(500)), fast_tuning());
    logos_on(&env, true);
    let ids = channels(
        &env,
        &[
            entry("S1", "https://s1.invalid/x").logo(&at(&server, "a.test", "/1.png")),
            entry("S2", "https://s2.invalid/x").logo(&at(&server, "a.test", "/2.png")),
        ],
    );
    let (a, b) = tokio::join!(get(&env, &ids[0]), get(&env, &ids[1]));
    assert_eq!((a.status, b.status), (200, 200));
    let mut times: Vec<_> = at_log.lock().unwrap().iter().map(|(t, _)| *t).collect();
    times.sort();
    assert!(times[1] - times[0] >= Duration::from_millis(450));
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_off_deletes_cache() {
    let server = MockServer::start().await;
    serve(&server, "/a.png", 200, png(16, 16)).await;
    common::serve_delayed(&server, "/slow.png", png(16, 16), Duration::from_secs(3)).await;
    let env = env();
    logos_on(&env, true);
    let ids = channels(
        &env,
        &[
            entry("Fast", "https://f.invalid/x").logo(&at(&server, "a.test", "/a.png")),
            entry("Slow", "https://s.invalid/x").logo(&at(&server, "b.test", "/slow.png")),
        ],
    );
    assert_eq!(get(&env, &ids[0]).await.status, 200);
    assert!(env.state.logos().dir().exists());

    // A slow download is in flight when the setting is turned off.
    let logos = Arc::clone(env.state.logos());
    let slow_id = ids[1].clone();
    let slow = tokio::spawn(async move { logos.respond("GET", &format!("/{slow_id}")).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    let started = Instant::now();
    logos_on(&env, false);
    let reply = slow.await.unwrap();
    assert_eq!(reply.status, 404);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "cancelled, not waited for"
    );

    assert!(!env.state.logos().dir().exists(), "FR-020c");
    assert_eq!(cached_rows(&env), 0);
    let before = requests(&server).await;
    assert_eq!(get(&env, &ids[0]).await.status, 404);
    assert_eq!(requests(&server).await, before, "off again: no requests");

    // Restore defaults turns logos off too.
    logos_on(&env, true);
    assert_eq!(get(&env, &ids[0]).await.status, 200);
    env.state.reset_settings().unwrap();
    assert!(!env.state.logos().dir().exists());
    assert_eq!(cached_rows(&env), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn logs_contain_hosts_only() {
    let server = MockServer::start().await;
    serve(&server, "/private-logo-path-41.png", 200, png(16, 16)).await;
    serve(
        &server,
        "/private-logo-path-42.svg",
        200,
        b"<svg/>".to_vec(),
    )
    .await;
    let env = env();
    logos_on(&env, true);
    let ids = channels(
        &env,
        &[
            entry("Log A", "https://la.invalid/x").logo(&format!(
                "{}?token=secret-token-41",
                at(&server, "c.test", "/private-logo-path-41.png")
            )),
            entry("Log B", "https://lb.invalid/x").logo(&at(
                &server,
                "d.test",
                "/private-logo-path-42.svg",
            )),
        ],
    );
    assert_eq!(get(&env, &ids[0]).await.status, 200);
    assert_eq!(get(&env, &ids[1]).await.status, 404);
    let log = logs().join("\n");
    assert!(log.contains("logo fetched host=c.test format=png"));
    assert!(log.contains("logo refused host=d.test reason=format"));
    for secret in [
        "private-logo-path-4",
        "secret-token-41",
        "http://c.test",
        "http://d.test",
    ] {
        assert!(!log.contains(secret), "FR-020d: {secret} logged");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_get_on_a_channel_path_is_answered() {
    let env = env();
    logos_on(&env, true);
    let logos = env.state.logos();
    let post = logos.respond("POST", "/abc").await;
    assert_eq!(post.status, 405);
    assert_eq!(post.header("allow"), Some("GET"));
    for path in ["/", "/../etc", "/a%2Fb", "/unknown-channel"] {
        assert_eq!(logos.respond("GET", path).await.status, 404, "{path}");
    }
    // A channel without a logo address.
    let id = channels(&env, &[entry("Plain", "https://plain.invalid/x")]).remove(0);
    assert_eq!(get(&env, &id).await.status, 404);
}

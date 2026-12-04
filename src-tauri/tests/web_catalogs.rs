//! 003 T047: web catalogs (US4) against local `wiremock` servers with
//! `NetPolicy::for_tests` — adding, duplicates, address safety, size and content checks,
//! conditional refresh, failures, scan-time refresh and privacy of the address.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{Env, Recording, at, env, logs, media, serve};
use streamshelf_lib::catalog_fetch::{add_from_url, normalize_address, refresh_source};
use streamshelf_lib::db::sources;
use streamshelf_lib::errors::{AppError, ErrorCode};
use streamshelf_lib::models::health::HealthReason;
use streamshelf_lib::models::import::{ImportRejectReason, ImportReport};
use streamshelf_lib::models::scan::{ScanPhase, ScanTrigger};
use streamshelf_lib::models::source::{
    BusyReason, ImportOutcome, RefreshErrorReason, RefreshOutcome, SourceKind, SourceSummary,
};
use streamshelf_lib::net::Net;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{header, header_exists, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");
const OLD: &str = "2000-01-01T00:00:00.000Z";

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(FIXTURES).join(name)).unwrap()
}

async fn add(env: &Env, url: &str) -> Result<(SourceSummary, ImportReport), AppError> {
    match add_from_url(env.state.db(), &env.net, env.state.imports(), url, None).await? {
        ImportOutcome::Imported { source, report } => Ok((source, report)),
        ImportOutcome::Cancelled => unreachable!(),
    }
}

async fn refresh(env: &Env, id: &str) -> Result<RefreshOutcome, AppError> {
    refresh_source(
        env.state.db(),
        &env.net,
        env.state.imports(),
        id,
        &CancellationToken::new(),
    )
    .await
}

fn get(env: &Env, id: &str) -> SourceSummary {
    env.sql(|c| sources::get(c, id).unwrap())
}

fn sources_count(env: &Env) -> i64 {
    env.count("SELECT COUNT(*) FROM sources")
}

fn rejected(err: &AppError) -> Option<ImportRejectReason> {
    assert_eq!(err.code, ErrorCode::ImportRejected, "{err:?}");
    err.reject_reason
}

/// Channel rows that must not depend on how the catalog arrived.
fn channel_rows(env: &Env) -> Vec<Vec<Option<String>>> {
    env.sql(|c| {
        let mut stmt = c
            .prepare(
                "SELECT stream_url, name, original_name, quality, notes, country_code,
                        country_name, group_title, epg_id, logo_url, health_status
                 FROM channels ORDER BY stream_url",
            )
            .unwrap();
        stmt.query_map([], |r| {
            (0..11).map(|i| r.get::<_, Option<String>>(i)).collect()
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    })
}

fn counts(r: &ImportReport) -> (u32, u32, u32, u32, u32, u32) {
    (
        r.total_entries,
        r.added,
        r.updated,
        r.unchanged,
        r.removed,
        r.duplicates_combined,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn adding_reference_catalog_matches_file_import() {
    let server = MockServer::start().await;
    serve(
        &server,
        "/lists/catalog_reference.m3u",
        200,
        fixture("catalog_reference.m3u"),
    )
    .await;

    let file_env = env();
    let file_source =
        file_env.add_bytes("catalog_reference.m3u", &fixture("catalog_reference.m3u"));
    let file_report = file_source.last_report.clone().unwrap();

    let web_env = env();
    let url = at(&server, "a.test", "/lists/catalog_reference.m3u");
    let (source, report) = add(&web_env, &url).await.unwrap();

    assert_eq!(counts(&report), counts(&file_report), "SC-010");
    assert_eq!(report.skipped, file_report.skipped);
    assert_eq!(report.skipped_entries, file_report.skipped_entries);
    assert_eq!(channel_rows(&web_env), channel_rows(&file_env));

    let display = format!(
        "a.test:{}/lists/catalog_reference.m3u",
        server.address().port()
    );
    assert_eq!(source.kind, SourceKind::Web);
    assert_eq!(source.catalog_display.as_deref(), Some(display.as_str()));
    assert_eq!(source.display_name, "catalog_reference");
    assert_eq!(source.file_name, "catalog_reference.m3u");
    assert!(source.last_refresh_at.is_some());
    assert_eq!(source.channel_count, report.added);
    // Every channel's source address is host + path (data-model.md Channel.sourceUrl).
    assert_eq!(
        web_env.count(&format!(
            "SELECT COUNT(*) FROM channels WHERE source_url <> '{display}'"
        )),
        0
    );
    assert_eq!(
        web_env.count("SELECT COUNT(*) FROM sources WHERE attribution = 'User-provided'"),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn duplicate_address_is_refused() {
    let server = MockServer::start().await;
    serve(&server, "/list.m3u", 200, fixture("catalog_reference.m3u")).await;
    let env = env();
    let url = at(&server, "a.test", "/list.m3u");
    add(&env, &url).await.unwrap();
    // The same address after normalization (fragment dropped, host case folded).
    let again = at(&server, "A.TEST", "/list.m3u#top");
    let err = add(&env, &again).await.unwrap_err();
    assert_eq!(rejected(&err), Some(ImportRejectReason::AlreadyAdded));
    assert_eq!(sources_count(&env), 1);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn credentials_and_local_addresses_are_rejected() {
    let server = MockServer::start().await;
    let env = env();
    for url in [
        "ftp://a.test/list.m3u",
        "not an address",
        &format!(
            "http://user:pass@a.test:{}/list.m3u",
            server.address().port()
        ),
    ] {
        let err = add(&env, url).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Validation, "{url}: {err:?}");
    }
    // A private address literal, and a name that resolves to one.
    for url in [
        "http://10.0.0.1/list.m3u".to_owned(),
        at(&server, "private.test", "/list.m3u"),
    ] {
        let err = add(&env, &url).await.unwrap_err();
        assert_eq!(
            rejected(&err),
            Some(ImportRejectReason::BlockedAddress),
            "{url}"
        );
    }
    // The production policy blocks the local machine too.
    let strict = Net::strict().unwrap();
    for url in [
        "http://localhost/list.m3u",
        "http://127.0.0.1/list.m3u",
        "http://[::1]/x",
    ] {
        let err = normalize_address(url, &strict).unwrap_err();
        assert_eq!(
            rejected(&err),
            Some(ImportRejectReason::BlockedAddress),
            "{url}"
        );
    }
    assert_eq!(sources_count(&env), 0);
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn oversized_or_not_a_playlist_creates_nothing() {
    let server = MockServer::start().await;
    let mut big = b"#EXTM3U\n".to_vec();
    big.resize(20 * 1024 * 1024 + 1, b'#');
    serve(&server, "/big.m3u", 200, big).await;
    serve(&server, "/binary.m3u", 200, fixture("not_a_playlist.bin")).await;
    serve(&server, "/page.m3u", 200, media("page.html")).await;
    serve(&server, "/missing.m3u", 404, Vec::new()).await;
    let env = env();

    let err = add(&env, &at(&server, "a.test", "/big.m3u"))
        .await
        .unwrap_err();
    assert_eq!(rejected(&err), Some(ImportRejectReason::FileTooLarge));
    for p in ["/binary.m3u", "/page.m3u"] {
        let err = add(&env, &at(&server, "a.test", p)).await.unwrap_err();
        assert_eq!(
            rejected(&err),
            Some(ImportRejectReason::NotAPlaylist),
            "{p}"
        );
    }
    let err = add(&env, &at(&server, "a.test", "/missing.m3u"))
        .await
        .unwrap_err();
    assert_eq!(rejected(&err), Some(ImportRejectReason::DownloadFailed));
    assert!(err.message.contains("a.test"), "{}", err.message);
    assert!(
        !err.message.contains("missing.m3u"),
        "host only: {}",
        err.message
    );

    assert_eq!(sources_count(&env), 0);
    assert_eq!(env.count("SELECT COUNT(*) FROM channels"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn not_modified_changes_nothing() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/list.m3u"))
        .and(header("If-None-Match", "\"v1\""))
        // (`header` would split the date at its comma.)
        .and(header_exists("If-Modified-Since"))
        .respond_with(ResponseTemplate::new(304))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/list.m3u"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(fixture("catalog_reference.m3u"))
                .insert_header("ETag", "\"v1\"")
                .insert_header("Last-Modified", "Wed, 01 Jan 2025 00:00:00 GMT"),
        )
        .with_priority(2)
        .mount(&server)
        .await;
    let env = env();
    let (source, _) = add(&env, &at(&server, "a.test", "/list.m3u"))
        .await
        .unwrap();
    let rows = channel_rows(&env);
    env.sql(|c| {
        c.execute("UPDATE sources SET last_refresh_at = ?1", [OLD])
            .unwrap()
    });

    let outcome = refresh(&env, &source.id).await.unwrap();
    let RefreshOutcome::NotModified { source: after } = outcome else {
        panic!("expected not modified: {outcome:?}");
    };
    assert_eq!(channel_rows(&env), rows);
    assert_eq!(after.last_report, source.last_report);
    assert!(after.last_refresh_at.as_deref() > Some(OLD));
    assert_eq!(after.last_refresh_error, None);
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].headers.get("If-None-Match").is_none());
    assert_eq!(requests[1].headers.get("If-None-Match").unwrap(), "\"v1\"");
    assert_eq!(
        requests[1].headers.get("If-Modified-Since").unwrap(),
        "Wed, 01 Jan 2025 00:00:00 GMT"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn changed_catalog_updates_with_counts() {
    let server = MockServer::start().await;
    serve(&server, "/list.m3u", 200, fixture("catalog_reference.m3u")).await;
    let env = env();
    let (source, _) = add(&env, &at(&server, "a.test", "/list.m3u"))
        .await
        .unwrap();
    server.reset().await;
    serve(
        &server,
        "/list.m3u",
        200,
        fixture("catalog_reference_v2.m3u"),
    )
    .await;

    let RefreshOutcome::Updated {
        source: after,
        report,
    } = refresh(&env, &source.id).await.unwrap()
    else {
        panic!("expected an update");
    };

    // The same change applied from files gives the same counts.
    let file_env = common::env();
    let file_source =
        file_env.add_bytes("catalog_reference.m3u", &fixture("catalog_reference.m3u"));
    let file_report = file_env.update_bytes(
        &file_source.id,
        "catalog_reference_v2.m3u",
        &fixture("catalog_reference_v2.m3u"),
    );
    assert_eq!(counts(&report), counts(&file_report));
    assert!(
        report.added + report.updated + report.removed > 0,
        "{report:?}"
    );
    assert_eq!(
        after.channel_count,
        file_env.count("SELECT COUNT(*) FROM channels") as u32
    );
    assert_eq!(after.last_report.as_ref(), Some(&report));
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_refresh_keeps_channels_and_records_error() {
    let server = MockServer::start().await;
    serve(&server, "/list.m3u", 200, fixture("catalog_reference.m3u")).await;
    let env = env();
    let (source, _) = add(&env, &at(&server, "a.test", "/list.m3u"))
        .await
        .unwrap();
    let rows = channel_rows(&env);

    server.reset().await;
    serve(&server, "/list.m3u", 503, Vec::new()).await;
    let err = refresh(&env, &source.id).await.unwrap_err();
    assert_eq!(rejected(&err), Some(ImportRejectReason::DownloadFailed));
    let after = get(&env, &source.id);
    let recorded = after.last_refresh_error.clone().unwrap();
    assert_eq!(
        recorded.reason,
        RefreshErrorReason::Health(HealthReason::ServerError)
    );
    assert!(!recorded.at.is_empty());
    assert_eq!(after.last_refresh_at, source.last_refresh_at, "SC-011");
    assert_eq!(channel_rows(&env), rows, "SC-011: channels kept");

    server.reset().await;
    serve(&server, "/list.m3u", 200, fixture("not_a_playlist.bin")).await;
    refresh(&env, &source.id).await.unwrap_err();
    assert_eq!(
        get(&env, &source.id).last_refresh_error.unwrap().reason,
        RefreshErrorReason::Import(ImportRejectReason::NotAPlaylist)
    );
    assert_eq!(channel_rows(&env), rows);

    // A later success clears the error.
    server.reset().await;
    serve(&server, "/list.m3u", 200, fixture("catalog_reference.m3u")).await;
    refresh(&env, &source.id).await.unwrap();
    assert_eq!(get(&env, &source.id).last_refresh_error, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_refreshes_due_catalogs_first_and_checks_new_channels() {
    let server = MockServer::start().await;
    let first = at(&server, "b.test", "/one.ts");
    let second = at(&server, "c.test", "/two.ts");
    serve(&server, "/one.ts", 200, media("ts_two_packets.bin")).await;
    serve(&server, "/two.ts", 200, media("ts_two_packets.bin")).await;
    Mock::given(method("GET"))
        .and(path("/list.m3u"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(common::playlist(&[("One", &first)])),
        )
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    serve(
        &server,
        "/list.m3u",
        200,
        common::playlist(&[("One", &first), ("Two", &second)]).into_bytes(),
    )
    .await;

    let env = env();
    let (source, _) = add(&env, &at(&server, "a.test", "/list.m3u"))
        .await
        .unwrap();
    // One was checked recently; the catalog is due for refresh.
    env.sql(|c| {
        c.execute(
            "UPDATE channels SET health_status = 'healthy',
                 last_checked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            [],
        )
        .unwrap();
        c.execute("UPDATE sources SET last_refresh_at = ?1", [OLD])
            .unwrap()
    });

    let rec = Recording::new();
    env.state
        .scans()
        .start(ScanTrigger::Manual, false, rec.clone())
        .unwrap();
    tokio::time::timeout(Duration::from_secs(30), env.state.scans().wait_idle())
        .await
        .unwrap();
    let last = env.state.scans().status().last_scan.unwrap();
    assert_eq!((last.catalogs_refreshed, last.catalogs_failed), (1, 0));
    assert_eq!(last.checked, 1, "only the new channel was due");
    assert_eq!(env.health_of("Two").0, "healthy", "FR-033");
    assert_eq!(get(&env, &source.id).channel_count, 2);

    let phases: Vec<Option<ScanPhase>> = rec
        .statuses
        .lock()
        .unwrap()
        .iter()
        .map(|(_, s)| s.phase)
        .collect();
    let refreshing = phases
        .iter()
        .position(|p| *p == Some(ScanPhase::RefreshingCatalogs))
        .expect("refresh phase reported");
    let checking = phases
        .iter()
        .position(|p| *p == Some(ScanPhase::Checking))
        .unwrap();
    assert!(refreshing < checking);
    let paths: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| r.url.path().to_owned())
        .collect();
    assert_eq!(paths, ["/list.m3u", "/list.m3u", "/two.ts"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn refresh_skipped_when_import_busy() {
    let server = MockServer::start().await;
    serve(&server, "/list.m3u", 200, fixture("catalog_reference.m3u")).await;
    let env = env();
    let (source, _) = add(&env, &at(&server, "a.test", "/list.m3u"))
        .await
        .unwrap();
    let rows = channel_rows(&env);

    let guard = env.state.try_begin_import().unwrap();
    let err = refresh(&env, &source.id).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::Busy);
    assert_eq!(
        get(&env, &source.id).last_refresh_error.unwrap().reason,
        RefreshErrorReason::Busy(BusyReason::Busy)
    );

    // A scan counts it as a failed refresh and still runs.
    env.sql(|c| {
        c.execute("UPDATE sources SET last_refresh_at = ?1", [OLD])
            .unwrap()
    });
    env.state
        .scans()
        .start(
            ScanTrigger::Manual,
            false,
            Arc::new(common::Recording::default()),
        )
        .unwrap();
    tokio::time::timeout(Duration::from_secs(30), env.state.scans().wait_idle())
        .await
        .unwrap();
    let last = env.state.scans().status().last_scan.unwrap();
    assert_eq!((last.catalogs_refreshed, last.catalogs_failed), (0, 1));
    drop(guard);

    assert_eq!(channel_rows(&env).len(), rows.len());
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn catalog_address_never_logged_or_returned_in_full() {
    let server = MockServer::start().await;
    serve(
        &server,
        "/lists-q9z/catalog.m3u",
        200,
        fixture("catalog_reference.m3u"),
    )
    .await;
    let env = env();
    let url = at(&server, "a.test", "/lists-q9z/catalog.m3u?token=sec77#frag");
    let (source, report) = add(&env, &url).await.unwrap();
    refresh(&env, &source.id).await.unwrap();

    let display = format!("a.test:{}/lists-q9z/catalog.m3u", server.address().port());
    assert_eq!(source.catalog_display.as_deref(), Some(display.as_str()));
    assert_eq!(report.file_name, "catalog.m3u");
    let listed = serde_json::to_string(&env.sql(|c| sources::list(c).unwrap())).unwrap();
    assert!(!listed.contains("sec77"), "{listed}");
    assert!(!serde_json::to_string(&report).unwrap().contains("sec77"));
    assert_eq!(
        env.count("SELECT COUNT(*) FROM channels WHERE source_url LIKE '%sec77%'"),
        0
    );
    // The full address is stored only for requests.
    assert_eq!(
        env.count("SELECT COUNT(*) FROM sources WHERE location LIKE '%token=sec77'"),
        1
    );

    let logs = logs();
    assert!(
        logs.iter().any(|l| l.contains("catalog added")),
        "logs are captured"
    );
    for line in &logs {
        assert!(
            !line.contains("sec77") && !line.contains("lists-q9z"),
            "host only in logs: {line}"
        );
    }
}

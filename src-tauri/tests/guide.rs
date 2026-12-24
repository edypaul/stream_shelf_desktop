//! 009 TV guide: guides through `AppState` (specs/009-tv-guide quickstart.md). Everything runs
//! on temp databases, fixture files and local servers; nothing contacts the internet.

mod common;

use std::time::Duration;

use chrono::Utc;
use common::{
    Env, TIMED_RUNS, at, env, guide_text, gzip, logs, median_time, page_budget, serve_guide,
};
use streamshelf_lib::db::guides;
use streamshelf_lib::errors::ErrorCode;
use streamshelf_lib::guide_fetch;
use streamshelf_lib::models::guide::{GuideError, GuideMatch, GuideOutcome, GuideSummary};
use streamshelf_lib::models::scan::ScanTrigger;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A library whose channels match the sample guide: one by ID (case differs), one by name.
fn library(env: &Env) {
    env.add_m3u(
        "lib.m3u",
        "#EXTM3U\n\
         #EXTINF:-1 tvg-id=\"news.one\",BBC News\nhttps://n.example.com/live.m3u8\n\
         #EXTINF:-1,Movies Two\nhttps://m.example.com/live.m3u8\n\
         #EXTINF:-1,Shared Name\nhttps://s.example.com/live.m3u8\n\
         #EXTINF:-1,Nothing\nhttps://x.example.com/live.m3u8\n",
    );
}

fn sample() -> String {
    guide_text("sample.xml", Utc::now())
}

fn read(outcome: GuideOutcome) -> GuideSummary {
    match outcome {
        GuideOutcome::Read { guide, .. } => guide,
        other => panic!("expected read, got {other:?}"),
    }
}

fn refused(outcome: GuideOutcome) -> GuideError {
    match outcome {
        GuideOutcome::Refused { reason, message } => {
            assert!(!message.is_empty());
            reason
        }
        other => panic!("expected refused, got {other:?}"),
    }
}

fn programmes(env: &Env) -> i64 {
    env.count("SELECT count(*) FROM programmes")
}

async fn requests(server: &MockServer, p: &str) -> Vec<wiremock::Request> {
    server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.url.path() == p)
        .collect()
}

async fn refresh(env: &Env, id: &str) -> GuideOutcome {
    let net = env.state.net().cloned().unwrap();
    guide_fetch::refresh(
        env.state.db(),
        &net,
        env.state.imports(),
        id,
        &tokio_util::sync::CancellationToken::new(),
    )
    .await
    .unwrap()
}

// ---------- 009 T014: User Story 2 ----------

#[test]
fn add_file_guide_reports_counts_and_matches() {
    let env = env();
    library(&env);
    let path = env.write_guide("evening.xml", sample().as_bytes());
    let outcome = env.add_guide_file(&path);
    let GuideOutcome::Read { guide, report } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(guide.name, "evening.xml");
    assert_eq!(
        guide.display, "evening.xml",
        "the file name, never a folder"
    );
    assert_eq!(guide.attribution.as_deref(), Some("Sample Guide Co."));
    assert!(guide.enabled);
    assert_eq!(report.guide_channels, 4);
    assert_eq!(report.programmes_kept, 8);
    assert_eq!(
        report.matched_channels, 2,
        "BBC News by ID, Movies Two by name"
    );
    assert_eq!(guide.last_report, Some(report));
    assert_eq!(programmes(&env), 8);
}

#[tokio::test(flavor = "multi_thread")]
async fn add_web_guide_plain_and_gzip() {
    let server = MockServer::start().await;
    serve_guide(&server, "/plain.xml", sample().into_bytes(), "\"p1\"").await;
    serve_guide(
        &server,
        "/packed.xml.gz",
        gzip(sample().as_bytes()),
        "\"g1\"",
    )
    .await;
    let env = env();
    library(&env);
    let plain = read(
        env.add_guide_url(&at(&server, "a.test", "/plain.xml"))
            .await
            .unwrap(),
    );
    assert_eq!(plain.name, "a.test");
    assert_eq!(
        plain.display,
        format!("a.test:{}/plain.xml", server.address().port())
    );
    let packed = read(
        env.add_guide_url(&at(&server, "b.test", "/packed.xml.gz"))
            .await
            .unwrap(),
    );
    assert_eq!(packed.last_report.unwrap().programmes_kept, 8);
}

#[tokio::test(flavor = "multi_thread")]
async fn refresh_not_modified_reads_nothing() {
    let server = MockServer::start().await;
    serve_guide(&server, "/g.xml", sample().into_bytes(), "\"v1\"").await;
    let env = env();
    let guide = read(
        env.add_guide_url(&at(&server, "a.test", "/g.xml"))
            .await
            .unwrap(),
    );
    assert!(matches!(
        refresh(&env, &guide.id).await,
        GuideOutcome::NotModified { .. }
    ));
    let seen = requests(&server, "/g.xml").await;
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen[1]
            .headers
            .get("if-none-match")
            .map(|v| v.to_str().unwrap()),
        Some("\"v1\"")
    );
    assert_eq!(programmes(&env), 8, "nothing was read again");
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_refresh_keeps_programmes_and_records_the_reason() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/g.xml"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(sample().into_bytes()))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/g.xml"))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(2)
        .mount(&server)
        .await;
    let env = env();
    let guide = read(
        env.add_guide_url(&at(&server, "a.test", "/g.xml"))
            .await
            .unwrap(),
    );
    assert_eq!(
        refused(refresh(&env, &guide.id).await),
        GuideError::DownloadFailed
    );
    assert_eq!(programmes(&env), 8, "the stored programmes stay");
    let after = env.state.list_guides().unwrap().remove(0);
    assert_eq!(after.last_error.unwrap().reason, GuideError::DownloadFailed);
    assert_eq!(after.last_read_at, guide.last_read_at);
}

#[test]
fn hostile_files_are_refused_and_change_nothing() {
    let env = env();
    let good = env.write_guide("good.xml", sample().as_bytes());
    let guide = read(env.add_guide_file(&good));
    for (name, error) in [
        ("doctype.xml", GuideError::UnsafeXml),
        ("external.xml", GuideError::UnsafeXml),
        ("entity.xml", GuideError::UnsafeXml),
        ("nesting.xml", GuideError::UnsafeXml),
        ("latin1.xml", GuideError::UnsupportedEncoding),
        ("not_xmltv.xml", GuideError::NotXmltv),
    ] {
        let bad = env.write_guide(name, guide_text(name, Utc::now()).as_bytes());
        assert_eq!(refused(env.add_guide_file(&bad)), error, "{name}");
        // Updating the existing guide from it changes nothing either.
        let guard = env.state.try_begin_import().unwrap();
        let outcome = env
            .state
            .read_guide_file(
                &guard,
                &bad,
                streamshelf_lib::state::GuideTarget::Existing {
                    guide_id: guide.id.clone(),
                },
            )
            .unwrap();
        drop(guard);
        assert_eq!(refused(outcome), error, "{name}");
    }
    assert_eq!(
        env.state.list_guides().unwrap().len(),
        1,
        "no guide was added"
    );
    assert_eq!(programmes(&env), 8, "the existing guide is unchanged");
    let gz = gzip(sample().as_bytes());
    let truncated = env.write_guide("cut.xml.gz", &gz[..gz.len() / 2]);
    assert_eq!(refused(env.add_guide_file(&truncated)), GuideError::Damaged);
}

#[tokio::test(flavor = "multi_thread")]
async fn blocked_and_already_added_addresses_are_refused() {
    let server = MockServer::start().await;
    serve_guide(&server, "/g.xml", sample().into_bytes(), "\"v1\"").await;
    let env = env();
    for blocked in [
        "http://192.168.1.1/g.xml".to_owned(),
        at(&server, "private.test", "/g.xml"),
    ] {
        assert_eq!(
            refused(env.add_guide_url(&blocked).await.unwrap()),
            GuideError::BlockedAddress,
            "{blocked}"
        );
    }
    let url = at(&server, "a.test", "/g.xml");
    read(env.add_guide_url(&url).await.unwrap());
    assert_eq!(
        refused(env.add_guide_url(&url).await.unwrap()),
        GuideError::AlreadyAdded
    );
    assert_eq!(
        env.add_guide_url("not an address").await.unwrap_err().code,
        ErrorCode::Validation
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn downloads_over_100_mb_are_refused() {
    let server = MockServer::start().await;
    let mut big = b"<tv>".to_vec();
    big.resize(100 * 1024 * 1024 + 10, b' ');
    serve_guide(&server, "/big.xml", big, "\"b\"").await;
    let env = env();
    assert_eq!(
        refused(
            env.add_guide_url(&at(&server, "a.test", "/big.xml"))
                .await
                .unwrap()
        ),
        GuideError::TooLarge
    );
    assert!(env.state.list_guides().unwrap().is_empty());
}

#[test]
fn off_hides_programmes_and_keeps_them() {
    let env = env();
    library(&env);
    let guide = read(env.add_guide_file(&env.write_guide("g.xml", sample().as_bytes())));
    let news = env.id_of("BBC News");
    assert_eq!(env.state.now_next(&news).unwrap().matched, GuideMatch::Id);
    env.state.set_guide_enabled(&guide.id, false).unwrap();
    assert_eq!(env.state.now_next(&news).unwrap().matched, GuideMatch::None);
    assert_eq!(programmes(&env), 8, "kept while off");
    env.state.set_guide_enabled(&guide.id, true).unwrap();
    assert!(env.state.now_next(&news).unwrap().now.is_some());
}

#[test]
fn remove_deletes_programmes_not_channels() {
    let env = env();
    library(&env);
    let guide = read(env.add_guide_file(&env.write_guide("g.xml", sample().as_bytes())));
    let channels = env.count("SELECT count(*) FROM channels");
    env.state.remove_guide(&guide.id).unwrap();
    assert_eq!(programmes(&env), 0);
    assert_eq!(env.count("SELECT count(*) FROM guide_channels"), 0);
    assert_eq!(env.count("SELECT count(*) FROM channels"), channels);
    assert_eq!(
        env.state.remove_guide(&guide.id).unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[test]
fn rename_validates_length() {
    let env = env();
    let guide = read(env.add_guide_file(&env.write_guide("g.xml", sample().as_bytes())));
    assert_eq!(
        env.state.rename_guide(&guide.id, " Evening ").unwrap().name,
        "Evening"
    );
    for bad in ["", &"x".repeat(81)] {
        assert_eq!(
            env.state.rename_guide(&guide.id, bad).unwrap_err().code,
            ErrorCode::Validation
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn due_web_guides_refresh_with_catalogs() {
    let server = MockServer::start().await;
    serve_guide(&server, "/old.xml", sample().into_bytes(), "\"o\"").await;
    serve_guide(&server, "/fresh.xml", sample().into_bytes(), "\"f\"").await;
    let env = env();
    let old = read(
        env.add_guide_url(&at(&server, "a.test", "/old.xml"))
            .await
            .unwrap(),
    );
    read(
        env.add_guide_url(&at(&server, "b.test", "/fresh.xml"))
            .await
            .unwrap(),
    );
    let stale = guides::stamp(Utc::now() - chrono::Duration::hours(13));
    env.sql(|c| {
        c.execute(
            "UPDATE guide_sources SET last_read_at = ?2 WHERE id = ?1",
            rusqlite::params![old.id, stale],
        )
        .unwrap()
    });

    env.state
        .scans()
        .start(ScanTrigger::Manual, false, common::Recording::new())
        .unwrap();
    tokio::time::timeout(Duration::from_secs(60), env.state.scans().wait_idle())
        .await
        .unwrap();

    assert_eq!(
        requests(&server, "/old.xml").await.len(),
        2,
        "the old guide was refreshed"
    );
    assert_eq!(
        requests(&server, "/fresh.xml").await.len(),
        1,
        "the fresh one was not"
    );
    let refreshed = env.state.list_guides().unwrap().remove(0);
    assert!(refreshed.last_read_at.unwrap() > stale);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_busy_import_blocks_guide_reads() {
    let server = MockServer::start().await;
    serve_guide(&server, "/g.xml", sample().into_bytes(), "\"v\"").await;
    let env = env();
    let _guard = env.state.try_begin_import().unwrap();
    assert_eq!(
        env.add_guide_url(&at(&server, "a.test", "/g.xml"))
            .await
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn summaries_and_logs_carry_no_address_or_titles() {
    let server = MockServer::start().await;
    serve_guide(
        &server,
        "/secret-path/g.xml",
        sample().into_bytes(),
        "\"v\"",
    )
    .await;
    let env = env();
    library(&env);
    let url = at(&server, "c.test", "/secret-path/g.xml?token=s3cret");
    read(env.add_guide_url(&url).await.unwrap());
    let file = env.write_guide("private-name.xml", sample().as_bytes());
    read(env.add_guide_file(&file));

    let json = serde_json::to_string(&env.state.list_guides().unwrap()).unwrap();
    assert!(
        !json.contains("s3cret") && !json.contains("token"),
        "{json}"
    );
    assert!(
        !json.contains(&env.dir.path().to_string_lossy().to_string()),
        "{json}"
    );
    let all = logs().join("\n");
    for secret in [
        "s3cret",
        "secret-path",
        "private-name",
        "Evening",
        "Weather",
        "Late Show",
    ] {
        assert!(!all.contains(secret), "{secret} in the log");
    }
    assert!(all.contains("guide read kind=web host=c.test"), "{all}");
}

// ---------- 009 T020: User Story 1 ----------

#[test]
fn now_next_through_app_state_for_each_kind_of_match() {
    let env = env();
    library(&env);
    read(env.add_guide_file(&env.write_guide("g.xml", sample().as_bytes())));

    let by_id = env.state.now_next(&env.id_of("BBC News")).unwrap();
    assert_eq!(by_id.matched, GuideMatch::Id);
    assert_eq!(
        by_id.now.as_ref().unwrap().title,
        "Evening & News \u{2014} live"
    );
    assert_eq!(by_id.next.as_ref().unwrap().title, "Weather");
    assert_eq!(by_id.guide_name.as_deref(), Some("g.xml"));

    let by_name = env.state.now_next(&env.id_of("Movies Two")).unwrap();
    assert_eq!(by_name.matched, GuideMatch::Name);
    assert!(by_name.now.is_some());

    // "Shared Name" is on two guide channels, so it matches none; "Nothing" isn't listed.
    for name in ["Shared Name", "Nothing"] {
        assert_eq!(
            env.state.now_next(&env.id_of(name)).unwrap().matched,
            GuideMatch::None
        );
    }
    assert_eq!(
        env.state.now_next("no-such-channel").unwrap().matched,
        GuideMatch::None
    );
}

#[test]
fn a_channel_whose_programmes_ran_out_keeps_its_match() {
    let env = env();
    library(&env);
    // A guide read four days ago: its programmes have all ended.
    let old = guide_text("sample.xml", Utc::now() - chrono::Duration::days(4));
    read(env.add_guide_file(&env.write_guide("old.xml", old.as_bytes())));
    let n = env.state.now_next(&env.id_of("BBC News")).unwrap();
    assert_eq!(n.matched, GuideMatch::Id);
    assert_eq!((n.now, n.next), (None, None));
}

/// SC-001: with the largest allowed guide (20,000 guide channels, 1,000,000 programmes)
/// and 50,000 channels, Now and Next for one channel stays fast.
#[test]
fn now_next_is_fast_with_the_largest_guide() {
    let env = env();
    env.bulk_library(50_000);
    // 50 programmes of 12 minutes per guide channel, from 6 hours ago to 4 hours ahead.
    let start = guides::stamp(Utc::now() - chrono::Duration::hours(6));
    env.sql(|c| {
        c.execute_batch(&format!(
            "INSERT INTO guide_sources (id, name, kind, location, enabled, added_at)
                 VALUES ('gs_big', 'Big', 'file', 'big.xml', 1, 't');
             WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 19999)
             INSERT INTO guide_channels (id, guide_id, channel_id, id_key, display_name,
                                         name_key, name_unique)
                 SELECT i + 1, 'gs_big', 'ch' || i, 'ch' || i, 'Channel ' || i,
                        'channel' || i, 1 FROM n;
             WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 999999)
             INSERT INTO programmes (guide_channel_id, start_at, end_at, title)
                 SELECT (i % 20000) + 1,
                        strftime('%Y-%m-%dT%H:%M:%fZ', '{start}', '+' || ((i / 20000) * 12) || ' minutes'),
                        strftime('%Y-%m-%dT%H:%M:%fZ', '{start}', '+' || ((i / 20000) * 12 + 12) || ' minutes'),
                        'Programme ' || i FROM n;
             UPDATE channels SET epg_id = 'CH123' WHERE id = 'bulk-00007';"
        ))
        .unwrap()
    });
    assert_eq!(env.count("SELECT count(*) FROM programmes"), 1_000_000);
    env.state.now_next("bulk-00007").unwrap(); // warm-up
    let (took, n) = median_time(TIMED_RUNS, || env.state.now_next("bulk-00007").unwrap());
    eprintln!("now_next with the largest guide: median {took:?}");
    assert_eq!(n.matched, GuideMatch::Id);
    assert!(n.now.is_some() && n.next.is_some());
    let budget = page_budget(20);
    assert!(
        took < budget,
        "now_next took {took:?} (budget {budget:?}, median of {TIMED_RUNS})"
    );
}

// ---------- User Story 3: the guide address a playlist names (T025) ----------

fn source_by_name(env: &Env, name: &str) -> streamshelf_lib::models::source::SourceSummary {
    env.state
        .with_db(|conn| streamshelf_lib::db::sources::list(conn))
        .unwrap()
        .into_iter()
        .find(|s| s.display_name == name)
        .expect("source")
}

fn headed(guide_url: &str) -> String {
    format!(
        "#EXTM3U url-tvg=\"{guide_url}\"\n#EXTINF:-1 tvg-id=\"bbc.news\",BBC News\nhttp://a.test/bbc\n"
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn playlist_guide_offer() {
    let server = MockServer::start().await;
    serve_guide(&server, "/epg.xml", sample().into_bytes(), "\"e1\"").await;
    let env = env();
    let address = format!("{}?key=secret#top", at(&server, "a.test", "/epg.xml"));

    // Import keeps the address (normalized, no fragment) and offers host + path only.
    let src = env.add_m3u("tv.m3u", &headed(&address));
    let offer = src.guide_offer.clone().expect("an offer");
    assert_eq!(
        offer.display,
        format!("a.test:{}/epg.xml", server.address().port())
    );
    let json = serde_json::to_string(&src).unwrap();
    assert!(!json.contains("secret") && !json.contains("#top"), "{json}");
    let stored: Option<String> = env.sql(|c| {
        c.query_row(
            "SELECT guide_url FROM sources WHERE id = ?1",
            [&src.id],
            |r| r.get(0),
        )
        .unwrap()
    });
    assert_eq!(
        stored.as_deref(),
        Some(format!("{}?key=secret", at(&server, "a.test", "/epg.xml")).as_str())
    );

    // Local, private and malformed addresses are dropped.
    for (i, bad) in [
        "http://127.0.0.1/epg.xml",
        "http://localhost/epg.xml",
        "http://10.0.0.5/epg.xml",
        "ftp://a.test/epg.xml",
        "http://user:pw@a.test/epg.xml",
        "not an address",
    ]
    .into_iter()
    .enumerate()
    {
        let s = env.add_m3u(&format!("bad{i}.m3u"), &headed(bad));
        assert_eq!(s.guide_offer, None, "{bad}");
    }
    assert_eq!(
        env.count("SELECT count(*) FROM sources WHERE guide_url IS NOT NULL"),
        1
    );

    // Nothing was fetched before the user confirmed.
    assert!(requests(&server, "/epg.xml").await.is_empty());

    let net = env.state.net().cloned().unwrap();
    let guide = read(
        guide_fetch::add_from_source(env.state.db(), &net, env.state.imports(), &src.id)
            .await
            .unwrap(),
    );
    assert_eq!(guide.name, "a.test");
    assert_eq!(requests(&server, "/epg.xml").await.len(), 1);
    // The offer is gone once a guide with that address exists.
    assert_eq!(source_by_name(&env, &src.display_name).guide_offer, None);
    // Adding it again is refused as already added.
    assert_eq!(
        refused(
            guide_fetch::add_from_source(env.state.db(), &net, env.state.imports(), &src.id)
                .await
                .unwrap()
        ),
        GuideError::AlreadyAdded
    );

    // An update without the header clears the address; then there is nothing to add.
    env.update_bytes(
        &src.id,
        "tv.m3u",
        b"#EXTM3U\n#EXTINF:-1,BBC News\nhttp://a.test/bbc\n",
    );
    let err = guide_fetch::add_from_source(env.state.db(), &net, env.state.imports(), &src.id)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
}

// ---------- 009 T027: the docs samples ----------

/// README "TV guide": the sample guide, dated today as the PowerShell snippet does, matches four
/// channels of the sample playlist (CNN by ID; the second CNN, Euronews and Toon Time by name).
#[test]
fn docs_sample_guide_matches_the_sample_playlist() {
    let env = env();
    env.add_bytes(
        "catalog_reference.m3u",
        include_bytes!("../../docs/samples/catalog_reference.m3u"),
    );
    let today = Utc::now().date_naive();
    let day = |n: i64| {
        (today + chrono::Days::new(n as u64))
            .format("%Y%m%d")
            .to_string()
    };
    let text = include_str!("../../docs/samples/guide_sample.xml")
        .replace("20261226", &day(2))
        .replace("20261225", &day(1))
        .replace("20261224", &day(0));
    let path = env.write_guide("guide_today.xml", text.as_bytes());
    let GuideOutcome::Read { report, .. } = env.add_guide_file(&path) else {
        panic!("the sample guide was not read");
    };
    assert_eq!(report.guide_channels, 4);
    assert_eq!(report.matched_channels, 4);
    assert!(report.skipped.is_empty());
}

// ---------- 009 T028: SC-002 timing ----------

/// SC-002: adding a guide of about 100 MB compressed takes under 2 minutes. The guide is too big
/// to keep in the repository, so this runs only when `STREAMSHELF_TIMING_GUIDE` names one (see
/// specs/009-tv-guide/validation.md for how it was generated).
#[test]
#[ignore = "needs STREAMSHELF_TIMING_GUIDE; run by hand"]
fn adding_a_100_mb_compressed_guide_takes_under_two_minutes() {
    let Ok(file) = std::env::var("STREAMSHELF_TIMING_GUIDE") else {
        eprintln!("STREAMSHELF_TIMING_GUIDE is not set; nothing measured");
        return;
    };
    let env = env();
    env.bulk_library(50_000);
    env.sql(|c| {
        // bulk_library turns the disk flush off; the app keeps SQLite's default.
        c.pragma_update(None, "synchronous", "FULL").unwrap();
        c.execute_batch(
            "UPDATE channels SET epg_id = 'ch' || CAST(substr(id, 6) AS INTEGER)
                 WHERE id LIKE 'bulk-%' AND CAST(substr(id, 6) AS INTEGER) < 12800",
        )
        .unwrap()
    });
    let started = std::time::Instant::now();
    let GuideOutcome::Read { report, .. } = env.add_guide_file(std::path::Path::new(&file)) else {
        panic!("the timing guide was not read");
    };
    let took = started.elapsed();
    eprintln!(
        "added a guide of {} MB packed in {took:?}: {} guide channels, {} programmes kept, {} matched",
        std::fs::metadata(&file).unwrap().len() / 1_000_000,
        report.guide_channels,
        report.programmes_kept,
        report.matched_channels
    );
    assert!(took < Duration::from_secs(120), "took {took:?}");
}

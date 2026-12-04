//! Discover queries over a fixture library (004 tasks T017, T026, T036). Local data only.

mod common;

use std::time::Instant;

use common::{Check, entry, env};

/// The fixture builder keeps source order, metadata and stored health (T003).
#[test]
fn fixture_library_builds() {
    let env = env();
    let a = env.add_library(
        "a.m3u",
        &[
            entry("Telefé", "https://telefe.invalid/live.m3u8")
                .country("AR")
                .lang("Spanish")
                .group("Entertainment"),
            entry("Shared News", "https://shared.invalid/live.m3u8").group("News"),
        ],
    );
    let b = env.add_library(
        "b.m3u",
        &[entry("Shared News", "https://shared.invalid/live.m3u8").country("ES")],
    );
    assert!(a.created_at < b.created_at);
    assert_eq!(
        env.count("SELECT count(*) FROM channels WHERE country_code = 'AR'"),
        1
    );
    assert_eq!(
        env.count("SELECT count(*) FROM channel_languages WHERE language = 'es'"),
        1
    );
    assert_eq!(
        env.count("SELECT count(*) FROM channel_genres WHERE genre = 'news'"),
        1
    );

    let id = env.ids_by_name(&a.id)["Telefé"].clone();
    env.record_history(&id, &[Check::Fail, Check::Ok, Check::Slow]);
    assert_eq!(env.health_of("Telefé").0, "degraded");
    assert_eq!(
        env.count(&format!(
            "SELECT count(*) FROM health_checks WHERE channel_id = '{id}'"
        )),
        3
    );
}

/// 50,000 channels import through the real path quickly enough for routine test runs.
#[test]
fn bulk_library_builds() {
    let env = env();
    let started = Instant::now();
    env.bulk_library(50_000);
    eprintln!("bulk_library(50_000) took {:?}", started.elapsed());
    assert_eq!(env.count("SELECT count(*) FROM channels"), 50_000);
    assert_eq!(
        env.count("SELECT count(*) FROM channels WHERE health_status = 'healthy'"),
        16_667
    );
}

/// The manual sample file (quickstart.md "Manual test material") imports cleanly: every
/// entry kept with its country and languages, and exactly three streams shared with
/// `health_samples.m3u`.
#[test]
fn discover_samples_import_cleanly() {
    let samples = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/samples/");
    let env = env();
    let text = std::fs::read_to_string(format!("{samples}discover_samples.m3u")).unwrap();
    let source = env.add_m3u("discover_samples.m3u", &text);
    let report = source.last_report.unwrap();
    assert_eq!(report.total_entries, 40);
    assert_eq!(report.added, 40);
    assert_eq!(report.skipped_total(), 0);
    assert_eq!(
        env.count("SELECT count(*) FROM channels WHERE country_code IS NOT NULL"),
        34
    );
    // Every tvg-language value resolved (only the five entries without one have none).
    assert_eq!(
        env.count(
            "SELECT count(*) FROM channels c WHERE NOT EXISTS
                 (SELECT 1 FROM channel_languages l WHERE l.channel_id = c.id)"
        ),
        5
    );
    assert!(!env.id_of("Telefé").is_empty());

    let health = std::fs::read_to_string(format!("{samples}health_samples.m3u")).unwrap();
    env.add_m3u("health_samples.m3u", &health);
    assert_eq!(
        env.count(
            "SELECT count(*) FROM (SELECT stream_key FROM channels GROUP BY stream_key
                                   HAVING count(DISTINCT source_id) = 2)"
        ),
        3
    );
}

/// 004 T013: import, update, turning a source off and removing it keep primaries and search
/// text current (data-model.md `Channel.isPrimary`, `Channel.searchText`).
#[test]
fn source_changes_keep_primaries_and_search_text() {
    use streamshelf_lib::db::sources;
    use streamshelf_lib::discovery::primary;

    let env = env();
    let shared = "https://shared.invalid/live.m3u8";
    let a = env.add_library(
        "a.m3u",
        &[entry("Shared A", shared)
            .country("ES")
            .lang("Spanish")
            .group("News")],
    );
    let b = env.add_library(
        "b.m3u",
        &[
            entry("Shared B", shared),
            entry("Only B", "https://b.invalid/x"),
        ],
    );
    let primary_name = || -> Vec<String> {
        env.sql(|c| {
            c.prepare("SELECT name FROM channels WHERE is_primary = 1 ORDER BY name")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        })
    };
    let violations = || env.sql(|c| primary::violations(c).unwrap());
    assert_eq!(primary_name(), ["Only B", "Shared A"]);
    assert!(violations().is_empty());
    let search: String = env.sql(|c| {
        c.query_row(
            "SELECT search_text FROM channels WHERE name = 'Shared A'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    });
    assert_eq!(search, "shared a spain spanish news");

    // Update from file: the older source drops the shared stream, so B's copy takes over.
    env.update_playlist(&a.id, "a.m3u", &[("Renamed Á", "https://a.invalid/y")]);
    assert_eq!(primary_name(), ["Only B", "Renamed Á", "Shared B"]);
    let sort: String = env.sql(|c| {
        c.query_row(
            "SELECT sort_name FROM channels WHERE name = 'Renamed Á'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    });
    assert_eq!(sort, "renamed a");
    assert!(violations().is_empty());

    env.sql(|c| sources::set_enabled(c, &b.id, false).unwrap());
    assert_eq!(primary_name(), ["Renamed Á"]);
    assert!(violations().is_empty());

    env.sql(|c| sources::set_enabled(c, &b.id, true).unwrap());
    env.sql(|c| sources::remove(c, &a.id).unwrap());
    assert_eq!(primary_name(), ["Only B", "Shared B"]);
    assert!(violations().is_empty());
}

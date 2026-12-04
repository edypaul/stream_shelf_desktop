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

// ---------- 004 T017: US1 search, health and counts ----------

use streamshelf_lib::db::discover;
use streamshelf_lib::models::discover::{DiscoverPage, DiscoverQuery};
use streamshelf_lib::models::health::HealthFilter;

fn ask(env: &common::Env, query: &DiscoverQuery) -> DiscoverPage {
    env.sql(|c| discover::page(c, query, 0, 200).unwrap())
}

fn search(env: &common::Env, text: &str, health: HealthFilter) -> Vec<String> {
    names(&ask(
        env,
        &DiscoverQuery {
            text: text.to_owned(),
            health,
            ..DiscoverQuery::default()
        },
    ))
}

fn names(page: &DiscoverPage) -> Vec<String> {
    page.items.iter().map(|c| c.name.clone()).collect()
}

/// Two sources sharing one stream, with known health:
/// Working: Euronews, Telefé, Россия 24, Ñandú Kids; Unstable: TVE Internacional;
/// Not working: France 24; Not checked yet: Zulu Music, Shared (in both sources).
fn library() -> common::Env {
    let env = env();
    let shared = "https://shared.invalid/live.m3u8";
    let a = env.add_library(
        "a.m3u",
        &[
            entry("Euronews HD", "https://euronews.invalid/x")
                .country("FR")
                .lang("English;French")
                .group("News"),
            entry("Telefé", "https://telefe.invalid/x")
                .country("AR")
                .lang("Spanish")
                .group("Entertainment"),
            entry("Россия 24", "https://russia24.invalid/x")
                .country("RU")
                .lang("Russian")
                .group("News"),
            entry("France 24", "https://france24.invalid/x")
                .country("FR")
                .lang("French")
                .group("News"),
            entry("ES: TVE Internacional (1080p)", "https://tve.invalid/x")
                .country("ES")
                .lang("Spanish"),
            entry("Ñandú Kids", "https://nandu.invalid/x").group("Kids"),
            entry("Zulu Music", "https://zulu.invalid/x").group("Music"),
            entry("Shared", shared),
        ],
    );
    env.add_library("b.m3u", &[entry("Shared Copy", shared)]);
    let ids = env.ids_by_name(&a.id);
    for (name, check) in [
        ("Euronews", Check::Ok),
        ("Telefé", Check::Ok),
        ("Россия 24", Check::Ok),
        ("Ñandú Kids", Check::Ok),
        ("TVE Internacional", Check::Slow),
        ("France 24", Check::Fail),
    ] {
        env.record_history(&ids[name], &[check]);
    }
    env
}

#[test]
fn search_matches_inside_words_in_any_order() {
    let env = library();
    let all = HealthFilter::All;
    assert_eq!(
        search(&env, "news", all),
        ["Euronews", "France 24", "Россия 24"]
    );
    assert_eq!(search(&env, "uron", all), ["Euronews"]);
    assert_eq!(search(&env, "24 france", all), ["France 24"]);
    assert_eq!(search(&env, "france 24", all), ["France 24"]);
    assert_eq!(search(&env, "france news", all), ["Euronews", "France 24"]);
}

#[test]
fn search_ignores_case_and_accents() {
    let env = library();
    let all = HealthFilter::All;
    assert_eq!(search(&env, "telefe", all), ["Telefé"]);
    assert_eq!(search(&env, "TELEFÉ", all), ["Telefé"]);
    assert_eq!(search(&env, "nandu", all), ["Ñandú Kids"]);
    assert_eq!(search(&env, "РОССИЯ", all), ["Россия 24"]);
}

#[test]
fn search_covers_original_name_country_language_and_genre() {
    let env = library();
    let all = HealthFilter::All;
    assert_eq!(
        search(&env, "1080p", all),
        ["TVE Internacional"],
        "original name"
    );
    assert_eq!(search(&env, "argentina", all), ["Telefé"], "country name");
    assert_eq!(search(&env, "russian", all), ["Россия 24"], "language name");
    assert_eq!(search(&env, "music", all), ["Zulu Music"]);
    assert_eq!(search(&env, "kids", all), ["Ñandú Kids"], "genre label");
}

#[test]
fn special_characters_and_long_input_never_error() {
    let env = library();
    let all = HealthFilter::All;
    for text in [
        "%",
        "_",
        "\\",
        "'",
        "\"",
        "' OR 1=1 --",
        "%%__",
        "*",
        "{",
        "[a-z]",
    ] {
        assert_eq!(search(&env, text, all), Vec::<String>::new(), "{text:?}");
    }
    let long = "news ".repeat(50);
    assert_eq!(long.chars().count(), 250);
    assert_eq!(
        search(&env, &long, all),
        ["Euronews", "France 24", "Россия 24"]
    );
    assert_eq!(search(&env, &"x".repeat(250), all), Vec::<String>::new());
}

#[test]
fn empty_search_lists_everything_in_name_order_ignoring_accents() {
    let env = library();
    assert_eq!(
        search(&env, "  ", HealthFilter::All),
        [
            "Euronews",
            "France 24",
            "Ñandú Kids",
            "Shared",
            "Telefé",
            "TVE Internacional",
            "Zulu Music",
            "Россия 24",
        ]
    );
}

#[test]
fn shared_stream_listed_once() {
    let env = library();
    let found = search(&env, "shared", HealthFilter::All);
    assert_eq!(found, ["Shared"], "the older source's copy only");
}

#[test]
fn turned_off_source_hidden() {
    use streamshelf_lib::db::sources;
    let env = library();
    let a = env.sql(|c| {
        c.query_row(
            "SELECT id FROM sources WHERE display_name LIKE 'a%'",
            [],
            |r| r.get::<_, String>(0),
        )
        .unwrap()
    });
    env.sql(|c| sources::set_enabled(c, &a, false).unwrap());
    assert_eq!(search(&env, "", HealthFilter::All), ["Shared Copy"]);
    assert_eq!(
        search(&env, "telefe", HealthFilter::All),
        Vec::<String>::new()
    );
}

#[test]
fn default_health_hides_not_working_and_not_checked() {
    let env = library();
    let page = ask(&env, &DiscoverQuery::default());
    assert_eq!(
        names(&page),
        [
            "Euronews",
            "Ñandú Kids",
            "Telefé",
            "TVE Internacional",
            "Россия 24"
        ]
    );
    assert_eq!(page.total, 5);
    assert_eq!(page.hidden_by_health, 3, "France 24, Zulu Music, Shared");
}

#[test]
fn totals_follow_the_health_choice() {
    let env = library();
    let with = |health: HealthFilter, text: &str| {
        let p = ask(
            &env,
            &DiscoverQuery {
                text: text.to_owned(),
                health,
                ..DiscoverQuery::default()
            },
        );
        (p.total, p.hidden_by_health)
    };
    assert_eq!(with(HealthFilter::All, ""), (8, 0));
    assert_eq!(with(HealthFilter::Unavailable, ""), (1, 7));
    assert_eq!(with(HealthFilter::Unknown, ""), (2, 6));
    assert_eq!(with(HealthFilter::Playable, "news"), (2, 1));
    assert_eq!(with(HealthFilter::Playable, "nothing matches"), (0, 0));
}

#[test]
fn pages_are_stable_and_limit_is_clamped() {
    let env = library();
    let q = DiscoverQuery {
        health: HealthFilter::All,
        ..DiscoverQuery::default()
    };
    let page = |offset, limit| env.sql(|c| discover::page(c, &q, offset, limit).unwrap());
    let first = page(0, 3);
    let second = page(3, 3);
    assert_eq!(names(&first), ["Euronews", "France 24", "Ñandú Kids"]);
    assert_eq!(names(&second), ["Shared", "Telefé", "TVE Internacional"]);
    assert_eq!((first.total, second.offset), (8, 3));
    assert_eq!(page(0, 0).items.len(), 1, "limit 0 becomes 1");
    assert_eq!(page(0, 10_000).items.len(), 8);
}

#[test]
fn cards_carry_display_fields_but_no_addresses() {
    let env = library();
    let page = ask(
        &env,
        &DiscoverQuery {
            text: "tve".into(),
            ..DiscoverQuery::default()
        },
    );
    let card = &page.items[0];
    assert_eq!(card.name, "TVE Internacional");
    assert_eq!(card.country_code.as_deref(), Some("ES"));
    assert_eq!(card.country_name.as_deref(), Some("Spain"));
    assert_eq!(card.quality.as_deref(), Some("1080p"));
    assert!(card.last_checked_at.is_some());
    assert!(!card.has_logo);
    let json = serde_json::to_string(&page).unwrap();
    assert!(!json.contains("invalid"), "no stream address is sent");
}

#[test]
fn has_logo_reflects_a_stored_logo_address() {
    let env = env();
    env.add_library(
        "l.m3u",
        &[
            entry("With Logo", "https://a.invalid/x").logo("https://logo.invalid/a.png"),
            entry("Without Logo", "https://b.invalid/x"),
        ],
    );
    let page = ask(
        &env,
        &DiscoverQuery {
            health: HealthFilter::All,
            ..DiscoverQuery::default()
        },
    );
    let logo: Vec<(String, bool)> = page
        .items
        .iter()
        .map(|c| (c.name.clone(), c.has_logo))
        .collect();
    assert_eq!(
        logo,
        [
            ("With Logo".to_owned(), true),
            ("Without Logo".to_owned(), false)
        ]
    );
    assert!(
        !serde_json::to_string(&page)
            .unwrap()
            .contains("logo.invalid")
    );
}

/// SC-002: the first page with `total` and `hiddenByHealth` in under 150 ms at 50,000
/// channels (SQLite optimized, Rust in debug; research.md R4).
#[test]
fn fifty_thousand_channels_answer_quickly() {
    let env = env();
    env.bulk_library(50_000);
    let queries = [
        DiscoverQuery::default(),
        DiscoverQuery {
            text: "news".into(),
            ..DiscoverQuery::default()
        },
        DiscoverQuery {
            text: "channel 4 sport".into(),
            health: HealthFilter::All,
            ..DiscoverQuery::default()
        },
        DiscoverQuery {
            text: "zzz no match".into(),
            ..DiscoverQuery::default()
        },
    ];
    for q in &queries {
        // Warm the statement cache and the page cache once, as a running app would be.
        ask(&env, q);
        let started = Instant::now();
        let page = ask(&env, q);
        let took = started.elapsed();
        eprintln!("{:?}: {took:?}, total {}", q.text, page.total);
        assert!(
            took.as_millis() < 150,
            "{:?} took {took:?} (SC-002 budget 150 ms)",
            q.text
        );
    }
    let default = ask(&env, &DiscoverQuery::default());
    assert_eq!(default.total, 16_667, "every third channel is Working");
    assert_eq!(default.total + default.hidden_by_health, 50_000);
}

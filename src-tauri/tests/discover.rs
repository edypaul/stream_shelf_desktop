//! Discover queries over a fixture library (004 tasks T017, T026, T036). Local data only.

mod common;

use std::time::{Duration, Instant};

use common::{Check, TIMED_RUNS, entry, env, median_time, page_budget};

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
    // 007 T046 (research.md R14): warm up once, then the median of 5 runs.
    let budget = page_budget(150);
    for q in &queries {
        // Warm the statement cache and the page cache once, as a running app would be.
        ask(&env, q);
        let (took, page) = median_time(TIMED_RUNS, || ask(&env, q));
        eprintln!("{:?}: median {took:?}, total {}", q.text, page.total);
        assert!(
            took < budget,
            "{:?} took {took:?} (SC-002 budget {budget:?}, median of {TIMED_RUNS})",
            q.text
        );
    }
    let default = ask(&env, &DiscoverQuery::default());
    assert_eq!(default.total, 16_667, "every third channel is Working");
    assert_eq!(default.total + default.hidden_by_health, 50_000);
}

// ---------- 004 T026: US2 filters, facets and sorts ----------

use streamshelf_lib::errors::ErrorCode;
use streamshelf_lib::models::channel::Genre;
use streamshelf_lib::models::discover::{DiscoverFacets, DiscoverSort, FacetValue};

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).to_owned()).collect()
}

fn source_id(env: &common::Env, file: &str) -> String {
    env.sql(|c| {
        c.query_row(
            "SELECT id FROM sources WHERE display_name LIKE ?1 || '%'",
            [file],
            |r| r.get::<_, String>(0),
        )
        .unwrap()
    })
}

/// Every health, so only the filters decide.
fn every(query: DiscoverQuery) -> DiscoverQuery {
    DiscoverQuery {
        health: HealthFilter::All,
        ..query
    }
}

fn facets(env: &common::Env, query: &DiscoverQuery) -> DiscoverFacets {
    env.sql(|c| discover::facets(c, query).unwrap())
}

/// `(value, count)` pairs, in the order given.
fn counts(values: &[FacetValue]) -> Vec<(String, u32)> {
    values.iter().map(|v| (v.value.clone(), v.count)).collect()
}

fn pairs(values: &[(&str, u32)]) -> Vec<(String, u32)> {
    values.iter().map(|(v, n)| ((*v).to_owned(), *n)).collect()
}

#[test]
fn filters_alone_together_and_with_search() {
    let env = library();
    let a = source_id(&env, "a");
    let b = source_id(&env, "b");
    let q = DiscoverQuery::default;
    let cases: Vec<(&str, DiscoverQuery, Vec<&str>)> = vec![
        (
            "one country",
            DiscoverQuery {
                countries: strings(&["FR"]),
                ..q()
            },
            vec!["Euronews", "France 24"],
        ),
        (
            "two countries (union)",
            DiscoverQuery {
                countries: strings(&["FR", "AR"]),
                ..q()
            },
            vec!["Euronews", "France 24", "Telefé"],
        ),
        (
            "unknown country",
            DiscoverQuery {
                countries: strings(&["unknown"]),
                ..q()
            },
            vec!["Ñandú Kids", "Shared", "Zulu Music"],
        ),
        (
            "a country or unknown",
            DiscoverQuery {
                countries: strings(&["ES", "unknown"]),
                ..q()
            },
            vec!["Ñandú Kids", "Shared", "TVE Internacional", "Zulu Music"],
        ),
        (
            "one language",
            DiscoverQuery {
                languages: strings(&["es"]),
                ..q()
            },
            vec!["Telefé", "TVE Internacional"],
        ),
        (
            "two languages",
            DiscoverQuery {
                languages: strings(&["fr", "ru"]),
                ..q()
            },
            vec!["Euronews", "France 24", "Россия 24"],
        ),
        (
            "unknown language",
            DiscoverQuery {
                languages: strings(&["unknown"]),
                ..q()
            },
            vec!["Ñandú Kids", "Shared", "Zulu Music"],
        ),
        (
            "one genre",
            DiscoverQuery {
                genres: vec![Genre::News],
                ..q()
            },
            vec!["Euronews", "France 24", "Россия 24"],
        ),
        (
            "two genres",
            DiscoverQuery {
                genres: vec![Genre::Kids, Genre::Music],
                ..q()
            },
            vec!["Ñandú Kids", "Zulu Music"],
        ),
        (
            "country and language (intersection)",
            DiscoverQuery {
                countries: strings(&["FR"]),
                languages: strings(&["en"]),
                ..q()
            },
            vec!["Euronews"],
        ),
        (
            "country, genre and search",
            DiscoverQuery {
                text: "24".into(),
                countries: strings(&["FR", "RU"]),
                genres: vec![Genre::News],
                ..q()
            },
            vec!["France 24", "Россия 24"],
        ),
        (
            "source holding the primaries",
            DiscoverQuery {
                sources: vec![a.clone()],
                ..q()
            },
            vec![
                "Euronews",
                "France 24",
                "Ñandú Kids",
                "Shared",
                "Telefé",
                "TVE Internacional",
                "Zulu Music",
                "Россия 24",
            ],
        ),
        (
            "source whose only stream is listed under an older source",
            DiscoverQuery {
                sources: vec![b.clone()],
                ..q()
            },
            vec![],
        ),
        (
            "unknown source ID",
            DiscoverQuery {
                sources: strings(&["src_missing"]),
                ..q()
            },
            vec![],
        ),
    ];
    for (what, query, expected) in cases {
        assert_eq!(names(&ask(&env, &every(query))), expected, "{what}");
    }
}

#[test]
fn a_turned_off_source_matches_nothing() {
    use streamshelf_lib::db::sources;
    let env = library();
    let a = source_id(&env, "a");
    let b = source_id(&env, "b");
    env.sql(|c| sources::set_enabled(c, &a, false).unwrap());
    let only = |id: &str| {
        names(&ask(
            &env,
            &every(DiscoverQuery {
                sources: vec![id.to_owned()],
                ..DiscoverQuery::default()
            }),
        ))
    };
    assert_eq!(only(&a), Vec::<String>::new());
    assert_eq!(only(&b), ["Shared Copy"], "b's copy is now the primary");
}

#[test]
fn facets_count_values_given_the_search_and_other_filters() {
    let env = library();
    let a = source_id(&env, "a");
    let f = facets(
        &env,
        &every(DiscoverQuery {
            countries: strings(&["FR"]),
            ..DiscoverQuery::default()
        }),
    );
    // The country filter is left out of its own counts.
    assert_eq!(
        counts(&f.countries),
        pairs(&[("AR", 1), ("FR", 2), ("RU", 1), ("ES", 1), ("unknown", 3)])
    );
    assert_eq!(f.countries[0].label, "Argentina");
    assert_eq!(f.countries[4].label, "Unknown");
    // The other facets count French channels only; a channel with two languages counts in both.
    assert_eq!(counts(&f.languages), pairs(&[("en", 1), ("fr", 2)]));
    assert_eq!(f.languages[0].label, "English");
    assert_eq!(counts(&f.genres), pairs(&[("news", 2)]));
    assert_eq!(f.genres[0].label, "News");
    assert_eq!(counts(&f.sources), vec![(a.clone(), 2)]);
    assert_eq!(f.sources[0].label, "a", "the display name");
}

#[test]
fn facets_keep_chosen_values_with_no_matches() {
    let env = library();
    let f = facets(
        &env,
        &every(DiscoverQuery {
            text: "telefe".into(),
            countries: strings(&["FR"]),
            languages: strings(&["unknown"]),
            genres: vec![Genre::Documentary],
            sources: strings(&["src_missing"]),
            ..DiscoverQuery::default()
        }),
    );
    assert_eq!(
        counts(&f.countries),
        pairs(&[("FR", 0)]),
        "nothing else matches"
    );
    assert_eq!(f.countries[0].label, "France");
    assert_eq!(counts(&f.languages), pairs(&[("unknown", 0)]));
    assert_eq!(counts(&f.genres), pairs(&[("documentary", 0)]));
    assert_eq!(f.genres[0].label, "Documentary");
    assert_eq!(counts(&f.sources), pairs(&[("src_missing", 0)]));
    assert_eq!(f.sources[0].label, "Removed source");
}

#[test]
fn facets_follow_the_health_choice_and_count_every_health() {
    let env = library();
    let f = facets(&env, &DiscoverQuery::default());
    // Working and Unstable only: France 24 (Not working) is not counted under News.
    assert_eq!(
        counts(&f.genres),
        pairs(&[("entertainment", 1), ("kids", 1), ("news", 2), ("other", 1)])
    );
    assert_eq!(
        (
            f.health.playable,
            f.health.all,
            f.health.unavailable,
            f.health.unknown
        ),
        (5, 8, 1, 2)
    );
    let news = facets(
        &env,
        &DiscoverQuery {
            genres: vec![Genre::News],
            ..DiscoverQuery::default()
        },
    );
    assert_eq!(
        (
            news.health.playable,
            news.health.all,
            news.health.unavailable,
            news.health.unknown
        ),
        (2, 3, 1, 0)
    );
}

fn sorted(env: &common::Env, sort: DiscoverSort) -> Vec<String> {
    names(&ask(
        env,
        &every(DiscoverQuery {
            sort,
            ..DiscoverQuery::default()
        }),
    ))
}

#[test]
fn country_sort_puts_unknown_last() {
    let env = library();
    let order = sorted(&env, DiscoverSort::Country);
    assert_eq!(
        order,
        [
            "Telefé",
            "Euronews",
            "France 24",
            "Россия 24",
            "TVE Internacional",
            "Ñandú Kids",
            "Shared",
            "Zulu Music",
        ]
    );
}

#[test]
fn recently_added_sort_is_newest_first_then_name() {
    let env = library();
    env.sql(|c| {
        c.execute_batch(
            "UPDATE channels SET created_at = '2026-01-01T00:00:00.000Z';
             UPDATE channels SET created_at = '2026-03-01T00:00:00.000Z' WHERE name = 'Telefé';
             UPDATE channels SET created_at = '2026-02-01T00:00:00.000Z' WHERE name = 'Zulu Music';",
        )
        .unwrap();
    });
    assert_eq!(
        sorted(&env, DiscoverSort::RecentlyAdded),
        [
            "Telefé",
            "Zulu Music",
            "Euronews",
            "France 24",
            "Ñandú Kids",
            "Shared",
            "TVE Internacional",
            "Россия 24",
        ]
    );
}

#[test]
fn reliability_sort_uses_health_then_success_share_then_name() {
    let env = library();
    let a = source_id(&env, "a");
    let ids = env.ids_by_name(&a);
    // Telefé stays Working but with 2 of 3 recent checks successful.
    env.record_history(&ids["Telefé"], &[Check::Fail, Check::Ok]);
    let (ok, total): (i64, i64) = env.sql(|c| {
        c.query_row(
            "SELECT recent_ok, recent_total FROM channels WHERE name = 'Telefé'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    });
    assert_eq!((ok, total), (2, 3));
    assert_eq!(
        sorted(&env, DiscoverSort::Reliability),
        [
            "Euronews",
            "Ñandú Kids",
            "Россия 24",
            "Telefé",
            "TVE Internacional",
            "Shared",
            "Zulu Music",
            "France 24",
        ]
    );
}

#[test]
fn over_long_filter_lists_are_refused() {
    let many: Vec<String> = (0..51).map(|i| format!("v{i}")).collect();
    for query in [
        DiscoverQuery {
            countries: many.clone(),
            ..DiscoverQuery::default()
        },
        DiscoverQuery {
            languages: many.clone(),
            ..DiscoverQuery::default()
        },
        DiscoverQuery {
            sources: many,
            ..DiscoverQuery::default()
        },
    ] {
        assert_eq!(query.validate().unwrap_err().code, ErrorCode::Validation);
    }
}

/// SC-002: filter counts in under 300 ms at 50,000 channels; filtered pages stay under 150 ms.
#[test]
fn fifty_thousand_channels_facets_answer_quickly() {
    let env = env();
    env.bulk_library(50_000);
    let queries = [
        DiscoverQuery::default(),
        DiscoverQuery {
            text: "news".into(),
            ..DiscoverQuery::default()
        },
        DiscoverQuery {
            countries: strings(&["ES", "FR"]),
            languages: strings(&["es"]),
            genres: vec![Genre::News, Genre::Sports],
            health: HealthFilter::All,
            ..DiscoverQuery::default()
        },
        DiscoverQuery {
            languages: strings(&["unknown"]),
            sort: DiscoverSort::Reliability,
            ..DiscoverQuery::default()
        },
        DiscoverQuery {
            countries: strings(&["unknown"]),
            sort: DiscoverSort::Country,
            health: HealthFilter::All,
            ..DiscoverQuery::default()
        },
    ];
    // 007 T046 (research.md R14): warm up once, then the median of 5 runs.
    let facet_budget = Duration::from_millis(300);
    let budget = page_budget(150);
    for q in &queries {
        facets(&env, q);
        ask(&env, q);
        let (took, f) = median_time(TIMED_RUNS, || facets(&env, q));
        eprintln!("facets {q:?}: median {took:?}, all {}", f.health.all);
        assert!(
            took < facet_budget,
            "facets {q:?} took {took:?} (budget {facet_budget:?}, median of {TIMED_RUNS})"
        );

        let (took, page) = median_time(TIMED_RUNS, || ask(&env, q));
        eprintln!("page: median {took:?}, total {}", page.total);
        assert!(
            took < budget,
            "page {q:?} took {took:?} (budget {budget:?}, median of {TIMED_RUNS})"
        );
    }
}

// ---------- 004 T036: browse entries ----------

use streamshelf_lib::models::discover::{BrowseEntry, BrowseKind};

fn browse(env: &common::Env, kind: BrowseKind) -> Vec<(String, String, u32)> {
    env.sql(|c| discover::browse(c, kind).unwrap())
        .into_iter()
        .map(
            |BrowseEntry {
                 value,
                 label,
                 count,
             }| (value, label, count),
        )
        .collect()
}

fn entry_row(value: &str, label: &str, count: u32) -> (String, String, u32) {
    (value.to_owned(), label.to_owned(), count)
}

#[test]
fn browse_countries_count_working_channels_with_unknown_last() {
    let env = library();
    assert_eq!(
        browse(&env, BrowseKind::Country),
        [
            entry_row("AR", "Argentina", 1),
            entry_row("FR", "France", 1), // France 24 is Not working
            entry_row("RU", &country_name(&env, "RU"), 1),
            entry_row("ES", "Spain", 1),        // Unstable counts
            entry_row("unknown", "Unknown", 1), // Ñandú Kids; Zulu and Shared not checked
        ]
    );
}

fn country_name(env: &common::Env, code: &str) -> String {
    env.sql(|c| {
        c.query_row(
            "SELECT country_name FROM channels WHERE country_code = ?1 LIMIT 1",
            [code],
            |r| r.get(0),
        )
        .unwrap()
    })
}

#[test]
fn browse_languages_and_genres_list_zero_entries_too() {
    let env = library();
    assert_eq!(
        browse(&env, BrowseKind::Language),
        [
            entry_row("en", "English", 1),
            entry_row("fr", "French", 1),
            entry_row("ru", "Russian", 1),
            entry_row("es", "Spanish", 2),
            entry_row("unknown", "Unknown", 1),
        ]
    );
    assert_eq!(
        browse(&env, BrowseKind::Genre),
        [
            entry_row("entertainment", "Entertainment", 1),
            entry_row("kids", "Kids", 1),
            entry_row("music", "Music", 0), // Zulu Music is not checked yet
            entry_row("news", "News", 2),
            entry_row("other", "Other", 1), // TVE (Unstable); Shared not checked
        ]
    );
}

#[test]
fn browse_ignores_copies_and_turned_off_sources() {
    use streamshelf_lib::db::sources;
    let env = env();
    let a = env.add_library(
        "a.m3u",
        &[entry("Shared", "https://s.invalid/x")
            .country("ES")
            .lang("Spanish")],
    );
    let b = env.add_library(
        "b.m3u",
        &[
            entry("Shared Copy", "https://s.invalid/x").country("MX"),
            entry("Only B", "https://b.invalid/x").country("MX"),
        ],
    );
    env.mark("Shared", Check::Ok);
    let codes = |env: &common::Env| -> Vec<String> {
        browse(env, BrowseKind::Country)
            .into_iter()
            .map(|e| e.0)
            .collect()
    };
    assert_eq!(
        codes(&env),
        ["MX", "ES"],
        "the copy in b is not counted under MX"
    );
    let mx = &browse(&env, BrowseKind::Country)[0];
    assert_eq!(mx.2, 0);
    env.sql(|c| sources::set_enabled(c, &b.id, false).unwrap());
    assert_eq!(codes(&env), ["ES"]);
    env.sql(|c| sources::set_enabled(c, &a.id, false).unwrap());
    assert_eq!(browse(&env, BrowseKind::Country), Vec::new());
    assert_eq!(browse(&env, BrowseKind::Language), Vec::new());
    assert_eq!(browse(&env, BrowseKind::Genre), Vec::new());
}

// ---------- 010 T024: channels that can't be played here ----------

use streamshelf_lib::models::health::CannotPlay;

#[test]
fn cannot_play_channels_leave_the_default_and_have_their_own_choice() {
    let env = library();
    let telefe = env.id_of("Telefé");
    env.record_history(&telefe, &[Check::Unplayable(CannotPlay::VideoHevc)]);
    let names = |health: HealthFilter| -> Vec<String> {
        ask(
            &env,
            &DiscoverQuery {
                health,
                ..DiscoverQuery::default()
            },
        )
        .items
        .into_iter()
        .map(|c| c.name)
        .collect()
    };
    assert!(!names(HealthFilter::Playable).contains(&"Telefé".to_owned()));
    assert_eq!(names(HealthFilter::CannotPlay), ["Telefé"]);
    let all = ask(
        &env,
        &DiscoverQuery {
            health: HealthFilter::All,
            ..DiscoverQuery::default()
        },
    );
    let card = all.items.iter().find(|c| c.name == "Telefé").unwrap();
    assert_eq!(card.cannot_play, Some(CannotPlay::VideoHevc));
    assert!(
        all.items
            .iter()
            .filter(|c| c.name != "Telefé")
            .all(|c| c.cannot_play.is_none())
    );

    let f = facets(&env, &DiscoverQuery::default());
    assert_eq!(
        (f.health.playable, f.health.cannot_play, f.health.all),
        (4, 1, 8)
    );

    // Only Working or Unstable channels count: a stale code on a Not working channel
    // (never written by a check) is not listed.
    env.sql(|c| {
        c.execute(
            "UPDATE channels SET cannot_play = 'dash' WHERE name = 'France 24'",
            [],
        )
        .unwrap()
    });
    assert_eq!(names(HealthFilter::CannotPlay), ["Telefé"]);

    // A later playable pass clears it.
    env.record_history(&telefe, &[Check::Ok]);
    assert!(names(HealthFilter::CannotPlay).is_empty());
}

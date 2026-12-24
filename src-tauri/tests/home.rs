//! 008 Home screen: `get_home` through `AppState` (specs/008-home-screen quickstart.md).
//! Everything runs on temp databases; nothing contacts the internet.

mod common;

use common::{Check, Env, TIMED_RUNS, entry, env, median_time, page_budget};
use streamshelf_lib::db::sources;
use streamshelf_lib::models::channel::Genre;
use streamshelf_lib::models::home::{HomeHero, HomeRow, HomeView};

fn home(env: &Env) -> HomeView {
    env.state.home().unwrap()
}

fn recent_row(view: &HomeView) -> Option<(Vec<String>, u32)> {
    view.rows.iter().find_map(|row| match row {
        HomeRow::RecentlyPlayed { items, total } => {
            Some((items.iter().map(|e| e.name.clone()).collect(), *total))
        }
        _ => None,
    })
}

// ---------- 008 T008: User Story 1 ----------

#[test]
fn continue_watching_skips_unavailable_entries() {
    let env = env();
    env.add_library(
        "alpha.m3u",
        &[entry("Alpha", "https://alpha.example.com/live.m3u8")],
    );
    let beta = env.add_library(
        "beta.m3u",
        &[entry("Beta", "https://beta.example.com/live.m3u8")],
    );
    env.played("Alpha", 10);
    env.played("Beta", 1);
    env.sql(|c| sources::set_enabled(c, &beta.id, false).unwrap());

    let view = home(&env);
    match &view.hero {
        Some(HomeHero::ContinueWatching { card, played_at }) => {
            assert_eq!(
                card.name, "Alpha",
                "the newest entry is unavailable, so the next one"
            );
            assert_eq!(card.id, env.id_of("Alpha"));
            assert!(!played_at.is_empty());
        }
        other => panic!("expected continue watching, got {other:?}"),
    }
    let (names, total) = recent_row(&view).expect("a Recently Played row");
    assert_eq!(
        names,
        ["Beta", "Alpha"],
        "unavailable entries stay in the row"
    );
    assert_eq!(total, 2);
}

#[test]
fn history_off_means_no_recent_row() {
    let env = env();
    env.add_library(
        "alpha.m3u",
        &[entry("Alpha", "https://alpha.example.com/live.m3u8")],
    );
    env.played("Alpha", 1);
    env.set("keep_playback_history", "false");

    let view = home(&env);
    assert!(recent_row(&view).is_none());
    assert!(
        !matches!(view.hero, Some(HomeHero::ContinueWatching { .. })),
        "{:?}",
        view.hero
    );
}

#[test]
fn recent_row_holds_the_newest_12_with_total() {
    let env = env();
    let entries: Vec<_> = (0..15)
        .map(|i| {
            entry(
                &format!("Ch {i:02}"),
                &format!("https://c{i}.example.com/live.m3u8"),
            )
        })
        .collect();
    env.add_library("many.m3u", &entries);
    for i in 0..15 {
        // "Ch 14" is the newest.
        env.played(&format!("Ch {i:02}"), 100 - i);
    }
    let (names, total) = recent_row(&home(&env)).unwrap();
    assert_eq!(total, 15);
    assert_eq!(names.len(), 12);
    assert_eq!(names.first().map(String::as_str), Some("Ch 14"));
    assert_eq!(names.last().map(String::as_str), Some("Ch 03"));
}

#[test]
fn home_carries_no_stream_keys() {
    let env = env();
    env.add_library(
        "secret.m3u",
        &[entry(
            "Alpha",
            "https://alpha.example.com/live.m3u8?token=s3cret",
        )],
    );
    env.played("Alpha", 1);
    let key: String = env.sql(|c| {
        c.query_row("SELECT stream_key FROM channels", [], |r| r.get(0))
            .unwrap()
    });
    let json = serde_json::to_string(&home(&env)).unwrap();
    assert!(json.contains("Alpha"), "{json}");
    for secret in [
        key.as_str(),
        "alpha.example.com",
        "s3cret",
        "secret.m3u",
        "streamKey",
    ] {
        assert!(!json.contains(secret), "{secret} in {json}");
    }
}

// ---------- 008 T017: User Story 2 ----------

fn featured(view: &HomeView) -> Option<String> {
    match &view.hero {
        Some(HomeHero::Featured { card }) => Some(card.name.clone()),
        _ => None,
    }
}

/// The genre rows: (genre, names, more).
fn genre_rows(view: &HomeView) -> Vec<(Genre, Vec<String>, bool)> {
    view.rows
        .iter()
        .filter_map(|row| match row {
            HomeRow::Genre { genre, items, more } => Some((
                *genre,
                items.iter().map(|c| c.name.clone()).collect(),
                *more,
            )),
            _ => None,
        })
        .collect()
}

fn recently_added(view: &HomeView) -> Option<(Vec<String>, bool)> {
    view.rows.iter().find_map(|row| match row {
        HomeRow::RecentlyAdded { items, more } => {
            Some((items.iter().map(|c| c.name.clone()).collect(), *more))
        }
        _ => None,
    })
}

fn row_kinds(view: &HomeView) -> Vec<String> {
    view.rows
        .iter()
        .map(|row| match row {
            HomeRow::RecentlyPlayed { .. } => "recently_played".to_owned(),
            HomeRow::Playlists { .. } => "playlists".to_owned(),
            HomeRow::Genre { genre, .. } => genre.as_str().to_owned(),
            HomeRow::RecentlyAdded { .. } => "recently_added".to_owned(),
        })
        .collect()
}

#[test]
fn featured_is_the_most_reliable_working_channel() {
    let env = env();
    env.genre_library();
    // Every Working channel has one good check; the tie goes to the name, as in Discover.
    assert_eq!(featured(&home(&env)).as_deref(), Some("General Working"));
    // A failure before its good check lowers "General Working"'s record of success.
    env.mark("General Working", Check::Fail);
    env.mark("General Working", Check::Ok);
    assert_eq!(featured(&home(&env)).as_deref(), Some("Kids Working"));
}

#[test]
fn no_working_channel_means_no_featured() {
    let env = env();
    env.add_library(
        "slow.m3u",
        &[entry("Only Unstable", "https://slow.example.com/live.m3u8").group("News")],
    );
    env.mark("Only Unstable", Check::Slow);
    let view = home(&env);
    assert_eq!(
        view.hero,
        Some(HomeHero::None),
        "Unstable is never featured"
    );
    assert_eq!(
        genre_rows(&view)[0].1,
        ["Only Unstable"],
        "but it is in its genre row"
    );
}

#[test]
fn genre_rows_hold_only_playable_channels_once_per_stream() {
    let env = env();
    env.genre_library();
    // A second source listing the same News stream: still one card.
    env.add_library(
        "copy.m3u",
        &[entry("News Working copy", "https://g0.example.com/live.m3u8").group("News")],
    );
    let rows = genre_rows(&home(&env));
    assert_eq!(
        rows,
        [
            (
                Genre::News,
                vec!["News Working".to_owned(), "News Unstable".to_owned()],
                false
            ),
            (Genre::Movies, vec!["Movies Working".to_owned()], false),
            (Genre::Sports, vec!["Sports Working".to_owned()], false),
            (Genre::Music, vec!["Music Unstable".to_owned()], false),
            (Genre::Kids, vec!["Kids Working".to_owned()], false),
        ]
    );
}

#[test]
fn a_genre_row_holds_12_and_says_there_are_more() {
    let env = env();
    let entries: Vec<_> = (0..14)
        .map(|i| {
            entry(
                &format!("News {i:02}"),
                &format!("https://n{i}.example.com/live.m3u8"),
            )
            .group("News")
        })
        .collect();
    env.add_library("news.m3u", &entries);
    for i in 0..14 {
        env.mark(&format!("News {i:02}"), Check::Ok);
    }
    let rows = genre_rows(&home(&env));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1.len(), 12);
    assert!(rows[0].2, "a 13th exists");
}

#[test]
fn empty_genre_has_no_row() {
    let env = env();
    env.add_library(
        "news.m3u",
        &[entry("Only News", "https://n.example.com/live.m3u8").group("News")],
    );
    env.mark("Only News", Check::Ok);
    let rows = genre_rows(&home(&env));
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), [Genre::News]);
}

#[test]
fn general_channels_are_in_no_genre_row() {
    let env = env();
    env.genre_library();
    for (_, names, _) in genre_rows(&home(&env)) {
        assert!(!names.iter().any(|n| n == "General Working"), "{names:?}");
    }
}

#[test]
fn recently_added_skips_not_working() {
    let env = env();
    env.genre_library();
    // Added later, so first.
    env.add_library(
        "late.m3u",
        &[entry("Late Arrival", "https://late.example.com/live.m3u8")],
    );
    let (names, more) = recently_added(&home(&env)).expect("a Recently added row");
    assert_eq!(names.first().map(String::as_str), Some("Late Arrival"));
    assert!(
        names.iter().any(|n| n == "News Unchecked"),
        "Not checked yet is included"
    );
    assert!(
        !names.iter().any(|n| n == "News Broken"),
        "Not working is left out"
    );
    assert_eq!(names.len(), 9, "{names:?}");
    assert!(!more);
}

#[test]
fn rows_come_in_the_fr003_order() {
    let env = env();
    env.genre_library();
    env.played("News Working", 1);
    env.playlist_with("Evening", &["News Working"]);
    assert_eq!(
        row_kinds(&home(&env)),
        [
            "recently_played",
            "playlists",
            "news",
            "movies",
            "sports",
            "music",
            "kids",
            "recently_added"
        ]
    );
}

// ---------- 008 T022: User Story 3 ----------

fn playlists_row(view: &HomeView) -> Option<(Vec<String>, u32)> {
    view.rows.iter().find_map(|row| match row {
        HomeRow::Playlists { items, total } => {
            Some((items.iter().map(|p| p.name.clone()).collect(), *total))
        }
        _ => None,
    })
}

#[test]
fn playlists_newest_change_first() {
    let env = env();
    env.genre_library();
    assert!(playlists_row(&home(&env)).is_none(), "no playlists: no row");

    for i in 0..14 {
        env.playlist_with(&format!("List {i:02}"), &[]);
    }
    // Changing a playlist moves it to the front (timestamps are in milliseconds).
    std::thread::sleep(std::time::Duration::from_millis(5));
    let first = env.state.list_playlists().unwrap()[0].clone();
    env.state
        .add_to_playlist(&first.id, &env.id_of("News Working"))
        .unwrap();

    let (names, total) = playlists_row(&home(&env)).unwrap();
    assert_eq!(total, 14);
    assert_eq!(names.len(), 12);
    assert_eq!(
        names[0], first.name,
        "the playlist changed last comes first"
    );

    // With every source turned off, the playlists row is still shown.
    let all = env.sql(|c| sources::list(c).unwrap());
    for source in all {
        env.sql(|c| sources::set_enabled(c, &source.id, false).unwrap());
    }
    let view = home(&env);
    assert_eq!(view.state, streamshelf_lib::models::home::HomeState::AllOff);
    assert_eq!(row_kinds(&view), ["playlists"]);
}

// ---------- 008 T027: speed (research.md R11, SC-001) ----------

/// `get_home` with 50,000 channels, a full history (200 plays) and a few playlists: the
/// median of 5 runs after a warm-up stays within a Discover page's budget.
#[test]
fn home_with_50000_channels_is_fast() {
    let env = env();
    env.bulk_library(50_000);
    env.sql(|c| {
        c.execute(
            "INSERT INTO playback_history (stream_key, channel_name, last_played_at)
             SELECT stream_key, name, printf('2026-12-08T10:%02d:%02d.000Z', rowid / 60 % 60, rowid % 60)
             FROM channels ORDER BY rowid LIMIT 200",
            [],
        )
        .unwrap();
        // The bulk library has Working channels only in News and Kids: make a fifth of the
        // Sports, Movies and Music channels Unstable so every genre row has work to do.
        c.execute(
            "UPDATE channels SET health_status = 'degraded'
             WHERE CAST(substr(id, 6) AS INTEGER) % 6 IN (1, 2, 4)
               AND CAST(substr(id, 6) AS INTEGER) % 5 = 0",
            [],
        )
        .unwrap()
    });
    for i in 0..5 {
        env.playlist_with(&format!("List {i}"), &[]);
    }
    let budget = page_budget(150);
    env.state.home().unwrap(); // warm-up
    let (took, view) = median_time(TIMED_RUNS, || env.state.home().unwrap());
    eprintln!(
        "get_home with 50,000 channels: median {took:?}, {} rows",
        view.rows.len()
    );
    assert_eq!(view.rows.len(), 8, "every row has something to show");
    assert!(
        took < budget,
        "get_home took {took:?} (budget {budget:?}, median of {TIMED_RUNS})"
    );
}

// ---------- 010 T024: channels that can't be played here ----------

#[test]
fn channels_that_cant_play_here_stay_off_home_but_keep_their_label() {
    use streamshelf_lib::models::health::CannotPlay;
    let env = env();
    env.genre_library();
    let before = home(&env).library.playable;
    env.mark("General Working", Check::Unplayable(CannotPlay::VideoHevc));
    env.mark("Kids Working", Check::Unplayable(CannotPlay::Flv));
    let list = env.playlist_with("Mine", &["Kids Working"]);

    let view = home(&env);
    assert_eq!(featured(&view).as_deref(), Some("Movies Working"));
    // (After this, Continue watching takes the hero's place.)
    env.played("Kids Working", 1);
    assert!(
        genre_rows(&view).iter().all(|(g, _, _)| *g != Genre::Kids),
        "Kids has no playable channel left"
    );
    assert_eq!(view.library.playable, before - 2);

    // Recently Played and playlists still list it, with the label.
    let recent = env.state.list_recent(0, 10).unwrap();
    let kids = recent
        .items
        .iter()
        .find(|e| e.name == "Kids Working")
        .unwrap();
    assert_eq!(kids.cannot_play, Some(CannotPlay::Flv));
    let entries = env.state.list_playlist_entries(&list.id, 0, 10).unwrap();
    assert_eq!(entries.items[0].cannot_play, Some(CannotPlay::Flv));
}

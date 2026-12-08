//! 008 Home screen: `get_home` through `AppState` (specs/008-home-screen quickstart.md).
//! Everything runs on temp databases; nothing contacts the internet.

mod common;

use common::{Env, entry, env};
use streamshelf_lib::db::sources;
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

//! 006 integration tests: playlists against temporary databases (tasks T013 and later; spec
//! FR-003, FR-006). No network access anywhere.

mod common;

use std::sync::Arc;

use common::{Recording, TIMED_RUNS, env, fast_tuning, logs, median_time, page_budget, streams};
use streamshelf_lib::db::{history, sources};
use streamshelf_lib::models::playlist::AddToPlaylistResult;
use streamshelf_lib::models::scan::ScanTrigger;
use streamshelf_lib::state::AppState;

fn entry_names(env: &common::Env, playlist_id: &str) -> Vec<String> {
    env.state
        .list_playlist_entries(playlist_id, 0, 200)
        .unwrap()
        .items
        .into_iter()
        .map(|e| e.name)
        .collect()
}

#[test]
fn delete_keeps_channels_history_and_other_playlists() {
    let env = env();
    env.playlist_library();
    let doomed = env.playlist_with("Doomed Mix", &["Alpha News", "Beta Sport"]);
    let kept = env.playlist_with("Kept Mix", &["Alpha News"]);
    let alpha = env.id_of("Alpha News");
    env.sql(|c| {
        let key: String = c
            .query_row(
                "SELECT stream_key FROM channels WHERE id = ?1",
                [&alpha],
                |r| r.get(0),
            )
            .unwrap();
        history::record(c, &key, "Alpha News", "2026-12-06T10:00:00.000Z").unwrap();
    });
    let channels = env.count("SELECT count(*) FROM channels");

    env.state.delete_playlist(&doomed.id).unwrap();

    assert_eq!(
        env.state.get_playlist(&doomed.id).unwrap_err().message,
        "This playlist no longer exists."
    );
    assert_eq!(env.count("SELECT count(*) FROM channels"), channels);
    assert_eq!(env.count("SELECT count(*) FROM playback_history"), 1);
    assert_eq!(entry_names(&env, &kept.id), ["Alpha News"]);
    let lines = logs();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("playlist deleted entries=2"))
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("playlist created entries=0"))
    );
    assert!(
        lines
            .iter()
            .all(|l| !l.contains("Doomed Mix") && !l.contains("alpha.test")),
        "no names or addresses in logs"
    );
}

#[test]
fn same_stream_once_per_playlist() {
    let env = env();
    env.playlist_library();
    let p = env.playlist_with("Mix", &["Alpha News"]);
    let again = env
        .state
        .add_to_playlist(&p.id, &env.id_of("Alpha News"))
        .unwrap();
    assert!(matches!(again, AddToPlaylistResult::AlreadyThere { .. }));
    assert_eq!(env.state.get_playlist(&p.id).unwrap().entry_count, 1);
    // One channel in two playlists (FR-005).
    let other = env.playlist_with("Other", &["Alpha News"]);
    assert_eq!(env.state.get_playlist(&other.id).unwrap().entry_count, 1);
}

#[test]
fn two_sources_same_stream_is_one_entry() {
    let env = env();
    let library = env.playlist_library();
    let p = env.playlist_with("Mix", &["Shared News"]);
    let again = env
        .state
        .add_to_playlist(&p.id, &env.id_of("Shared Again"))
        .unwrap();
    assert!(matches!(again, AddToPlaylistResult::AlreadyThere { .. }));
    let rows = env
        .state
        .playlists_for_channel(&env.id_of("Shared Again"))
        .unwrap();
    assert!(rows[0].contains);

    // The source the entry was added from goes; the other still lists the stream, so the
    // entry stays connected, now to that source's channel.
    env.sql(|c| sources::remove(c, &library.news.id)).unwrap();
    let page = env.state.list_playlist_entries(&p.id, 0, 200).unwrap();
    assert_eq!(page.total, 1);
    let entry = &page.items[0];
    assert_eq!(
        entry.channel_id.as_deref(),
        Some(env.id_of("Shared Again").as_str())
    );
    assert_eq!(entry.name, "Shared Again");
}

// 006 T031 (Story 2, SC-004).
#[test]
fn order_survives_restart() {
    let env = env();
    env.playlist_library();
    let p = env.playlist_with(
        "Mix",
        &["Alpha News", "Shared News", "Beta Sport", "Gamma Kids"],
    );
    let gamma = env
        .state
        .list_playlist_entries(&p.id, 3, 1)
        .unwrap()
        .items
        .remove(0);
    let moved = env
        .state
        .move_playlist_entry(&p.id, &gamma.entry_id, 0)
        .unwrap();
    assert_eq!((moved.position, moved.total), (0, 4));
    let alpha = env
        .state
        .list_playlist_entries(&p.id, 1, 1)
        .unwrap()
        .items
        .remove(0);
    env.state
        .move_playlist_entry(&p.id, &alpha.entry_id, 2)
        .unwrap();
    let before = entry_names(&env, &p.id);
    assert_eq!(
        before,
        ["Gamma Kids", "Shared News", "Alpha News", "Beta Sport"]
    );

    env.state.close();
    let reopened = AppState::initialize_with(
        &env.dir.path().join("data"),
        "0.1.0".into(),
        Some(Arc::clone(&env.net)),
        fast_tuning(),
    );
    let names: Vec<String> = reopened
        .list_playlist_entries(&p.id, 0, 200)
        .unwrap()
        .items
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, before);
    reopened.close();
}

// ---------- 006 T032, T033: source changes (Story 3, SC-004) ----------

/// `(entry ID, connected, name)` in playlist order.
fn shape(env: &common::Env, playlist_id: &str) -> Vec<(String, bool, String)> {
    env.state
        .list_playlist_entries(playlist_id, 0, 200)
        .unwrap()
        .items
        .into_iter()
        .map(|e| (e.entry_id, e.channel_id.is_some(), e.name))
        .collect()
}

fn ids(shape: &[(String, bool, String)]) -> Vec<String> {
    shape.iter().map(|(id, _, _)| id.clone()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn order_survives_source_changes_and_scans() {
    let env = env();
    let library = env.playlist_library();
    let p = env.playlist_with(
        "Mix",
        &["Gamma Kids", "Alpha News", "Beta Sport", "Shared News"],
    );
    let order = ids(&shape(&env, &p.id));
    assert!(
        shape(&env, &p.id)
            .iter()
            .all(|(_, connected, _)| *connected)
    );

    // A full scan (the *.test library hosts do not resolve: local failures only).
    env.state
        .scans()
        .start(ScanTrigger::Manual, true, Recording::new())
        .unwrap();
    env.state.scans().wait_idle().await;
    assert_eq!(ids(&shape(&env, &p.id)), order, "after a scan");

    // Re-importing a source.
    env.update_playlist(
        &library.kids.id,
        "kids.m3u",
        &[
            ("Gamma Kids", streams::GAMMA),
            ("Delta Music", streams::DELTA),
        ],
    );
    assert_eq!(ids(&shape(&env, &p.id)), order, "after a re-import");

    // Turning a source off and on.
    env.sql(|c| sources::set_enabled(c, &library.kids.id, false))
        .unwrap();
    let off = shape(&env, &p.id);
    assert_eq!(ids(&off), order);
    assert_eq!(off[0], (order[0].clone(), false, "Gamma Kids".to_owned()));
    assert!(off[1..].iter().all(|(_, connected, _)| *connected));
    env.sql(|c| sources::set_enabled(c, &library.kids.id, true))
        .unwrap();
    assert!(
        shape(&env, &p.id)
            .iter()
            .all(|(_, connected, _)| *connected)
    );

    // Removing a source: its own stream is no longer connected; the shared one still is.
    env.sql(|c| sources::remove(c, &library.news.id)).unwrap();
    let removed = shape(&env, &p.id);
    assert_eq!(ids(&removed), order, "after a removal");
    assert_eq!(
        removed[1],
        (order[1].clone(), false, "Alpha News".to_owned())
    );
    assert!(removed[3].1, "Shared News is still listed by `more`");
    assert_eq!(env.state.get_playlist(&p.id).unwrap().entry_count, 4);
}

#[test]
fn entries_reconnect_when_a_source_lists_the_stream_again() {
    let env = env();
    let library = env.playlist_library();
    let p = env.playlist_with("Mix", &["Alpha News", "Shared News"]);
    env.sql(|c| sources::remove(c, &library.news.id)).unwrap();
    assert!(!shape(&env, &p.id)[0].1);

    // Re-adding the file (with a new name) reconnects the entry, with current details.
    env.add_playlist(
        "news-again.m3u",
        &[
            ("Alpha Info", streams::ALPHA),
            ("Shared News", streams::SHARED),
        ],
    );
    let page = env.state.list_playlist_entries(&p.id, 0, 200).unwrap();
    let alpha = &page.items[0];
    assert_eq!(
        alpha.channel_id.as_deref(),
        Some(env.id_of("Alpha Info").as_str())
    );
    assert_eq!(alpha.name, "Alpha Info");
    assert!(alpha.health_status.is_some());

    // A stream listed by two sources stays connected when one is turned off.
    env.sql(|c| sources::set_enabled(c, &library.more.id, false))
        .unwrap();
    assert!(shape(&env, &p.id)[1].1);
}

#[test]
fn snapshot_follows_the_channel() {
    let env = env();
    let library = env.playlist_library();
    let p = env.playlist_with("Mix", &["Gamma Kids"]);
    env.sql(|c| {
        c.execute(
            "UPDATE playlists SET updated_at = '2000-01-01T00:00:00.000Z' WHERE id = ?1",
            [&p.id],
        )
    })
    .unwrap();
    env.update_playlist(
        &library.kids.id,
        "kids.m3u",
        &[
            ("Gamma Junior", streams::GAMMA),
            ("Delta Music", streams::DELTA),
        ],
    );
    assert_eq!(shape(&env, &p.id)[0].2, "Gamma Junior");
    let saved: String = env.sql(|c| {
        c.query_row(
            "SELECT name FROM playlist_entries WHERE playlist_id = ?1",
            [&p.id],
            |r| r.get(0),
        )
        .unwrap()
    });
    assert_eq!(saved, "Gamma Junior");
    assert_eq!(
        env.state.get_playlist(&p.id).unwrap().updated_at,
        "2000-01-01T00:00:00.000Z",
        "a refresh is not a user change"
    );
}

/// SC-003: each 200-row page of a 5,000-entry playlist in under 100 ms, and a move in under
/// 100 ms (SQLite optimized, Rust in debug, as Phase 4's timing tests; 006 T064).
#[test]
fn page_of_5000_entry_playlist_is_fast() {
    use std::time::Instant;
    let env = env();
    env.bulk_library(2_500);
    let p = env.big_playlist("Big", 5_000);
    assert_eq!(p.entry_count, 5_000);
    // Warm the statement and page caches once, as a running app would be.
    env.state.list_playlist_entries(&p.id, 0, 200).unwrap();
    // 007 T046 (research.md R14): the median of 5 runs for each page.
    let mut slowest = std::time::Duration::ZERO;
    for offset in (0..5_000).step_by(200) {
        let (took, page) = median_time(TIMED_RUNS, || {
            env.state.list_playlist_entries(&p.id, offset, 200).unwrap()
        });
        slowest = slowest.max(took);
        assert_eq!(page.items.len(), 200);
        assert!(
            page.items[0].channel_id.is_some(),
            "even rows are connected"
        );
        assert!(page.items[1].channel_id.is_none(), "odd rows are not");
    }
    eprintln!("slowest page median {slowest:?}");
    // SC-003's 100 ms, doubled in debug builds as for Discover (007 research.md R14).
    let budget = page_budget(100);
    assert!(
        slowest < budget,
        "a page took {slowest:?} (SC-003 budget {budget:?}, median of {TIMED_RUNS})"
    );

    // Each run moves the entry now at the top to the bottom; only the move is timed.
    let mut times = Vec::new();
    for _ in 0..TIMED_RUNS {
        let first = env.state.list_playlist_entries(&p.id, 0, 1).unwrap().items[0]
            .entry_id
            .clone();
        let started = Instant::now();
        let moved = env.state.move_playlist_entry(&p.id, &first, 4_999).unwrap();
        times.push(started.elapsed());
        assert_eq!((moved.position, moved.total), (4_999, 5_000));
    }
    times.sort();
    let took = times[TIMED_RUNS / 2];
    eprintln!("move median {took:?}");
    assert!(
        took < budget,
        "the move took {took:?} (budget {budget:?}, median of {TIMED_RUNS})"
    );
}

//! 006 integration tests: playlists against temporary databases (tasks T013 and later; spec
//! FR-003, FR-006). No network access anywhere.

mod common;

use std::sync::Arc;

use common::{env, fast_tuning, logs};
use streamshelf_lib::db::{history, sources};
use streamshelf_lib::models::playlist::AddToPlaylistResult;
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

//! 006 integration tests: export and import against temporary databases and folders (tasks
//! T045 and later; spec FR-018–FR-021). The Tauri-free export functions are called with temp
//! paths; no dialog and no network.

mod common;

use std::collections::BTreeSet;
use std::fs;

use common::{env, logs, streams};
use serde_json::Value;
use streamshelf_lib::db::sources;
use streamshelf_lib::models::playlist::ExportOutcome;

fn keys(value: &Value) -> BTreeSet<&str> {
    value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

#[test]
fn export_has_no_settings_or_health() {
    let env = env();
    env.playlist_library();
    let p = env.playlist_with("Morning News", &["Alpha News", "Beta Sport"]);
    env.sql(|c| {
        c.execute(
            "UPDATE channels SET health_status = 'unavailable',
                                 last_checked_at = '2026-12-06T10:00:00.000Z'",
            [],
        )
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out");

    let export = env
        .state
        .prepare_json_export(Some(std::slice::from_ref(&p.id)))
        .unwrap();
    assert_eq!(
        export.suggested_file_name(),
        "Morning News.streamshelf.json"
    );
    let outcome = env.state.write_json_export(&export, &path).unwrap();
    assert_eq!(
        outcome,
        ExportOutcome::Saved {
            file_name: "out.streamshelf.json".to_owned(),
            playlists: 1,
            entries: 2,
            left_out: 0,
        }
    );

    let text = fs::read_to_string(dir.path().join("out.streamshelf.json")).unwrap();
    assert!(text.ends_with("}\n"));
    let doc: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        keys(&doc),
        BTreeSet::from(["format", "version", "exportedAt", "app", "playlists"])
    );
    assert_eq!(doc["format"], "streamshelf-playlists");
    assert_eq!(doc["version"], 1);
    let playlist = &doc["playlists"][0];
    assert_eq!(
        keys(playlist),
        BTreeSet::from(["name", "description", "createdAt", "updatedAt", "channels"])
    );
    let channel = &playlist["channels"][0];
    assert_eq!(
        keys(channel),
        BTreeSet::from([
            "name",
            "streamUrl",
            "logoUrl",
            "countryCode",
            "languages",
            "genres",
            "sourceName",
            "channelId"
        ])
    );
    assert_eq!(channel["name"], "Alpha News");
    assert_eq!(channel["streamUrl"], streams::ALPHA);
    for word in ["unavailable", "health", "lastChecked", "settings", "pl_"] {
        assert!(!text.contains(word), "{word} must not be exported");
    }
    let line = logs()
        .into_iter()
        .find(|l| l.contains("file=out.streamshelf.json"))
        .unwrap();
    assert!(line.contains(
        "playlists exported format=json playlists=1 entries=2 file=out.streamshelf.json"
    ));
    assert!(!line.contains("Morning"), "no playlist name in the log");
    assert!(!line.contains(&dir.path().to_string_lossy().into_owned()));
}

#[test]
fn export_all_lists_playlists_a_to_z() {
    let env = env();
    env.playlist_library();
    env.playlist_with("zebra", &["Alpha News"]);
    env.playlist_with("Apple", &["Beta Sport", "Gamma Kids"]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("all.streamshelf.json");
    let export = env.state.prepare_json_export(None).unwrap();
    assert!(
        export
            .suggested_file_name()
            .starts_with("StreamShelf playlists ")
    );
    env.state.write_json_export(&export, &path).unwrap();
    let doc: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let names: Vec<_> = doc["playlists"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Apple", "zebra"]);
    let order: Vec<_> = doc["playlists"][0]["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["Beta Sport", "Gamma Kids"]);
}

#[test]
fn export_refreshes_snapshots_first() {
    let env = env();
    let library = env.playlist_library();
    let p = env.playlist_with("Mix", &["Gamma Kids"]);
    env.update_playlist(
        &library.kids.id,
        "kids.m3u",
        &[
            ("Gamma Junior", streams::GAMMA),
            ("Delta Music", streams::DELTA),
        ],
    );
    let saved = || -> String {
        env.sql(|c| {
            c.query_row(
                "SELECT name FROM playlist_entries WHERE playlist_id = ?1",
                [&p.id],
                |r| r.get(0),
            )
            .unwrap()
        })
    };
    assert_eq!(saved(), "Gamma Kids", "not refreshed until read");

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mix.streamshelf.json");
    let export = env
        .state
        .prepare_json_export(Some(std::slice::from_ref(&p.id)))
        .unwrap();
    env.state.write_json_export(&export, &path).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"name\": \"Gamma Junior\""));
    assert!(!text.contains("Gamma Kids"));
    assert_eq!(saved(), "Gamma Junior");
}

#[test]
fn a_missing_playlist_or_folder_is_an_error() {
    let env = env();
    let err = env
        .state
        .prepare_json_export(Some(&["pl_gone".to_owned()]))
        .unwrap_err();
    assert_eq!(err.message, "This playlist no longer exists.");

    env.playlist_library();
    let p = env.playlist_with("Mix", &["Alpha News"]);
    let dir = tempfile::tempdir().unwrap();
    let export = env.state.prepare_m3u_export(&p.id).unwrap();
    let err = env
        .state
        .write_m3u_export(&export, &dir.path().join("missing").join("mix.m3u"))
        .unwrap_err();
    assert_eq!(
        err.message,
        "The file could not be saved: the folder no longer exists."
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn m3u_export_reimports_as_a_source_with_the_same_keys() {
    let env = env();
    let library = env.playlist_library();
    let p = env.playlist_with(
        "Everything",
        &["Delta Music", "Alpha News", "Shared News", "Gamma Kids"],
    );
    let dir = tempfile::tempdir().unwrap();
    let export = env.state.prepare_m3u_export(&p.id).unwrap();
    assert_eq!(export.suggested_file_name(), "Everything.m3u");
    let path = dir.path().join("Everything.m3u");
    let outcome = env.state.write_m3u_export(&export, &path).unwrap();
    assert_eq!(
        outcome,
        ExportOutcome::Saved {
            file_name: "Everything.m3u".to_owned(),
            playlists: 1,
            entries: 4,
            left_out: 0,
        }
    );

    // Every source goes; the entries are no longer in your sources.
    for source in [&library.news, &library.more, &library.kids] {
        env.sql(|c| sources::remove(c, &source.id)).unwrap();
    }
    let connected = |env: &common::Env| -> Vec<bool> {
        env.state
            .list_playlist_entries(&p.id, 0, 200)
            .unwrap()
            .items
            .iter()
            .map(|e| e.channel_id.is_some())
            .collect()
    };
    assert_eq!(connected(&env), [false; 4]);

    // The exported file, added as a source, reconnects every entry in the same order.
    env.add_bytes("Everything.m3u", &fs::read(&path).unwrap());
    assert_eq!(connected(&env), [true; 4]);
    let names: Vec<_> = env
        .state
        .list_playlist_entries(&p.id, 0, 200)
        .unwrap()
        .items
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(
        names,
        ["Delta Music", "Alpha News", "Shared News", "Gamma Kids"]
    );
}

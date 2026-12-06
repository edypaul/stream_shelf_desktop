//! 006 integration tests: export and import against temporary databases and folders (tasks
//! T045 and later; spec FR-018–FR-021). The Tauri-free export functions are called with temp
//! paths; no dialog and no network.

mod common;

use std::collections::BTreeSet;
use std::fs;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{Env, Recording, at, env, logs, serve_delayed, streams};
use serde_json::{Value, json};
use streamshelf_lib::db::sources;
use streamshelf_lib::models::playlist::{
    ExportOutcome, ImportChoice, ImportMode, ImportPreview, ImportPreviewPlaylist,
};
use streamshelf_lib::models::scan::{ScanState, ScanTrigger};
use wiremock::MockServer;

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

// ---------------------------------------------------------------------------------------------
// 006 T057: import

/// A channel object of a playlist file.
fn ch(name: &str, url: &str) -> Value {
    json!({
        "name": name, "streamUrl": url, "logoUrl": null, "countryCode": null,
        "languages": [], "genres": [], "sourceName": null, "channelId": null
    })
}

/// Write a version 1 file with `playlists` (name, channels) into `dir`.
fn write_file(dir: &Path, file: &str, playlists: Vec<(&str, Vec<Value>)>) -> PathBuf {
    let doc = json!({
        "format": "streamshelf-playlists",
        "version": 1,
        "exportedAt": "2026-12-06T12:00:00.000Z",
        "app": "StreamShelf 0.1.0",
        "playlists": playlists
            .into_iter()
            .map(|(name, channels)| json!({
                "name": name, "description": "",
                "createdAt": "2026-12-01T08:00:00.000Z",
                "updatedAt": "2026-12-06T07:30:00.000Z",
                "channels": channels
            }))
            .collect::<Vec<_>>(),
    });
    let path = dir.join(file);
    fs::write(&path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
    path
}

/// Preview `path` and return the token and rows.
fn preview(env: &Env, path: &Path) -> (String, Vec<ImportPreviewPlaylist>, Option<String>) {
    match env.state.preview_import_from(path).unwrap() {
        ImportPreview::Ready {
            token,
            playlists,
            limit_problem,
            ..
        } => (token, playlists, limit_problem),
        ImportPreview::Cancelled => panic!("no dialog here"),
    }
}

fn names_of(env: &Env, playlist_id: &str) -> Vec<String> {
    env.state
        .list_playlist_entries(playlist_id, 0, 200)
        .unwrap()
        .items
        .into_iter()
        .map(|e| e.name)
        .collect()
}

/// The JSON export of `ids` without its export time.
fn exported(env: &Env, dir: &Path, ids: &[String], file: &str) -> Value {
    let path = dir.join(file);
    let export = env.state.prepare_json_export(Some(ids)).unwrap();
    env.state.write_json_export(&export, &path).unwrap();
    let mut doc: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    doc.as_object_mut().unwrap().remove("exportedAt");
    doc
}

#[test]
fn export_then_import_restores_name_order_and_details() {
    let env = env();
    let first: Vec<(String, String)> = (0..250)
        .map(|i| {
            (
                format!("Kept {i:03}"),
                format!("http://kept{i}.test/live.m3u8"),
            )
        })
        .collect();
    let second: Vec<(String, String)> = (0..250)
        .map(|i| {
            (
                format!("Gone {i:03}"),
                format!("http://gone{i}.test/live.m3u8"),
            )
        })
        .collect();

    env.add_playlist("kept.m3u", &pairs(&first));
    let gone = env.add_playlist("gone.m3u", &pairs(&second));
    let playlist = env
        .state
        .create_playlist("Round Trip", Some("Five hundred\nchannels"))
        .unwrap();
    // Interleaved, newest first, so the order is not the source order.
    for i in (0..250).rev() {
        for name in [&second[i].0, &first[i].0] {
            env.state
                .add_to_playlist(&playlist.id, &env.id_of(name))
                .unwrap();
        }
    }
    env.sql(|c| sources::remove(c, &gone.id)).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let before = exported(
        &env,
        dir.path(),
        std::slice::from_ref(&playlist.id),
        "before.streamshelf.json",
    );
    env.state.delete_playlist(&playlist.id).unwrap();

    let (token, rows, problem) = preview(&env, &dir.path().join("before.streamshelf.json"));
    assert_eq!(problem, None);
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].total, rows[0].in_sources, rows[0].new_to_you),
        (500, 250, 250)
    );
    assert_eq!(rows[0].matched, None);
    let result = env.state.apply_import(&token, &[]).unwrap();
    let restored = &result.created[0];
    assert_eq!(restored.name, "Round Trip");
    assert_eq!(restored.entry_count, 500);

    let after = exported(
        &env,
        dir.path(),
        std::slice::from_ref(&restored.id),
        "after.streamshelf.json",
    );
    assert_eq!(
        after, before,
        "name, order and every detail survive the round trip"
    );
    let entries = env
        .state
        .list_playlist_entries(&restored.id, 0, 4)
        .unwrap()
        .items;
    let shape: Vec<_> = entries
        .iter()
        .map(|e| (e.name.as_str(), e.channel_id.is_some()))
        .collect();
    assert_eq!(
        shape,
        [
            ("Gone 249", false),
            ("Kept 249", true),
            ("Gone 248", false),
            ("Kept 248", true)
        ]
    );
}

#[test]
fn merge_appends_missing_in_file_order() {
    let env = env();
    env.playlist_library();
    let mix = env.playlist_with("Mix", &["Alpha News"]);
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(
        dir.path(),
        "mix.streamshelf.json",
        vec![(
            " mix ",
            vec![
                ch("Beta Sport", streams::BETA),
                ch("Alpha News", streams::ALPHA),
                ch("Gamma Kids", streams::GAMMA),
            ],
        )],
    );
    let (token, rows, _) = preview(&env, &path);
    let row = &rows[0];
    assert_eq!(row.matched.as_ref().unwrap().playlist_id, mix.id);
    assert_eq!(row.already_there, 1);
    let result = env.state.apply_import(&token, &[]).unwrap();
    assert_eq!(result.merged[0].added, 2);
    assert!(result.created.is_empty());
    assert_eq!(
        names_of(&env, &mix.id),
        ["Alpha News", "Beta Sport", "Gamma Kids"]
    );
}

#[test]
fn import_as_new_picks_a_free_name() {
    let env = env();
    env.playlist_library();
    env.playlist_with("Mix", &["Alpha News"]);
    env.state.create_playlist("Mix (2)", None).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(
        dir.path(),
        "mix.streamshelf.json",
        vec![("MIX", vec![ch("Beta Sport", streams::BETA)])],
    );
    let (token, _, _) = preview(&env, &path);
    let result = env
        .state
        .apply_import(
            &token,
            &[ImportChoice {
                index: 0,
                mode: ImportMode::New,
            }],
        )
        .unwrap();
    assert_eq!(result.created[0].name, "MIX (3)");
    assert_eq!(result.created[0].created_at, "2026-12-01T08:00:00.000Z");
    assert_eq!(names_of(&env, &result.created[0].id), ["Beta Sport"]);
}

#[test]
fn failed_apply_changes_nothing() {
    let env = env();
    env.playlist_library();
    let mix = env.playlist_with("Mix", &["Alpha News"]);
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(
        dir.path(),
        "two.streamshelf.json",
        vec![
            ("Mix", vec![ch("Beta Sport", streams::BETA)]),
            (
                "Other",
                vec![
                    ch("Fine", "http://fine.test/x"),
                    ch("Boom", "http://boom.test/x"),
                ],
            ),
        ],
    );
    let (token, _, _) = preview(&env, &path);
    env.sql(|c| {
        c.execute_batch(
            "CREATE TRIGGER boom BEFORE INSERT ON playlist_entries
             WHEN NEW.name = 'Boom' BEGIN SELECT RAISE(ABORT, 'forced'); END;",
        )
    })
    .unwrap();
    let lists = env.state.list_playlists().unwrap();
    assert!(env.state.apply_import(&token, &[]).is_err());
    assert_eq!(env.state.list_playlists().unwrap(), lists);
    assert_eq!(names_of(&env, &mix.id), ["Alpha News"]);

    // The preview is kept after a failure: once the cause is gone, the same token applies.
    env.sql(|c| c.execute_batch("DROP TRIGGER boom")).unwrap();
    let result = env.state.apply_import(&token, &[]).unwrap();
    assert_eq!((result.created.len(), result.merged.len()), (1, 1));
}

#[test]
fn expired_or_unknown_token_is_refused() {
    let env = env();
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "a.streamshelf.json", vec![("A", vec![])]);
    let expired = "This preview has expired. Choose the file again.";

    let (token, _, _) = preview(&env, &path);
    assert_eq!(
        env.state
            .apply_import("0".repeat(32).as_str(), &[])
            .unwrap_err()
            .message,
        expired
    );
    env.state.age_import_preview(Duration::from_secs(31 * 60));
    assert_eq!(
        env.state.apply_import(&token, &[]).unwrap_err().message,
        expired
    );

    let (token, _, _) = preview(&env, &path);
    env.state.cancel_import("unknown");
    env.state.cancel_import(&token);
    assert_eq!(
        env.state.apply_import(&token, &[]).unwrap_err().message,
        expired
    );

    // A new preview replaces the old one.
    let (old, _, _) = preview(&env, &path);
    let (new, _, _) = preview(&env, &path);
    assert_eq!(
        env.state.apply_import(&old, &[]).unwrap_err().message,
        expired
    );
    assert_eq!(env.state.apply_import(&new, &[]).unwrap().created.len(), 1);
    assert!(env.state.list_playlists().unwrap().len() == 1);
}

#[test]
fn refused_files_are_logged_by_reason() {
    let env = env();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("other.json");
    fs::write(
        &path,
        r#"{"format": "else", "version": 1, "playlists": []}"#,
    )
    .unwrap();
    let err = env.state.preview_import_from(&path).unwrap_err();
    assert_eq!(err.message, "This is not a StreamShelf playlist file.");
    assert!(
        logs()
            .iter()
            .any(|l| l.contains("playlist import refused reason=not_streamshelf"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn import_makes_no_requests() {
    let server = MockServer::start().await;
    let env = env();
    let dir = tempfile::tempdir().unwrap();
    let mut channel = ch("Remote", &at(&server, "a.test", "/live.m3u8"));
    channel["logoUrl"] = json!(at(&server, "a.test", "/logo.png"));
    let path = write_file(
        dir.path(),
        "remote.streamshelf.json",
        vec![("Remote", vec![channel])],
    );
    let (token, _, _) = preview(&env, &path);
    let result = env.state.apply_import(&token, &[]).unwrap();
    let entries = names_of(&env, &result.created[0].id);
    assert_eq!(entries, ["Remote"]);
    tokio::time::sleep(Duration::from_millis(200)).await;

    assert!(server.received_requests().await.unwrap().is_empty());
    assert_eq!(env.count("SELECT count(*) FROM scans"), 0);
    assert_eq!(env.state.scans().status().state, ScanState::Idle);
}

#[test]
fn imported_entries_are_not_in_discover_or_scans() {
    let env = env();
    env.playlist_library();
    let channels = env.count("SELECT count(*) FROM channels");
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(
        dir.path(),
        "new.streamshelf.json",
        vec![(
            "Strangers",
            vec![ch("Stranger", "http://stranger.test/live.m3u8")],
        )],
    );
    let (token, _, _) = preview(&env, &path);
    let result = env.state.apply_import(&token, &[]).unwrap();
    assert_eq!(env.count("SELECT count(*) FROM channels"), channels);
    assert_eq!(
        env.count("SELECT count(*) FROM channels WHERE name = 'Stranger'"),
        0,
        "no channel, so Discover and scans never see it"
    );
    let entry = &env
        .state
        .list_playlist_entries(&result.created[0].id, 0, 10)
        .unwrap()
        .items[0];
    assert_eq!(entry.channel_id, None);
    assert!(!entry.has_logo);
}

#[test]
fn preview_of_10_mb_file_is_fast() {
    let env = env();
    let dir = tempfile::tempdir().unwrap();
    let playlists: Vec<(String, Vec<Value>)> = (0..20)
        .map(|p| {
            let channels = (0..1_070)
                .map(|i| {
                    let mut c = ch(
                        &format!("Channel number {i} of playlist {p} with a longer name"),
                        &format!("https://host{p}.test/streams/channel-{i}/index.m3u8"),
                    );
                    c["logoUrl"] = json!(format!("https://host{p}.test/logos/{i}.png"));
                    c["languages"] = json!(["en", "fr"]);
                    c["genres"] = json!(["news"]);
                    c["sourceName"] = json!("A source with a name");
                    c
                })
                .collect();
            (format!("Playlist {p}"), channels)
        })
        .collect();
    let path = write_file(
        dir.path(),
        "big.streamshelf.json",
        playlists
            .iter()
            .map(|(n, c)| (n.as_str(), c.clone()))
            .collect(),
    );
    let size = fs::metadata(&path).unwrap().len();
    assert!(size > 9 * 1024 * 1024 && size <= 10 * 1024 * 1024, "{size}");

    let started = Instant::now();
    let (_, rows, problem) = preview(&env, &path);
    let took = started.elapsed();
    eprintln!("preview of {size} bytes took {took:?}");
    assert_eq!(rows.len(), 20);
    assert_eq!(rows[0].total, 1_070);
    assert_eq!(problem, None);
    assert!(took < Duration::from_secs(3), "preview took {took:?}");
}

#[test]
fn logs_have_no_names_addresses_or_folders() {
    let env = env();
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(
        dir.path(),
        "private.streamshelf.json",
        vec![(
            "Secret Plans",
            vec![ch("Hidden Channel", "http://hidden.test/live.m3u8")],
        )],
    );
    let (token, _, _) = preview(&env, &path);
    env.state.apply_import(&token, &[]).unwrap();
    let folder = dir.path().to_string_lossy().into_owned();
    let lines: Vec<String> = logs()
        .into_iter()
        .filter(|l| l.contains("playlist"))
        .collect();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("playlist import previewed playlists=1 channels=1 skipped=0"))
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("playlist import applied created=1 merged=0 added=1"))
    );
    for line in &lines {
        for secret in [
            "Secret",
            "Hidden",
            "http",
            ".test",
            "private.streamshelf",
            &folder,
        ] {
            assert!(!line.contains(secret), "{line}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn import_and_export_during_a_scan() {
    let server = MockServer::start().await;
    serve_delayed(&server, "/slow.ts", Vec::new(), Duration::from_secs(30)).await;
    let env = env();
    env.add_playlist("p.m3u", &[("Slow", &at(&server, "a.test", "/slow.ts"))]);
    let mix = env.playlist_with("Mix", &["Slow"]);
    let rec = Recording::new();
    env.state
        .scans()
        .start(ScanTrigger::Manual, true, rec.clone())
        .unwrap();
    assert_eq!(env.state.scans().status().state, ScanState::Running);

    let started = Instant::now();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mix.streamshelf.json");
    let export = env
        .state
        .prepare_json_export(Some(std::slice::from_ref(&mix.id)))
        .unwrap();
    env.state.write_json_export(&export, &path).unwrap();
    let (token, _, _) = preview(&env, &path);
    let result = env
        .state
        .apply_import(
            &token,
            &[ImportChoice {
                index: 0,
                mode: ImportMode::New,
            }],
        )
        .unwrap();
    assert_eq!(result.created[0].name, "Mix (2)");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "neither waits for the scan"
    );
    assert_eq!(env.state.scans().status().state, ScanState::Running);

    env.state.scans().cancel(rec.as_ref());
    tokio::time::timeout(Duration::from_secs(60), env.state.scans().wait_idle())
        .await
        .expect("the scan ends");
}

fn pairs(v: &[(String, String)]) -> Vec<(&str, &str)> {
    v.iter().map(|(n, u)| (n.as_str(), u.as_str())).collect()
}

/// plan.md Performance Goals: exporting 20,000 entries (4 playlists of 5,000, half connected)
/// takes under 3 s (006 T064). Debug builds get three times the budget, as in
/// `catalog_import.rs`: unoptimised, this takes 2.1-3.0 s on the reference machine.
#[test]
fn export_of_20000_entries_is_fast() {
    let env = env();
    env.bulk_library(2_500);
    for name in ["One", "Two", "Three", "Four"] {
        env.big_playlist(name, 5_000);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("all.streamshelf.json");
    let started = Instant::now();
    let export = env.state.prepare_json_export(None).unwrap();
    let outcome = env.state.write_json_export(&export, &path).unwrap();
    let took = started.elapsed();
    eprintln!("export of 20,000 entries took {took:?}");
    assert_eq!(
        outcome,
        ExportOutcome::Saved {
            file_name: "all.streamshelf.json".to_owned(),
            playlists: 4,
            entries: 20_000,
            left_out: 0,
        }
    );
    let budget = Duration::from_secs(if cfg!(debug_assertions) { 9 } else { 3 });
    assert!(took < budget, "export took {took:?} (budget {budget:?})");
}

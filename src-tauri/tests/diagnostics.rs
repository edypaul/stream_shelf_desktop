//! 007 T028: the diagnostics report (contracts/diagnostics-report.md, research.md R7, SC-004).
//! Built from a seeded library and log folder; nothing here touches the network.

mod common;

use std::fs;
use std::path::Path;
use std::time::Instant;

use common::{env, logs};
use streamshelf_lib::db;
use streamshelf_lib::diagnostics::{self, LOG_LINES};
use streamshelf_lib::models::app_status::DataStoreErrorCode;
use streamshelf_lib::state::AppState;

const KIDS_URL: &str = "https://private-cdn.test/live/kids.m3u8?token=SECRETTOKEN";
const NEWS_URL: &str = "http://203.0.113.5:8080/news/stream.ts";
const SHARED_URL: &str = "https://shared.test/hidden/s.m3u8";
const MOVIE_URL: &str = "https://movies.test/private/m.mp4";

/// Text that must never appear in a report.
const SECRETS: &[&str] = &[
    "Hidden Kids",
    "Quiet News",
    "Shared Stream",
    "Shared Again",
    "Lonely Movie",
    "Secret Family",
    "Other Things",
    "My Private Playlist",
    "/live/",
    "/news/",
    "/hidden/",
    "/private/",
    "SECRETTOKEN",
    "8080",
    "Someone",
    "Secret Folder",
    "nas",
    "media",
];

/// Two file sources (one turned off), five channels with known health, one playlist, one
/// Recently Played entry and six scans.
fn seeded() -> common::Env {
    let env = env();
    env.add_playlist(
        "Secret Family.m3u",
        &[
            ("Hidden Kids Channel", KIDS_URL),
            ("Quiet News", NEWS_URL),
            ("Shared Stream", SHARED_URL),
        ],
    );
    let other = env.add_playlist(
        "Other Things.m3u",
        &[
            ("Shared Again Name", SHARED_URL),
            ("Lonely Movie", MOVIE_URL),
        ],
    );
    env.playlist_with(
        "My Private Playlist",
        &["Hidden Kids Channel", "Shared Stream", "Lonely Movie"],
    );
    env.sql(|c| {
        db::sources::set_enabled(c, &other.id, false).unwrap();
        c.execute_batch(
            "UPDATE channels SET health_status = 'healthy' WHERE name = 'Hidden Kids Channel';
             UPDATE channels SET health_status = 'unavailable' WHERE name = 'Quiet News';
             UPDATE channels SET health_status = 'degraded' WHERE name = 'Shared Stream';
             INSERT INTO playback_history (stream_key, channel_name, last_played_at)
               SELECT stream_key, name, '2026-12-07T10:00:00.000Z' FROM channels
               WHERE name = 'Hidden Kids Channel';",
        )
        .unwrap();
        for day in 1..=6 {
            c.execute(
                "INSERT INTO scans (started_at, ended_at, trigger, outcome, checked, healthy,
                                    degraded, unavailable, catalogs_refreshed, catalogs_failed)
                 VALUES (?1, ?2, 'manual', 'finished', ?3, 1, 0, ?4, 0, 0)",
                rusqlite::params![
                    format!("2026-12-0{day}T10:00:00.000Z"),
                    format!("2026-12-0{day}T10:01:30.000Z"),
                    day,
                    day - 1,
                ],
            )
            .unwrap();
        }
    });
    env
}

/// A log folder with two set-aside files and the active one; the newest lines hold names,
/// addresses and folders, as an older version might have logged them.
fn log_folder(root: &Path) -> std::path::PathBuf {
    let dir = root.join("logs");
    fs::create_dir_all(&dir).unwrap();
    let numbered = |prefix: &str, n: usize| {
        (1..=n)
            .map(|i| format!("{prefix} {i}\n"))
            .collect::<String>()
    };
    fs::write(
        dir.join("StreamShelf_2026-12-01_10-00-00.log"),
        numbered("old-a", 150),
    )
    .unwrap();
    fs::write(
        dir.join("StreamShelf_2026-12-02_10-00-00.log"),
        numbered("old-b", 100),
    )
    .unwrap();
    let mut active = numbered("new", 75);
    active.push_str(&format!(
        "[INFO] opened C:\\Users\\Someone\\Secret Folder\\Secret Family.m3u\n\
         [INFO] playing {KIDS_URL} now\n\
         [INFO] renamed \"My Private Playlist\" to 'Quiet News'\n\
         [INFO] playlists exported format=json file=My Private Playlist.streamshelf.json\n\
         [WARN] open failed \\\\nas\\media\\Lonely Movie.m3u: denied\n"
    ));
    fs::write(dir.join("StreamShelf.log"), active).unwrap();
    // Not a log file: never read.
    fs::write(dir.join("notes.txt"), "Hidden Kids Channel\n").unwrap();
    dir
}

fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let start = text.find(heading).expect(heading) + heading.len();
    let rest = &text[start..];
    let end = rest.find("\n== ").unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn report_has_no_names_addresses_or_folders() {
    let env = seeded();
    let log_dir = log_folder(env.dir.path());
    let (text, _) = env.state.diagnostics_report(&log_dir);
    for secret in SECRETS {
        assert!(
            !text.contains(secret),
            "the report contains {secret:?}:\n{text}"
        );
    }
    let root = env.dir.path().to_string_lossy();
    assert!(!text.contains(root.as_ref()));
    assert!(!text.contains("Users"));
    // The redacted forms are there instead.
    let log = section(&text, "== Log (last 200 lines, filtered) ==");
    assert!(log.contains("[INFO] opened *.m3u"));
    assert!(log.contains("[INFO] playing private-cdn.test now"));
    assert!(log.contains("[INFO] renamed \"…\" to \"…\""));
    assert!(log.contains("file=*.json"));
    assert!(log.contains("[WARN] open failed *.m3u: denied"));
}

#[test]
fn counts_match() {
    let env = seeded();
    let (text, _) = env.state.diagnostics_report(&log_folder(env.dir.path()));
    let library = section(&text, "== Library ==");
    for line in [
        "Sources: 2 (1 on, 1 off; 2 files, 0 web)",
        "Channels: 5 (3 shown in Discover)",
        "Health: 1 working, 1 unstable, 1 not working, 0 not checked",
        "Playlists: 1, entries: 3 (2 in your sources)",
        "Recently Played: 1 (history on)",
        "Backups: 0",
    ] {
        assert!(library.contains(line), "missing {line:?} in:{library}");
    }
    let settings = section(&text, "== Settings ==");
    assert!(
        settings
            .contains("Check on start: yes; freshness: 24 h; concurrent checks: 8; timeout: 10 s")
    );
    assert!(settings.contains("Show logos: no; keep history: yes"));
    let scans: Vec<&str> = section(&text, "== Recent scans (newest first, up to 5) ==")
        .lines()
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(scans.len(), 5, "{scans:?}");
    assert_eq!(
        scans[0],
        "2026-12-06 10:00:00 UTC  manual  finished  checked=6 working=1 unstable=0 \
         not_working=5  1 min 30 s"
    );
    assert!(scans[4].starts_with("2026-12-02 10:00:00 UTC"));
}

#[test]
fn sections_in_order() {
    let env = seeded();
    let (text, _) = env.state.diagnostics_report(&log_folder(env.dir.path()));
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("StreamShelf diagnostics report"));
    assert!(lines.next().unwrap().starts_with("Created: 20"));
    assert_eq!(
        lines.next(),
        Some(
            "This report contains no channel, playlist or source names, stream addresses or \
             folders."
        )
    );
    let headings = [
        "== App ==",
        "== Library ==",
        "== Settings ==",
        "== Recent scans (newest first, up to 5) ==",
        "== Log (last 200 lines, filtered) ==",
    ];
    let positions: Vec<usize> = headings
        .iter()
        .map(|h| text.find(&format!("\n{h}\n")).expect(h))
        .collect();
    assert!(positions.is_sorted(), "{positions:?}");
    let app = section(&text, "== App ==");
    assert!(app.contains("Version: 0.1.0\n"));
    assert!(app.contains(&format!(
        "Data version: {v} (supports up to {v})\n",
        v = db::supported_schema_version()
    )));
    assert!(app.contains("Data store: ready\n"));
    assert!(app.contains("Windows: Windows"));
    assert!(!text.contains('\r'));
    assert!(text.len() < 110 * 1024);
}

#[test]
fn report_in_error_state() {
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().join("data");
    fs::create_dir_all(&data_dir).unwrap();
    let state = AppState::failed(
        DataStoreErrorCode::DataStoreCorrupt,
        data_dir.to_string_lossy().into_owned(),
        "0.1.0".into(),
    );
    let (text, lines) = state.diagnostics_report(&log_folder(dir.path()));
    assert!(section(&text, "== App ==").contains("Data store: error (data_store_corrupt)"));
    assert!(section(&text, "== Library ==").contains("Not available"));
    assert!(section(&text, "== Library ==").contains("Backups: 0"));
    assert!(section(&text, "== Settings ==").contains("Not available"));
    assert!(section(&text, "== Recent scans (newest first, up to 5) ==").contains("Not available"));
    assert_eq!(lines, LOG_LINES);
}

#[test]
fn last_200_lines_across_files() {
    let dir = tempfile::tempdir().unwrap();
    let log_dir = log_folder(dir.path());
    let lines = diagnostics::last_lines(&log_dir, LOG_LINES);
    assert_eq!(lines.len(), 200);
    // 80 lines in the active file, 100 in the newer set-aside file, the rest from the oldest.
    assert_eq!(lines[0], "old-a 131");
    assert_eq!(lines[19], "old-a 150");
    assert_eq!(lines[20], "old-b 1");
    assert_eq!(lines[119], "old-b 100");
    assert_eq!(lines[120], "new 1");
    assert!(lines[199].starts_with("[WARN] open failed"));
    assert!(!lines.iter().any(|l| l.contains("notes")));
    // A missing folder gives no lines and no error.
    assert!(diagnostics::last_lines(&dir.path().join("none"), LOG_LINES).is_empty());
}

#[test]
fn saving_writes_the_report_and_logs_no_file_name() {
    let env = seeded();
    let log_dir = log_folder(env.dir.path());
    let out = env.dir.path().join("out");
    fs::create_dir_all(&out).unwrap();
    let lines = env
        .state
        .save_diagnostics_report(&out.join("Secret Family report"), &log_dir)
        .unwrap();
    assert_eq!(lines, LOG_LINES);
    let saved = fs::read_to_string(out.join("Secret Family report.txt")).unwrap();
    assert!(saved.starts_with("StreamShelf diagnostics report\n"));
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    let logged: Vec<String> = logs()
        .into_iter()
        .filter(|l| l.contains("diagnostics report saved"))
        .collect();
    assert!(
        logged.iter().any(|l| l.ends_with("lines=200")),
        "{logged:?}"
    );
    assert!(logged.iter().all(|l| !l.contains("Secret")));
}

#[test]
fn save_to_a_read_only_folder_leaves_nothing() {
    let env = seeded();
    let log_dir = log_folder(env.dir.path());
    let out = env.dir.path().join("locked");
    fs::create_dir_all(&out).unwrap();
    let target = out.join("report.txt");
    // Windows doesn't enforce a folder's read-only flag; a read-only file in the way refuses the
    // replace in the same way.
    #[cfg(windows)]
    {
        fs::write(&target, "earlier").unwrap();
        let mut perms = fs::metadata(&target).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&target, perms).unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&out, fs::Permissions::from_mode(0o555)).unwrap();
    }
    let result = env.state.save_diagnostics_report(&target, &log_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&out, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let err = result.expect_err("the save must fail");
    assert!(
        err.message.starts_with("The file could not be saved: "),
        "{}",
        err.message
    );
    let left: Vec<String> = fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    #[cfg(windows)]
    {
        assert_eq!(left, ["report.txt"]);
        assert_eq!(fs::read_to_string(&target).unwrap(), "earlier");
        let mut perms = fs::metadata(&target).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(&target, perms).unwrap();
    }
    #[cfg(unix)]
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn report_is_fast() {
    let env = env();
    let entries: String = (0..50_000)
        .map(|i| {
            format!(
                "#EXTINF:-1,Channel {i}\nhttps://load{}.test/s/{i}.m3u8\n",
                i % 97
            )
        })
        .collect();
    env.add_m3u("load.m3u", &format!("#EXTM3U\n{entries}"));
    assert_eq!(env.count("SELECT COUNT(*) FROM channels"), 50_000);
    // Full logs: four 1 MB set-aside files and a full active one.
    let log_dir = env.dir.path().join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    let line = format!(
        "[2026-12-07][21:12:22][streamshelf_lib::scan::writer][INFO] {}\n",
        "x".repeat(100)
    );
    let full = line.repeat(1_000_000 / line.len());
    for day in 1..=4 {
        fs::write(
            log_dir.join(format!("StreamShelf_2026-12-0{day}_10-00-00.log")),
            &full,
        )
        .unwrap();
    }
    fs::write(log_dir.join("StreamShelf.log"), &full).unwrap();

    let started = Instant::now();
    let (text, lines) = env.state.diagnostics_report(&log_dir);
    let took = started.elapsed();
    assert_eq!(lines, LOG_LINES);
    assert!(text.contains("Channels: 50000 (50000 shown in Discover)"));
    let limit = if cfg!(debug_assertions) { 6.0 } else { 2.0 };
    assert!(took.as_secs_f64() < limit, "took {took:?}");
}

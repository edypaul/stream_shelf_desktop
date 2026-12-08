//! 002 integration tests: import, read, update and remove against temporary databases
//! (tasks T018, T033, T039; spec SC-001..SC-008). No network access anywhere.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;
use streamshelf_lib::db::{channels, sources};
use streamshelf_lib::errors::ErrorCode;
use streamshelf_lib::ingest::{ImportTarget, import_from_path};
use streamshelf_lib::models::health::HealthFilter;
use streamshelf_lib::models::import::{ImportRejectReason, ImportReport};
use streamshelf_lib::models::source::{ImportOutcome, SourceSummary};
use streamshelf_lib::state::AppState;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

fn fixture(name: &str) -> PathBuf {
    Path::new(FIXTURES).join(name)
}

// ---------- log capture (SC-006) ----------

struct Capture;
static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }
    fn log(&self, record: &log::Record<'_>) {
        RECORDS
            .lock()
            .unwrap()
            .push(format!("{} {}", record.target(), record.args()));
    }
    fn flush(&self) {}
}

fn install_logger() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        log::set_logger(&Capture).expect("logger installed once");
        log::set_max_level(log::LevelFilter::Trace);
    });
}

// ---------- helpers ----------

struct Env {
    state: AppState,
    /// Last: dropped after the store closes, so Windows can delete it.
    dir: tempfile::TempDir,
}

fn env() -> Env {
    install_logger();
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::initialize(&dir.path().join("data"), "0.1.0".into());
    assert!(state.status().data_store.is_ready());
    Env { dir, state }
}

impl Env {
    fn import(
        &self,
        path: &Path,
        target: ImportTarget,
    ) -> Result<(SourceSummary, ImportReport), streamshelf_lib::errors::AppError> {
        let guard = self.state.try_begin_import().expect("not busy");
        match import_from_path(&self.state, &guard, path, target)? {
            ImportOutcome::Imported { source, report } => Ok((source, report)),
            ImportOutcome::Cancelled => panic!("service never cancels"),
        }
    }

    fn add(&self, path: &Path) -> (SourceSummary, ImportReport) {
        self.import(path, ImportTarget::New { display_name: None })
            .unwrap()
    }

    fn update(
        &self,
        source_id: &str,
        path: &Path,
    ) -> Result<(SourceSummary, ImportReport), streamshelf_lib::errors::AppError> {
        self.import(
            path,
            ImportTarget::Existing {
                source_id: source_id.into(),
            },
        )
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn sql<T>(&self, f: impl FnOnce(&mut rusqlite::Connection) -> T) -> T {
        let mut out = None;
        self.state
            .with_db(|conn| {
                out = Some(f(conn));
                Ok(())
            })
            .unwrap();
        out.unwrap()
    }

    fn count(&self, table: &str) -> i64 {
        self.sql(|c| {
            c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        })
    }

    /// Full ordered dump of the catalog tables (SC-005).
    fn dump(&self) -> Vec<String> {
        self.sql(|c| {
            let mut out = Vec::new();
            for (table, order) in [
                ("sources", "id"),
                ("channels", "id"),
                ("channel_languages", "channel_id, language"),
                ("channel_genres", "channel_id, genre"),
            ] {
                let mut stmt = c
                    .prepare(&format!("SELECT * FROM {table} ORDER BY {order}"))
                    .unwrap();
                let cols = stmt.column_count();
                let rows = stmt
                    .query_map([], |r| {
                        let vals: Vec<String> = (0..cols)
                            .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                            .collect();
                        Ok(format!("{table}: {}", vals.join(" | ")))
                    })
                    .unwrap();
                out.extend(rows.map(Result::unwrap));
            }
            out
        })
    }

    fn all_channels(
        &self,
        source_id: &str,
    ) -> Vec<streamshelf_lib::models::channel::ChannelSummary> {
        self.sql(|c| {
            channels::page(c, source_id, 0, 200, HealthFilter::All)
                .unwrap()
                .items
        })
    }
}

fn reasons(report: &ImportReport) -> Vec<(String, u32)> {
    report
        .skipped
        .iter()
        .map(|s| {
            (
                serde_json::to_value(s.reason)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned(),
                s.count,
            )
        })
        .collect()
}

/// A generated playlist with `n` entries; entry `fail_at` (1-based) is named FAIL_HERE.
fn generated(n: usize, fail_at: Option<usize>) -> String {
    let mut text = String::from("#EXTM3U\n");
    for i in 1..=n {
        let name = if Some(i) == fail_at {
            "FAIL_HERE".to_owned()
        } else {
            format!("Channel {i} HD")
        };
        text.push_str(&format!(
            "#EXTINF:-1 tvg-country=\"US\" tvg-language=\"English\" group-title=\"News\",{name}\nhttps://stream{i}.example.com/live.m3u8\n"
        ));
    }
    text
}

const FAIL_TRIGGER: &str = "CREATE TRIGGER fail_here BEFORE INSERT ON channels
     WHEN NEW.original_name = 'FAIL_HERE' BEGIN SELECT RAISE(ABORT, 'test'); END;
   CREATE TRIGGER fail_here_update BEFORE UPDATE ON channels
     WHEN NEW.original_name = 'FAIL_HERE' BEGIN SELECT RAISE(ABORT, 'test'); END;";

// ---------- US1 (T018) ----------

/// SC-001: the reference fixture imports exactly as documented.
#[test]
fn reference_fixture_matches_expected() {
    let env = env();
    let expected: Value = serde_json::from_str(
        &fs::read_to_string(fixture("catalog_reference.expected.json")).unwrap(),
    )
    .unwrap();
    let (source, report) = env.add(&fixture("catalog_reference.m3u"));

    let want = &expected["report"];
    assert_eq!(
        report.total_entries,
        want["totalEntries"].as_u64().unwrap() as u32
    );
    assert_eq!(report.added, want["added"].as_u64().unwrap() as u32);
    assert_eq!(
        (report.updated, report.unchanged, report.removed),
        (0, 0, 0)
    );
    assert_eq!(
        report.duplicates_combined,
        want["duplicatesCombined"].as_u64().unwrap() as u32
    );
    assert_eq!(
        report.replaced_characters,
        want["replacedCharacters"].as_u64().unwrap() as u32
    );
    assert_eq!(
        serde_json::to_value(&report.skipped).unwrap(),
        want["skipped"]
    );
    assert_eq!(
        serde_json::to_value(&report.skipped_entries).unwrap(),
        want["skippedEntries"]
    );
    assert!(!report.skipped_entries_truncated);
    assert!(report.is_consistent());

    assert_eq!(source.display_name, "catalog_reference");
    assert_eq!(source.file_name, "catalog_reference.m3u");
    assert_eq!(source.channel_count, report.added);
    assert_eq!(source.last_report.as_ref(), Some(&report));

    // Every stored channel matches its expectation, keyed by stream URL.
    let rows: Vec<Value> = env.sql(|c| {
        let mut stmt = c
            .prepare(
                "SELECT stream_url, name, original_name, quality, notes, country_code, country_name,
                        group_title, epg_id, logo_url IS NOT NULL, health_status, source_url, id
                 FROM channels",
            )
            .unwrap();
        stmt.query_map([], |r| {
            let id: String = r.get(12)?;
            let langs: Vec<String> = c
                .prepare(
                    "SELECT language FROM channel_languages WHERE channel_id = ?1 ORDER BY rowid",
                )
                .unwrap()
                .query_map([&id], |x| x.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let genres: Vec<String> = c
                .prepare("SELECT genre FROM channel_genres WHERE channel_id = ?1 ORDER BY rowid")
                .unwrap()
                .query_map([&id], |x| x.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let notes: String = r.get(4)?;
            assert_eq!(
                r.get::<_, String>(10)?,
                "unknown",
                "FR-009: health starts unknown"
            );
            assert_eq!(
                r.get::<_, String>(11)?,
                "catalog_reference.m3u",
                "Channel.sourceUrl"
            );
            Ok(serde_json::json!({
                "streamUrl": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "originalName": r.get::<_, String>(2)?,
                "quality": r.get::<_, Option<String>>(3)?,
                "notes": serde_json::from_str::<Value>(&notes).unwrap(),
                "countryCode": r.get::<_, Option<String>>(5)?,
                "countryName": r.get::<_, Option<String>>(6)?,
                "groupTitle": r.get::<_, Option<String>>(7)?,
                "epgId": r.get::<_, Option<String>>(8)?,
                "hasLogo": r.get::<_, bool>(9)?,
                "languages": langs,
                "genres": genres,
            }))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    });
    let want_channels = expected["channels"].as_array().unwrap();
    assert_eq!(rows.len(), want_channels.len());
    for want in want_channels {
        let got = rows
            .iter()
            .find(|r| r["streamUrl"] == want["streamUrl"])
            .unwrap_or_else(|| panic!("missing channel {}", want["streamUrl"]));
        assert_eq!(got, want);
    }
}

#[test]
fn rejected_add_creates_nothing() {
    let env = env();
    let empty = env.write("empty.m3u", "");
    let text = env.write("notes.m3u", "Dear diary,\nthis is not a playlist.\n");
    let no_valid = env.write("bad.m3u", "#EXTM3U\n#EXTINF:-1,A\nrtmp://example.com/a\n");
    let too_many = env.write(
        "huge.m3u",
        &generated(50_001, None).replace(
            "#EXTINF:-1 tvg-country=\"US\" tvg-language=\"English\" group-title=\"News\",",
            "#EXTINF:-1,",
        ),
    );
    let cases = [
        (
            fixture("not_a_playlist.bin"),
            ImportRejectReason::NotAPlaylist,
        ),
        (empty, ImportRejectReason::NotAPlaylist),
        (text, ImportRejectReason::NotAPlaylist),
        (no_valid, ImportRejectReason::NoValidEntries),
        (too_many, ImportRejectReason::TooManyEntries),
        (
            env.dir.path().join("missing.m3u"),
            ImportRejectReason::ReadFailed,
        ),
    ];
    for (path, reason) in cases {
        let err = env
            .import(&path, ImportTarget::New { display_name: None })
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::ImportRejected, "{path:?}");
        assert_eq!(err.reject_reason, Some(reason), "{path:?}");
    }
    assert_eq!(env.count("sources"), 0);
    assert_eq!(env.count("channels"), 0);
}

#[test]
fn oversized_file_is_rejected() {
    let env = env();
    let path = env.dir.path().join("big.m3u");
    let mut text = String::from("#EXTM3U\n");
    let line = format!("#EXTINF:-1,{}\nhttps://example.com/x\n", "x".repeat(500));
    while text.len() <= 20 * 1024 * 1024 {
        text.push_str(&line);
    }
    fs::write(&path, text).unwrap();
    let err = env
        .import(&path, ImportTarget::New { display_name: None })
        .unwrap_err();
    assert_eq!(err.reject_reason, Some(ImportRejectReason::FileTooLarge));
    assert_eq!(env.count("sources"), 0);
}

/// SC-005 (add path): a failure during the database write leaves nothing behind.
#[test]
fn failed_add_rolls_back() {
    let env = env();
    env.sql(|c| c.execute_batch(FAIL_TRIGGER).unwrap());
    let path = env.write("fail.m3u", &generated(60, Some(50)));
    let err = env
        .import(&path, ImportTarget::New { display_name: None })
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Internal);
    for table in ["sources", "channels", "channel_languages", "channel_genres"] {
        assert_eq!(env.count(table), 0, "{table}");
    }
}

/// SC-002: 10,000 entries in under 5 seconds.
#[test]
fn ten_thousand_entries_import_under_5s() {
    let env = env();
    let path = env.write("ten_k.m3u", &generated(10_000, None));
    let start = Instant::now();
    let (_, report) = env.add(&path);
    let took = start.elapsed();
    assert_eq!(report.added, 10_000);
    eprintln!("10k import took {took:?}");
    // SC-002 is about the shipped (release) build: about 0.8 s there. An unoptimized debug build
    // needs about 4.5 s, so it gets headroom instead of failing whenever the machine is busy.
    let limit = Duration::from_secs(if cfg!(debug_assertions) { 15 } else { 5 });
    assert!(took < limit, "took {took:?}, limit {limit:?}");
}

/// SC-006: logs hold counts and reasons only — no URLs, query strings or folder paths.
#[test]
fn logs_contain_no_urls_or_paths() {
    let env = env();
    let (source, _) = env.add(&fixture("catalog_reference.m3u"));
    env.update(&source.id, &fixture("catalog_reference_v2.m3u"))
        .unwrap();
    let _ = env.import(
        &fixture("not_a_playlist.bin"),
        ImportTarget::New { display_name: None },
    );

    let records = RECORDS.lock().unwrap().clone();
    assert!(
        records.iter().any(|r| r.contains("import finished (.m3u)")),
        "{records:?}"
    );
    let tmp = env.dir.path().to_string_lossy().to_string();
    for record in &records {
        for leak in [
            "://",
            "token=abc123",
            "example.com",
            "example.org",
            "user:pass",
            &tmp,
            FIXTURES,
            "catalog_reference",
        ] {
            assert!(!record.contains(leak), "log leaks {leak:?}: {record}");
        }
    }
}

#[test]
fn duplicate_default_names_are_made_unique() {
    let env = env();
    let (a, _) = env.add(&fixture("catalog_reference.m3u"));
    let (b, _) = env.add(&fixture("catalog_reference.m3u"));
    assert_eq!(a.display_name, "catalog_reference");
    assert_eq!(b.display_name, "catalog_reference (2)");
    let (c, _) = env
        .import(
            &fixture("catalog_reference.m3u"),
            ImportTarget::New {
                display_name: Some("  My news ".into()),
            },
        )
        .unwrap();
    assert_eq!(c.display_name, "My news");
}

// ---------- US2 (T033) ----------

#[test]
fn channel_pages_are_ordered_clamped_and_counted() {
    let env = env();
    let (source, report) = env.add(&fixture("catalog_reference.m3u"));
    let page = env.sql(|c| channels::page(c, &source.id, 0, 5, HealthFilter::All).unwrap());
    assert_eq!(page.total, report.added);
    assert_eq!(page.items.len(), 5);

    let all = env.all_channels(&source.id);
    let names: Vec<String> = all.iter().map(|c| c.name.to_lowercase()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "ordered by name, case-insensitively");
    // Two channels named "CNN": tie broken by id.
    let cnn: Vec<&String> = all
        .iter()
        .filter(|c| c.name == "CNN")
        .map(|c| &c.id)
        .collect();
    assert_eq!(cnn.len(), 2);
    assert!(cnn[0] < cnn[1]);

    let clamped = env.sql(|c| channels::page(c, &source.id, 0, 10_000, HealthFilter::All).unwrap());
    assert_eq!(clamped.items.len() as u32, report.added.min(200));
    let zero = env.sql(|c| channels::page(c, &source.id, 0, 0, HealthFilter::All).unwrap());
    assert_eq!(zero.items.len(), 1, "limit clamps up to 1");
    let past = env.sql(|c| channels::page(c, &source.id, 1_000, 50, HealthFilter::All).unwrap());
    assert!(past.items.is_empty());
    assert_eq!(past.offset, 1_000);

    let err = env.sql(|c| channels::page(c, "src_missing", 0, 10, HealthFilter::All).unwrap_err());
    assert_eq!(err.code, ErrorCode::NotFound);
}

#[test]
fn channel_detail_has_host_only_and_same_stream_count() {
    let env = env();
    let (a, _) = env.add(&fixture("catalog_reference.m3u"));
    let cnn = env
        .all_channels(&a.id)
        .into_iter()
        .find(|c| c.quality.as_deref() == Some("HD"))
        .unwrap();
    let detail = env.sql(|c| channels::detail(c, &cnn.id).unwrap());
    assert_eq!(detail.original_name, "  US| CNN HD  [Geo-blocked]");
    assert_eq!(detail.group_title.as_deref(), Some("News"));
    assert_eq!(detail.epg_id.as_deref(), Some("cnn.us"));
    assert_eq!(detail.stream_host, "https://live.example.com");
    assert_eq!(detail.source_name, "catalog_reference");
    assert_eq!(detail.same_stream_source_count, 0);
    assert_eq!(
        detail
            .summary
            .languages
            .iter()
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>(),
        ["English", "Spanish"]
    );

    let json = serde_json::to_string(&detail).unwrap();
    for leak in [
        "streamUrl",
        "logoUrl",
        "token",
        "index.m3u8",
        "logos.example.com",
    ] {
        assert!(!json.contains(leak), "detail leaks {leak}");
    }

    // FR-019: the same stream imported by a second source is recognized.
    env.add(&fixture("catalog_reference.m3u"));
    let detail = env.sql(|c| channels::detail(c, &cnn.id).unwrap());
    assert_eq!(detail.same_stream_source_count, 1);

    let err = env.sql(|c| channels::detail(c, "ch_missing").unwrap_err());
    assert_eq!(err.code, ErrorCode::NotFound);
}

/// SC-008 (backend part): a page from a 50,000-channel source loads quickly.
#[test]
fn page_from_fifty_thousand_channels_is_fast() {
    let env = env();
    let path = env.write("fifty_k.m3u", &generated(50_000, None));
    let (source, report) = env.add(&path);
    assert_eq!(report.added, 50_000);
    for offset in [0, 25_000, 49_800] {
        let start = Instant::now();
        let page =
            env.sql(|c| channels::page(c, &source.id, offset, 200, HealthFilter::All).unwrap());
        let took = start.elapsed();
        assert_eq!(page.items.len(), 200);
        eprintln!("page at {offset} took {took:?}");
        assert!(
            took < Duration::from_millis(250),
            "offset {offset} took {took:?}"
        );
    }
}

// ---------- US3 (T039) ----------

/// SC-003: updating from the identical file changes nothing.
#[test]
fn reimport_identical_is_a_noop() {
    let env = env();
    let (source, first) = env.add(&fixture("catalog_reference.m3u"));
    let before = env.dump();
    let (_, report) = env
        .update(&source.id, &fixture("catalog_reference.m3u"))
        .unwrap();
    assert_eq!((report.added, report.updated, report.removed), (0, 0, 0));
    assert_eq!(report.unchanged, first.added);
    assert!(report.is_consistent());
    let channel_rows = |d: &[String]| {
        d.iter()
            .filter(|r| !r.starts_with("sources:"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(
        channel_rows(&env.dump()),
        channel_rows(&before),
        "ids and updated_at unchanged"
    );
}

#[test]
fn update_from_v2_adds_updates_and_removes() {
    let env = env();
    let (source, _) = env.add(&fixture("catalog_reference.m3u"));
    // Pretend everything was imported long ago and health was checked.
    env.sql(|c| {
        c.execute_batch(
            "UPDATE channels SET created_at = '2020-01-01T00:00:00.000Z', updated_at = '2020-01-01T00:00:00.000Z',
                 health_status = 'healthy', last_checked_at = '2020-01-02T00:00:00.000Z', last_error = 'x';",
        )
        .unwrap()
    });
    let (summary, report) = env
        .update(&source.id, &fixture("catalog_reference_v2.m3u"))
        .unwrap();
    assert_eq!((report.added, report.updated, report.removed), (2, 1, 1));
    assert_eq!(report.unchanged, 9);
    assert_eq!(summary.channel_count, 12);
    assert!(report.is_consistent());
    assert_eq!(summary.file_name, "catalog_reference_v2.m3u");

    let rows: Vec<(String, String, String, String, Option<String>, String)> = env.sql(|c| {
        c.prepare("SELECT name, created_at, updated_at, health_status, last_checked_at, source_url FROM channels")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    });
    let old = "2020-01-01T00:00:00.000Z";
    for (name, created, updated, health, checked, source_url) in &rows {
        match name.as_str() {
            "Mystery Channel Two" => {
                assert_eq!(created, old, "renamed keeps created_at");
                assert_ne!(updated, old, "renamed gets new updated_at");
                assert_eq!(health, "healthy", "health is never written by imports");
                assert_eq!(source_url, "catalog_reference_v2.m3u");
            }
            "New One" | "New Two" => {
                assert_ne!(created, old);
                assert_eq!(health, "unknown");
            }
            _ => {
                assert_eq!(
                    (created.as_str(), updated.as_str()),
                    (old, old),
                    "{name} untouched"
                );
                assert_eq!(health, "healthy");
                assert!(checked.is_some());
                assert_eq!(
                    source_url, "catalog_reference.m3u",
                    "unchanged keeps Channel.sourceUrl"
                );
            }
        }
    }
    assert!(rows.iter().all(|r| r.0 != "HD"), "removed channel is gone");
}

/// SC-005 (update path): a rejected file leaves the catalog exactly as it was.
#[test]
fn rejected_update_leaves_catalog_unchanged() {
    let env = env();
    let (source, _) = env.add(&fixture("catalog_reference.m3u"));
    let before = env.dump();
    let err = env
        .update(&source.id, &fixture("not_a_playlist.bin"))
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::ImportRejected);
    assert_eq!(env.dump(), before);
}

/// SC-005 (update path): a failure part-way through the write rolls everything back.
#[test]
fn failed_update_rolls_back() {
    let env = env();
    let (source, _) = env.add(&fixture("catalog_reference.m3u"));
    env.sql(|c| c.execute_batch(FAIL_TRIGGER).unwrap());
    let before = env.dump();
    // v2 contains an invalid UTF-8 byte on purpose, so work with bytes.
    let mut bytes = fs::read(fixture("catalog_reference_v2.m3u")).unwrap();
    bytes.extend_from_slice(b"#EXTINF:-1,FAIL_HERE\r\nhttps://fail.example.com/live\r\n");
    let path = env.dir.path().join("v2_fail.m3u");
    fs::write(&path, bytes).unwrap();
    let err = env.update(&source.id, &path).unwrap_err();
    assert_eq!(err.code, ErrorCode::Internal);
    assert_eq!(env.dump(), before);
}

/// SC-007: playlist entries survive removal of their channels, by update or by removing
/// the source.
#[test]
fn removing_source_keeps_playlist_entries() {
    let env = env();
    let (source, _) = env.add(&fixture("catalog_reference.m3u"));
    let ids: Vec<String> = env
        .all_channels(&source.id)
        .into_iter()
        .map(|c| c.id)
        .collect();
    env.sql(|c| {
        c.execute(
            "INSERT INTO playlists (id, name, name_key, created_at, updated_at)
             VALUES ('p1', 'Favs', 'favs', 't', 't')",
            [],
        )
        .unwrap();
        // 006: entries are keyed by stream (data-model.md `PlaylistEntry.streamKey`).
        for (i, id) in ids.iter().enumerate() {
            c.execute(
                "INSERT OR IGNORE INTO playlist_entries (playlist_id, stream_key, entry_id,
                                                         position, name, stream_url,
                                                         channel_id, added_at)
                 SELECT 'p1', stream_key, 'pe_' || ?2, ?2, name, stream_url, id, 't'
                 FROM channels WHERE id = ?1",
                rusqlite::params![id, i as i64],
            )
            .unwrap();
        }
        c.execute(
            "INSERT INTO health_checks (channel_id, checked_at, status) VALUES (?1, 't', 'healthy')",
            [&ids[0]],
        )
        .unwrap();
    });
    let entries = env.count("playlist_entries");

    env.update(&source.id, &fixture("catalog_reference_v2.m3u"))
        .unwrap();
    assert_eq!(
        env.count("playlist_entries"),
        entries,
        "update keeps entries"
    );

    env.sql(|c| sources::remove(c, &source.id).unwrap());
    assert_eq!(
        env.count("playlist_entries"),
        entries,
        "removal keeps entries"
    );
    for table in [
        "sources",
        "channels",
        "channel_languages",
        "channel_genres",
        "health_checks",
    ] {
        assert_eq!(env.count(table), 0, "{table} cleaned up");
    }
}

#[test]
fn update_of_missing_source_is_not_found() {
    let env = env();
    let err = env
        .update("src_missing", &fixture("catalog_reference.m3u"))
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
    assert_eq!(env.count("channels"), 0);
}

#[test]
fn skip_reason_names_are_snake_case() {
    let env = env();
    let (_, report) = env.add(&fixture("catalog_reference.m3u"));
    let names: Vec<String> = reasons(&report).into_iter().map(|(r, _)| r).collect();
    assert_eq!(
        names,
        [
            "missing_stream_url",
            "unsupported_scheme",
            "invalid_url",
            "url_has_credentials",
            "field_too_long"
        ]
    );
}

//! Reading, checking, cleaning and previewing a playlist file (specs/006 research.md R9,
//! contracts/playlist-file.md "Fields").
//!
//! Nothing here uses the network, the logo cache or the scan (FR-029, SC-005): addresses are
//! only parsed. The cleaned file stays in Rust; the webview gets counts and names only.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use rusqlite::Connection;

use super::file::{FORMAT, FileChannel, FilePlaylist, PlaylistFile, VERSION};
use super::{
    CHANNEL_NAME_MAX, DESCRIPTION_MAX, FILE_MAX_BYTES, MAX_ENTRIES, MAX_PLAYLISTS, NAME_MAX,
    SOURCE_NAME_MAX, clean_line, clean_text, cut, name_key,
};
use crate::db::playlists as db;
use crate::discovery::normalize::{country, language};
use crate::discovery::stream_url::{validate_logo_url, validate_stream_url};
use crate::errors::AppError;
use crate::models::channel::Genre;
use crate::models::import::SkipReason;
use crate::models::playlist::{
    ImportMatch, ImportPreviewPlaylist, ImportSkipCount, ImportSkipReason,
};

/// The name of a playlist whose name is blank after cleaning.
pub const UNNAMED_PLAYLIST: &str = "Unnamed playlist";

/// Why a file is refused before any preview (contracts/commands.md `preview_playlist_import`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    TooLarge,
    NotStreamShelf,
    NewerVersion,
    /// A short reason such as "line 12: expected a list".
    Damaged(String),
    /// The file could not be opened or read.
    Unreadable,
}

impl Refusal {
    pub fn message(&self) -> String {
        match self {
            Self::TooLarge => "This file is larger than 10 MB.".to_owned(),
            Self::NotStreamShelf => "This is not a StreamShelf playlist file.".to_owned(),
            Self::NewerVersion => {
                "This file was made by a newer version of StreamShelf.".to_owned()
            }
            Self::Damaged(reason) => format!("This file is damaged: {reason}."),
            Self::Unreadable => "This file could not be read.".to_owned(),
        }
    }

    /// The `reason=` of the `playlist import refused` log line.
    pub fn log_reason(&self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::NotStreamShelf => "not_streamshelf",
            Self::NewerVersion => "newer_version",
            Self::Damaged(_) => "damaged",
            Self::Unreadable => "unreadable",
        }
    }
}

impl From<io::Error> for Refusal {
    fn from(_: io::Error) -> Self {
        Self::Unreadable
    }
}

/// "line 12: expected a list" from a `serde_json` error.
fn short_reason(err: &serde_json::Error) -> String {
    let text = err.to_string();
    let text = text
        .rsplit_once(" at line ")
        .map_or(text.as_str(), |(head, _)| head);
    let text = match text.split_once(", expected ") {
        Some((_, expected)) => format!("expected {expected}"),
        None => text.to_owned(),
    };
    let text = text
        .replace("a sequence", "a list")
        .replace("a map", "an object")
        .replace("EOF while parsing", "the file ends inside")
        .replace('`', "\"");
    format!("line {}: {text}", err.line())
}

/// `format` and `version` of any JSON object, whatever their types.
#[derive(serde::Deserialize)]
struct Header {
    #[serde(default)]
    format: Option<serde_json::Value>,
    #[serde(default)]
    version: Option<serde_json::Value>,
}

/// Parse file bytes: an optional BOM, the header checks, then the version 1 types.
pub fn parse_bytes(bytes: &[u8]) -> Result<PlaylistFile, Refusal> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Refusal::Damaged("the text is not UTF-8".to_owned()))?;
    // First pass: only the header is kept; everything else is skipped without being built.
    let header: Header = serde_json::from_str(text).map_err(|e| match e.classify() {
        serde_json::error::Category::Data => Refusal::NotStreamShelf,
        _ => Refusal::Damaged(short_reason(&e)),
    })?;
    if header.format.as_ref().and_then(|f| f.as_str()) != Some(FORMAT) {
        return Err(Refusal::NotStreamShelf);
    }
    match header.version.as_ref().and_then(serde_json::Value::as_u64) {
        Some(v) if v == u64::from(VERSION) => {}
        Some(v) if v > u64::from(VERSION) => return Err(Refusal::NewerVersion),
        _ => return Err(Refusal::NotStreamShelf),
    }
    serde_json::from_str(text).map_err(|e| Refusal::Damaged(short_reason(&e)))
}

/// Read and check a file; one over 10 MB is refused before it is read.
pub fn read_file(path: &Path) -> Result<PlaylistFile, Refusal> {
    if fs::metadata(path)?.len() > FILE_MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    let bytes = fs::read(path)?;
    if bytes.len() as u64 > FILE_MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    parse_bytes(&bytes)
}

// ---------------------------------------------------------------------------------------------
// Cleaning

/// One channel ready to be saved (data-model.md `PlaylistEntry`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanEntry {
    pub stream_key: String,
    pub stream_url: String,
    pub name: String,
    pub logo_url: Option<String>,
    pub country_code: Option<String>,
    pub languages: Vec<String>,
    pub genres: Vec<Genre>,
    pub source_name: Option<String>,
    pub channel_id: Option<String>,
}

/// One playlist ready to be saved, with what cleaning did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanPlaylist {
    pub name: String,
    pub description: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    /// In file order, one per stream.
    pub entries: Vec<CleanEntry>,
    pub skipped: BTreeMap<ImportSkipReason, u32>,
    pub duplicates: u32,
    pub trimmed: u32,
}

impl CleanPlaylist {
    pub fn skipped_total(&self) -> u32 {
        self.skipped.values().sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanFile {
    pub exported_at: Option<String>,
    pub playlists: Vec<CleanPlaylist>,
}

impl CleanFile {
    pub fn channel_count(&self) -> usize {
        self.playlists.iter().map(|p| p.entries.len()).sum()
    }

    pub fn skipped_total(&self) -> u32 {
        self.playlists
            .iter()
            .map(CleanPlaylist::skipped_total)
            .sum()
    }
}

/// A valid RFC 3339 time as UTC with milliseconds, else `None`.
pub fn clean_time(raw: Option<&str>) -> Option<String> {
    let parsed = chrono::DateTime::parse_from_rfc3339(raw?.trim()).ok()?;
    Some(
        parsed
            .with_timezone(&chrono::Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    )
}

/// `text` cleaned and cut to `max`, adding one to `trimmed` when cut.
fn limited(text: String, max: usize, trimmed: &mut u32) -> String {
    let (text, was_cut) = cut(&text, max);
    if was_cut {
        *trimmed += 1;
    }
    text
}

fn skip_reason(reason: SkipReason) -> ImportSkipReason {
    match reason {
        SkipReason::MissingStreamUrl => ImportSkipReason::MissingUrl,
        SkipReason::UnsupportedScheme => ImportSkipReason::UnsupportedScheme,
        SkipReason::InvalidUrl => ImportSkipReason::InvalidUrl,
        SkipReason::UrlHasCredentials => ImportSkipReason::UrlHasCredentials,
        SkipReason::FieldTooLong => ImportSkipReason::FieldTooLong,
    }
}

/// Lookups repeated for every channel, remembered per distinct value (a large file repeats
/// a few languages and countries many times).
#[derive(Default)]
struct Lookups {
    languages: HashMap<String, Option<&'static str>>,
    countries: HashMap<String, Option<&'static str>>,
}

impl Lookups {
    fn language(&mut self, raw: &str) -> Option<&'static str> {
        if let Some(found) = self.languages.get(raw) {
            return *found;
        }
        let found = language::lookup(raw);
        self.languages.insert(raw.to_owned(), found);
        found
    }

    fn country(&mut self, raw: &str) -> Option<&'static str> {
        if let Some(found) = self.countries.get(raw) {
            return *found;
        }
        let found = country::lookup_code(raw).map(|c| c.code);
        self.countries.insert(raw.to_owned(), found);
        found
    }
}

fn clean_channel(
    c: &FileChannel,
    trimmed: &mut u32,
    lookups: &mut Lookups,
) -> Result<CleanEntry, ImportSkipReason> {
    let name = clean_line(c.name.as_deref().unwrap_or(""));
    if name.is_empty() {
        return Err(ImportSkipReason::MissingName);
    }
    let raw_url = c.stream_url.as_deref().unwrap_or("").trim();
    if raw_url.is_empty() {
        return Err(ImportSkipReason::MissingUrl);
    }
    let url = validate_stream_url(raw_url).map_err(skip_reason)?;

    let mut languages: Vec<String> = Vec::new();
    for code in c.languages.iter().filter_map(|l| lookups.language(l)) {
        if !languages.iter().any(|l| l == code) {
            languages.push(code.to_owned());
        }
    }
    let mut genres: Vec<Genre> = Vec::new();
    for genre in c
        .genres
        .iter()
        .map(|g| Genre::parse(g.trim()).unwrap_or(Genre::Other))
    {
        if !genres.contains(&genre) {
            genres.push(genre);
        }
    }
    let source_name = c
        .source_name
        .as_deref()
        .map(clean_line)
        .filter(|s| !s.is_empty())
        .map(|s| limited(s, SOURCE_NAME_MAX, trimmed));
    let channel_id = c
        .channel_id
        .as_deref()
        .map(clean_line)
        .filter(|id| id.starts_with("ch_") && id.len() <= 64);

    Ok(CleanEntry {
        stream_key: url.key,
        stream_url: url.original,
        name: limited(name, CHANNEL_NAME_MAX, trimmed),
        logo_url: c.logo_url.as_deref().and_then(validate_logo_url),
        country_code: c
            .country_code
            .as_deref()
            .and_then(|code| lookups.country(code))
            .map(str::to_owned),
        languages,
        genres,
        source_name,
        channel_id,
    })
}

fn clean_playlist(p: &FilePlaylist, lookups: &mut Lookups) -> CleanPlaylist {
    let mut trimmed = 0;
    let name = limited(clean_line(&p.name), NAME_MAX, &mut trimmed);
    let name = if name.is_empty() {
        UNNAMED_PLAYLIST.to_owned()
    } else {
        name
    };
    let description = limited(clean_text(&p.description), DESCRIPTION_MAX, &mut trimmed);
    let mut entries = Vec::new();
    let mut skipped: BTreeMap<ImportSkipReason, u32> = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut duplicates = 0;
    for channel in &p.channels {
        match clean_channel(channel, &mut trimmed, lookups) {
            Err(reason) => *skipped.entry(reason).or_default() += 1,
            Ok(entry) if !seen.insert(entry.stream_key.clone()) => duplicates += 1,
            Ok(entry) => entries.push(entry),
        }
    }
    CleanPlaylist {
        name,
        description,
        created_at: clean_time(p.created_at.as_deref()),
        updated_at: clean_time(p.updated_at.as_deref()),
        entries,
        skipped,
        duplicates,
        trimmed,
    }
}

/// Clean every field (contracts/playlist-file.md "Fields").
pub fn clean(doc: &PlaylistFile) -> CleanFile {
    CleanFile {
        exported_at: clean_time(doc.exported_at.as_deref()),
        playlists: {
            let mut lookups = Lookups::default();
            doc.playlists
                .iter()
                .map(|p| clean_playlist(p, &mut lookups))
                .collect()
        },
    }
}

// ---------------------------------------------------------------------------------------------
// Preview

/// What applying one playlist would do (used by the preview and by apply's limit check).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub name: String,
    /// `true` = a new playlist; `false` = merge into the match.
    pub new: bool,
    /// Entries the target playlist holds now (0 for a new one).
    pub existing: u32,
    /// Entries this playlist would add.
    pub adds: u32,
}

/// The limit message when `plans` would exceed FR-010, given `playlists_now` playlists.
pub fn limit_problem(
    file_playlists: usize,
    playlists_now: usize,
    plans: &[Plan],
) -> Option<String> {
    if file_playlists > MAX_PLAYLISTS {
        return Some(
            "This file has more than 500 playlists. StreamShelf keeps up to 500.".to_owned(),
        );
    }
    let created = plans.iter().filter(|p| p.new).count();
    if playlists_now + created > MAX_PLAYLISTS {
        return Some(
            "Importing would make more than 500 playlists. Delete some playlists, or merge into \
             existing ones."
                .to_owned(),
        );
    }
    plans
        .iter()
        .find(|p| (p.existing + p.adds) as usize > MAX_ENTRIES)
        .map(|p| {
            if p.new {
                format!(
                    "“{}” has more than 5,000 channels. A playlist can hold up to 5,000.",
                    p.name
                )
            } else {
                format!(
                    "Merging would put more than 5,000 channels in “{}”.",
                    p.name
                )
            }
        })
}

/// The preview rows and limit problem for `file`, with merge as the choice for every match.
pub fn preview(
    conn: &Connection,
    file: &CleanFile,
) -> Result<(Vec<ImportPreviewPlaylist>, Option<String>), AppError> {
    let mut rows = Vec::with_capacity(file.playlists.len());
    let mut plans = Vec::with_capacity(file.playlists.len());
    for (index, p) in file.playlists.iter().enumerate() {
        let targets = db::import_targets(conn, p)?;
        let matched = db::find_by_name_key(conn, &name_key(&p.name))?;
        let already_there = match &matched {
            Some(m) => db::held_count(conn, &m.id, targets.keys())?,
            None => 0,
        };
        let total = targets.len() as u32;
        let in_sources = targets.connected();
        plans.push(Plan {
            name: p.name.clone(),
            new: matched.is_none(),
            existing: matched.as_ref().map_or(0, |m| m.entry_count),
            adds: total - already_there,
        });
        rows.push(ImportPreviewPlaylist {
            index: index as u32,
            name: p.name.clone(),
            total,
            in_sources,
            new_to_you: total - in_sources,
            skipped: p
                .skipped
                .iter()
                .map(|(&reason, &count)| ImportSkipCount { reason, count })
                .collect(),
            duplicates: p.duplicates + targets.duplicates,
            trimmed: p.trimmed,
            matched: matched.map(|m| ImportMatch {
                playlist_id: m.id,
                name: m.name,
                entry_count: m.entry_count,
            }),
            already_there,
        });
    }
    let problem = limit_problem(file.playlists.len(), db::count_all(conn)?, &plans);
    Ok((rows, problem))
}

// 006 T054 (reading and cleaning) and T055 (matching).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::portability::file::FileChannel;
    use rusqlite::params;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/playlists/");

    fn fixture(name: &str) -> Result<PlaylistFile, Refusal> {
        read_file(&Path::new(FIXTURES).join(name))
    }

    fn cleaned(name: &str) -> CleanFile {
        clean(&fixture(name).unwrap())
    }

    fn skipped(p: &CleanPlaylist, reason: ImportSkipReason) -> u32 {
        p.skipped.get(&reason).copied().unwrap_or(0)
    }

    #[test]
    fn refused_files_give_their_message_and_reason() {
        let cases = [
            (
                "wrong_format.json",
                "This is not a StreamShelf playlist file.",
                "not_streamshelf",
            ),
            (
                "version2.streamshelf.json",
                "This file was made by a newer version of StreamShelf.",
                "newer_version",
            ),
            (
                "bad_json.streamshelf.json",
                "This file is damaged: line 6: the file ends inside an object.",
                "damaged",
            ),
            (
                "wrong_types.streamshelf.json",
                "This file is damaged: line 7: expected a list.",
                "damaged",
            ),
        ];
        for (file, message, reason) in cases {
            let refusal = fixture(file).unwrap_err();
            assert_eq!(refusal.message(), message, "{file}");
            assert_eq!(refusal.log_reason(), reason, "{file}");
        }
        for text in [
            "[1, 2]",
            r#"{"format": "streamshelf-playlists", "version": 0, "playlists": []}"#,
            r#"{"format": "streamshelf-playlists", "version": 1.5, "playlists": []}"#,
            r#"{"format": "streamshelf-playlists", "version": "1", "playlists": []}"#,
            r#"{"version": 1, "playlists": []}"#,
        ] {
            assert_eq!(
                parse_bytes(text.as_bytes()).unwrap_err(),
                Refusal::NotStreamShelf,
                "{text}"
            );
        }
        assert_eq!(
            parse_bytes(b"\xff\xfe{}").unwrap_err().message(),
            "This file is damaged: the text is not UTF-8."
        );
        assert_eq!(
            read_file(Path::new("missing.streamshelf.json")).unwrap_err(),
            Refusal::Unreadable
        );
    }

    #[test]
    fn a_file_over_10_mb_is_refused_before_it_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.streamshelf.json");
        // Sparse on most file systems: the length is set without writing.
        let file = fs::File::create(&path).unwrap();
        file.set_len(FILE_MAX_BYTES + 1).unwrap();
        let refusal = read_file(&path).unwrap_err();
        assert_eq!(refusal, Refusal::TooLarge);
        assert_eq!(refusal.message(), "This file is larger than 10 MB.");
        assert_eq!(refusal.log_reason(), "too_large");
    }

    #[test]
    fn reads_a_valid_file_with_or_without_a_bom() {
        let file = cleaned("valid_two.streamshelf.json");
        assert_eq!(
            file.exported_at.as_deref(),
            Some("2026-12-06T12:00:00.000Z")
        );
        let names: Vec<_> = file.playlists.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Morning News", "Kids"]);
        let morning = &file.playlists[0];
        assert_eq!(morning.description, "Early shows\nevery day");
        assert_eq!(
            morning.created_at.as_deref(),
            Some("2026-12-01T08:00:00.000Z")
        );
        assert_eq!(
            morning.updated_at.as_deref(),
            Some("2026-12-06T07:30:00.000Z")
        );
        let alpha = &morning.entries[0];
        assert_eq!(alpha.name, "Alpha News");
        assert_eq!(alpha.stream_key, "http://alpha.test/live.m3u8");
        assert_eq!(
            alpha.logo_url.as_deref(),
            Some("http://alpha.test/logo.png")
        );
        assert_eq!(alpha.country_code.as_deref(), Some("GB"));
        assert_eq!(alpha.languages, ["en"]);
        assert_eq!(alpha.genres, [Genre::News]);
        assert_eq!(alpha.source_name.as_deref(), Some("News list"));
        assert_eq!(
            alpha.channel_id.as_deref(),
            Some("ch_0123456789abcdef0123456789abcdef")
        );

        assert_eq!(cleaned("empty.streamshelf.json").playlists.len(), 0);
        let bom = cleaned("bom.streamshelf.json");
        assert_eq!(bom.playlists[0].entries[0].name, "Alpha News");
    }

    #[test]
    fn missing_fields_and_bad_addresses_are_skipped_and_counted() {
        let missing = &cleaned("missing_fields.streamshelf.json").playlists[0];
        assert_eq!(skipped(missing, ImportSkipReason::MissingName), 2);
        assert_eq!(skipped(missing, ImportSkipReason::MissingUrl), 1);
        assert_eq!(missing.entries.len(), 1);
        assert_eq!(missing.entries[0].name, "Kept");

        let bad = &cleaned("bad_urls.streamshelf.json").playlists[0];
        assert_eq!(skipped(bad, ImportSkipReason::UnsupportedScheme), 2);
        assert_eq!(skipped(bad, ImportSkipReason::UrlHasCredentials), 1);
        assert_eq!(skipped(bad, ImportSkipReason::FieldTooLong), 1);
        assert_eq!(skipped(bad, ImportSkipReason::InvalidUrl), 1);
        assert_eq!(skipped(bad, ImportSkipReason::MissingUrl), 1);
        assert_eq!(bad.skipped_total(), 6);
        assert_eq!(bad.entries.len(), 1);
        assert_eq!(
            bad.entries[0].logo_url, None,
            "a bad logo is dropped, not skipped"
        );
    }

    #[test]
    fn duplicates_keep_the_first() {
        let dupes = &cleaned("duplicates.streamshelf.json").playlists[0];
        let names: Vec<_> = dupes.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["First", "Other"]);
        assert_eq!(dupes.duplicates, 2);
    }

    #[test]
    fn long_text_is_cleaned_cut_and_counted() {
        let p = &cleaned("long_text.streamshelf.json").playlists[0];
        assert_eq!(p.name, "P".repeat(100));
        assert_eq!(p.description.chars().count(), 500);
        assert_eq!(p.entries[0].name.chars().count(), 200);
        assert_eq!(p.entries[0].source_name.as_deref().unwrap().len(), 100);
        assert_eq!(p.entries[1].name, "Tab andnul");
        assert_eq!(p.trimmed, 4, "name, description, channel name, source name");

        let blank = FilePlaylist {
            name: " \u{7} ".to_owned(),
            description: String::new(),
            created_at: Some("not a time".to_owned()),
            updated_at: Some("2026-12-06T09:30:00+02:00".to_owned()),
            channels: vec![],
        };
        let p = clean_playlist(&blank, &mut Lookups::default());
        assert_eq!(p.name, UNNAMED_PLAYLIST);
        assert_eq!(p.created_at, None);
        assert_eq!(p.updated_at.as_deref(), Some("2026-12-06T07:30:00.000Z"));
    }

    #[test]
    fn unknown_values_are_dropped_or_become_other() {
        let file = cleaned("unknown_values.streamshelf.json");
        let e = &file.playlists[0].entries[0];
        assert_eq!(e.country_code, None);
        assert_eq!(e.languages, ["en", "es"]);
        assert_eq!(e.genres, [Genre::News, Genre::Other]);
    }

    // ---- T055: matching

    fn db_with_channels() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&mut conn, Vec::new()).unwrap();
        conn.execute(
            "INSERT INTO sources (id, display_name, location, format, enabled, created_at,
                                  updated_at)
             VALUES ('s', 'List', 's', 'user_m3u', 1, 't', 't')",
            [],
        )
        .unwrap();
        for (id, key) in [
            ("ch_a", "http://alpha.test/live.m3u8"),
            ("ch_moved", "http://moved.test/new.m3u8"),
        ] {
            conn.execute(
                "INSERT INTO channels (id, source_id, stream_key, name, original_name, stream_url,
                                       is_primary, created_at, updated_at)
                 VALUES (?1, 's', ?2, ?1, ?1, ?2, 1, 't', 't')",
                params![id, key],
            )
            .unwrap();
        }
        conn
    }

    fn entry(name: &str, url: &str, channel_id: Option<&str>) -> FileChannel {
        FileChannel {
            name: Some(name.to_owned()),
            stream_url: Some(url.to_owned()),
            logo_url: None,
            country_code: None,
            languages: vec![],
            genres: vec![],
            source_name: None,
            channel_id: channel_id.map(str::to_owned),
        }
    }

    fn file_of(playlists: Vec<(&str, Vec<FileChannel>)>) -> CleanFile {
        clean(&PlaylistFile::new(
            "2026-12-06T12:00:00.000Z".to_owned(),
            "test".to_owned(),
            playlists
                .into_iter()
                .map(|(name, channels)| FilePlaylist {
                    name: name.to_owned(),
                    description: String::new(),
                    created_at: None,
                    updated_at: None,
                    channels,
                })
                .collect(),
        ))
    }

    #[test]
    fn in_sources_counts_by_stream_key_then_channel_id() {
        let conn = db_with_channels();
        let file = file_of(vec![(
            "Mix",
            vec![
                entry("Alpha", "http://ALPHA.test/live.m3u8", None),
                entry("Moved", "http://moved.test/old.m3u8", Some("ch_moved")),
                entry("Stranger", "http://nowhere.test/x", Some("ch_unknown")),
            ],
        )]);
        let (rows, problem) = preview(&conn, &file).unwrap();
        assert_eq!(problem, None);
        let row = &rows[0];
        assert_eq!((row.total, row.in_sources, row.new_to_you), (3, 2, 1));
        assert_eq!(row.matched, None);
        assert_eq!(row.already_there, 0);
    }

    #[test]
    fn a_playlist_matches_by_name_key_and_counts_what_is_already_there() {
        let mut conn = db_with_channels();
        let existing = db::create(&conn, "Morning News", None).unwrap();
        db::add_channel(&mut conn, &existing.id, "ch_a").unwrap();
        let file = file_of(vec![(
            "  morning NEWS ",
            vec![
                entry("Alpha", "http://alpha.test/live.m3u8", None),
                entry("Beta", "http://beta.test/live.m3u8", None),
            ],
        )]);
        let (rows, _) = preview(&conn, &file).unwrap();
        let row = &rows[0];
        assert_eq!(row.name, "morning NEWS");
        let m = row.matched.as_ref().unwrap();
        assert_eq!(
            (m.playlist_id.as_str(), m.name.as_str(), m.entry_count),
            (existing.id.as_str(), "Morning News", 1)
        );
        assert_eq!(row.already_there, 1);
    }

    #[test]
    fn limits_give_a_problem() {
        let plan = |new: bool, existing: u32, adds: u32| Plan {
            name: "Big".to_owned(),
            new,
            existing,
            adds,
        };
        assert_eq!(limit_problem(1, 0, &[plan(true, 0, 5_000)]), None);
        assert_eq!(
            limit_problem(1, 0, &[plan(true, 0, 5_001)]).unwrap(),
            "“Big” has more than 5,000 channels. A playlist can hold up to 5,000."
        );
        assert_eq!(
            limit_problem(1, 1, &[plan(false, 4_990, 11)]).unwrap(),
            "Merging would put more than 5,000 channels in “Big”."
        );
        assert_eq!(limit_problem(1, 499, &[plan(true, 0, 1)]), None);
        assert!(
            limit_problem(1, 500, &[plan(true, 0, 1)])
                .unwrap()
                .starts_with("Importing would make more than 500 playlists.")
        );
        assert_eq!(
            limit_problem(1, 500, &[plan(false, 0, 1)]),
            None,
            "merging adds none"
        );
        assert!(
            limit_problem(501, 0, &[])
                .unwrap()
                .starts_with("This file has more than 500 playlists.")
        );
    }

    #[test]
    fn preview_reports_a_file_with_501_playlists() {
        let conn = db_with_channels();
        let file = file_of((0..501).map(|_| ("Same", vec![])).collect());
        let (_, problem) = preview(&conn, &file).unwrap();
        assert!(
            problem
                .unwrap()
                .starts_with("This file has more than 500 playlists.")
        );
    }
}

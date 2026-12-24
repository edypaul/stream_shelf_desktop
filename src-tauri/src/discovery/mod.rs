//! Pure catalog ingestion: bytes → validated, normalized, deduplicated channels
//! (research.md R1–R9). No Tauri and no database types here (constitution Principle V).

pub mod identity;
pub mod m3u;
pub mod normalize;
pub mod primary;
pub mod stream_url;

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use crate::models::channel::Genre;
use crate::models::import::{ImportRejectReason, MAX_SKIPPED_DETAILS, SkipReason, SkippedEntry};
use normalize::{country, genre, language, name};

/// Largest accepted file (research.md R3).
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// Most entries in one file (FR-003).
pub const MAX_ENTRIES: usize = 50_000;
/// Longest title or attribute value, in characters (FR-004).
pub const MAX_FIELD_CHARS: usize = 512;
/// Bytes inspected for NUL to detect binary files.
const BINARY_SNIFF_BYTES: usize = 8 * 1024;

/// One normalized channel ready to store (data-model.md Channel table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewChannel {
    /// Line of the entry that supplied this channel.
    pub line: u32,
    pub stream_key: String,
    pub stream_url: String,
    pub name: String,
    pub original_name: String,
    pub logo_url: Option<String>,
    pub country_code: Option<String>,
    pub country_name: Option<String>,
    pub group_title: Option<String>,
    pub epg_id: Option<String>,
    pub quality: Option<String>,
    pub notes: Vec<String>,
    pub languages: Vec<String>,
    pub genres: Vec<Genre>,
}

/// Output of [`parse_catalog`]: everything needed to apply the import and build its report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedCatalog {
    pub channels: Vec<NewChannel>,
    pub total_entries: u32,
    pub duplicates_combined: u32,
    /// Count per skip reason, in [`SkipReason::ALL`] order; zero counts omitted.
    pub skipped: Vec<(SkipReason, u32)>,
    /// First 200 skipped entries in file order.
    pub skipped_entries: Vec<SkippedEntry>,
    pub skipped_entries_truncated: bool,
    pub replaced_characters: u32,
    /// The playlist's guide address after the catalog address rules; `None` when absent or
    /// refused (009 data-model.md `sources.guide_url`).
    pub guide_url: Option<String>,
}

/// A playlist header's guide address, kept only when it passes the catalog address rules
/// (http or https, no user name or password, no local or private host; no fragment). Names
/// are checked again when the guide is fetched.
pub fn guide_address(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.chars().count() > stream_url::MAX_URL_CHARS {
        return None;
    }
    let mut url = url::Url::parse(raw).ok()?;
    url.set_fragment(None);
    crate::net::address::check_url(&url, &crate::net::NetPolicy::strict()).ok()?;
    Some(url.to_string())
}

/// Read a file chosen by the user, enforcing the size limit before and while reading.
/// Returns the bytes and the file name (never the folder path).
pub fn read_catalog_file(path: &Path) -> Result<(Vec<u8>, String), ImportRejectReason> {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or(ImportRejectReason::ReadFailed)?;
    let meta = std::fs::metadata(path).map_err(|_| ImportRejectReason::ReadFailed)?;
    if !meta.is_file() {
        return Err(ImportRejectReason::ReadFailed);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(ImportRejectReason::FileTooLarge);
    }
    let file = std::fs::File::open(path).map_err(|_| ImportRejectReason::ReadFailed)?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ImportRejectReason::ReadFailed)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(ImportRejectReason::FileTooLarge); // grew after the size check
    }
    Ok((bytes, file_name))
}

/// Decode UTF-8, replacing invalid sequences with U+FFFD and counting them.
fn decode(bytes: &[u8]) -> (String, u32) {
    let mut text = String::with_capacity(bytes.len());
    let mut replaced = 0u32;
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        if !chunk.invalid().is_empty() {
            text.push('\u{FFFD}');
            replaced += 1;
        }
    }
    (text, replaced)
}

fn too_long(s: &str) -> bool {
    s.chars().count() > MAX_FIELD_CHARS
}

fn non_empty(s: Option<&str>) -> Option<&str> {
    s.map(str::trim).filter(|v| !v.is_empty())
}

/// Validate and normalize one entry, or say why it is skipped.
fn normalize_entry(entry: &m3u::RawEntry) -> Result<NewChannel, SkipReason> {
    let url = stream_url::validate_stream_url(&entry.url)?;
    if entry.title.as_deref().is_some_and(too_long)
        // tvg-logo has its own URL rule: over 2,048 characters it is dropped, not skipped.
        || entry.attrs.iter().any(|(k, v)| k != "tvg-logo" && too_long(v))
        || entry.ext_group.as_deref().is_some_and(too_long)
    {
        return Err(SkipReason::FieldTooLong);
    }

    let country = entry.attr("tvg-country").and_then(country::parse);
    let languages = entry
        .attr("tvg-language")
        .map(language::parse)
        .unwrap_or_default();
    let group_title = non_empty(entry.attr("group-title"))
        .or_else(|| non_empty(entry.ext_group.as_deref()))
        .map(str::to_owned);

    // Name: title, then tvg-name, then the stream host.
    let original_name = entry
        .title
        .as_deref()
        .filter(|t| !name::base_name(t).is_empty())
        .or_else(|| {
            entry
                .attr("tvg-name")
                .filter(|t| !name::base_name(t).is_empty())
        })
        .map(str::to_owned)
        .or_else(|| stream_url::host_of(&url.original))
        .unwrap_or_else(|| url.key.clone());
    let cleaned = name::clean_name(&original_name, country.map(|c| c.code), &languages);

    Ok(NewChannel {
        line: entry.line,
        stream_key: url.key,
        stream_url: url.original,
        name: cleaned.name,
        original_name,
        logo_url: entry
            .attr("tvg-logo")
            .and_then(stream_url::validate_logo_url),
        country_code: country.map(|c| c.code.to_owned()),
        country_name: country.map(|c| c.name.to_owned()),
        genres: genre::from_group(group_title.as_deref()),
        group_title,
        epg_id: non_empty(entry.attr("tvg-id")).map(str::to_owned),
        quality: cleaned.quality,
        notes: cleaned.notes,
        languages,
    })
}

/// Parse, validate, normalize and deduplicate a playlist (FR-002..FR-005, FR-011..FR-018).
pub fn parse_catalog(bytes: &[u8]) -> Result<ParsedCatalog, ImportRejectReason> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(ImportRejectReason::FileTooLarge);
    }
    if bytes[..bytes.len().min(BINARY_SNIFF_BYTES)].contains(&0) {
        return Err(ImportRejectReason::NotAPlaylist);
    }
    let (text, replaced_characters) = decode(bytes);
    let doc = m3u::read(&text, MAX_ENTRIES).map_err(|_| ImportRejectReason::TooManyEntries)?;

    let mut out = ParsedCatalog {
        replaced_characters,
        total_entries: u32::try_from(doc.entry_count()).unwrap_or(u32::MAX),
        guide_url: doc.guide_url.as_deref().and_then(guide_address),
        ..ParsedCatalog::default()
    };
    let mut skips: Vec<SkippedEntry> = doc
        .missing_url_lines
        .iter()
        .map(|&line| SkippedEntry {
            line,
            reason: SkipReason::MissingStreamUrl,
        })
        .collect();
    let mut by_key: HashMap<String, usize> = HashMap::new();

    for entry in &doc.entries {
        match normalize_entry(entry) {
            Err(reason) => skips.push(SkippedEntry {
                line: entry.line,
                reason,
            }),
            Ok(ch) => {
                if let Some(&index) = by_key.get(&ch.stream_key) {
                    // Same stream twice in one source: first entry wins, lists merge (FR-018).
                    let first = &mut out.channels[index];
                    for lang in ch.languages {
                        if !first.languages.contains(&lang) {
                            first.languages.push(lang);
                        }
                    }
                    first.genres = genre::merge(std::mem::take(&mut first.genres), &ch.genres);
                    out.duplicates_combined += 1;
                } else {
                    by_key.insert(ch.stream_key.clone(), out.channels.len());
                    out.channels.push(ch);
                }
            }
        }
    }

    if out.channels.is_empty() {
        return Err(if doc.has_marker {
            ImportRejectReason::NoValidEntries
        } else {
            ImportRejectReason::NotAPlaylist
        });
    }

    skips.sort_by_key(|s| s.line);
    out.skipped = SkipReason::ALL
        .into_iter()
        .filter_map(|reason| {
            let n = skips.iter().filter(|s| s.reason == reason).count();
            (n > 0).then(|| (reason, u32::try_from(n).unwrap_or(u32::MAX)))
        })
        .collect();
    out.skipped_entries_truncated = skips.len() > MAX_SKIPPED_DETAILS;
    skips.truncate(MAX_SKIPPED_DETAILS);
    out.skipped_entries = skips;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<ParsedCatalog, ImportRejectReason> {
        parse_catalog(text.as_bytes())
    }

    fn skipped(p: &ParsedCatalog, reason: SkipReason) -> u32 {
        p.skipped
            .iter()
            .find(|(r, _)| *r == reason)
            .map_or(0, |(_, n)| *n)
    }

    #[test]
    fn rejects_oversized_binary_and_empty_input() {
        let big = vec![b'a'; (MAX_FILE_BYTES + 1) as usize];
        assert_eq!(parse_catalog(&big), Err(ImportRejectReason::FileTooLarge));
        assert_eq!(
            parse_catalog(b"#EXTM3U\n\0\x01\x02"),
            Err(ImportRejectReason::NotAPlaylist)
        );
        assert_eq!(parse(""), Err(ImportRejectReason::NotAPlaylist));
        assert_eq!(
            parse("Dear diary,\nthis is not a playlist.\n"),
            Err(ImportRejectReason::NotAPlaylist)
        );
    }

    #[test]
    fn rejects_playlists_without_valid_entries() {
        assert_eq!(
            parse("#EXTM3U\n#EXTINF:-1,A\nrtmp://example.com/a\n"),
            Err(ImportRejectReason::NoValidEntries)
        );
        assert_eq!(parse("#EXTM3U\n"), Err(ImportRejectReason::NoValidEntries));
    }

    #[test]
    fn rejects_too_many_entries() {
        let mut text = String::from("#EXTM3U\n");
        for i in 0..=MAX_ENTRIES {
            text.push_str(&format!("http://example.com/{i}\n"));
        }
        assert_eq!(parse(&text), Err(ImportRejectReason::TooManyEntries));
    }

    #[test]
    fn records_every_skip_reason_with_line_numbers() {
        let long_title = "x".repeat(MAX_FIELD_CHARS + 1);
        let text = format!(
            "#EXTM3U\n#EXTINF:-1,Good\nhttp://example.com/good\n#EXTINF:-1,Scheme\nrtmp://example.com/a\n#EXTINF:-1,Bad\nhttp://\n#EXTINF:-1,Creds\nhttp://u:p@example.com/a\n#EXTINF:-1,{long_title}\nhttp://example.com/long\n#EXTINF:-1,NoUrl\n"
        );
        let p = parse(&text).unwrap();
        assert_eq!(p.channels.len(), 1);
        assert_eq!(p.total_entries, 6);
        for reason in SkipReason::ALL {
            assert_eq!(skipped(&p, reason), 1, "{reason:?}");
        }
        let lines: Vec<(u32, SkipReason)> = p
            .skipped_entries
            .iter()
            .map(|s| (s.line, s.reason))
            .collect();
        assert_eq!(
            lines,
            vec![
                (4, SkipReason::UnsupportedScheme),
                (6, SkipReason::InvalidUrl),
                (8, SkipReason::UrlHasCredentials),
                (10, SkipReason::FieldTooLong),
                (12, SkipReason::MissingStreamUrl),
            ]
        );
    }

    #[test]
    fn long_attribute_is_field_too_long() {
        let text = format!(
            "#EXTINF:-1 group-title=\"{}\",A\nhttp://example.com/a\n#EXTINF:-1,B\nhttp://example.com/b\n",
            "g".repeat(MAX_FIELD_CHARS + 1)
        );
        let p = parse(&text).unwrap();
        assert_eq!(skipped(&p, SkipReason::FieldTooLong), 1);
    }

    #[test]
    fn overlong_logo_is_dropped_but_entry_kept() {
        let long_logo = format!("https://example.com/{}.png", "a".repeat(2100));
        let mid_logo = format!("https://example.com/{}.png", "a".repeat(600));
        let text = format!(
            "#EXTINF:-1 tvg-logo=\"{long_logo}\",Long
http://example.com/a
#EXTINF:-1 tvg-logo=\"{mid_logo}\",Mid
http://example.com/b
"
        );
        let p = parse(&text).unwrap();
        assert_eq!(p.channels.len(), 2);
        assert!(p.skipped.is_empty());
        assert_eq!(p.channels[0].logo_url, None);
        assert_eq!(p.channels[1].logo_url.as_deref(), Some(mid_logo.as_str()));
    }

    #[test]
    fn combines_same_source_duplicates() {
        let text = "#EXTM3U\n#EXTINF:-1 tvg-language=\"English\" group-title=\"News\",First\nhttp://EXAMPLE.com/live#a\n#EXTINF:-1 tvg-language=\"Spanish\" group-title=\"Sports\",Second\nhttp://example.com/live\n";
        let p = parse(text).unwrap();
        assert_eq!(p.channels.len(), 1);
        assert_eq!(p.duplicates_combined, 1);
        let ch = &p.channels[0];
        assert_eq!(ch.name, "First");
        assert_eq!(ch.languages, vec!["en", "es"]);
        assert_eq!(ch.genres, vec![Genre::News, Genre::Sports]);
        assert_eq!(ch.stream_url, "http://EXAMPLE.com/live#a");
    }

    #[test]
    fn same_name_different_streams_stay_separate() {
        let p =
            parse("#EXTINF:-1,News\nhttp://example.com/a\n#EXTINF:-1,News\nhttp://example.com/b\n")
                .unwrap();
        assert_eq!(p.channels.len(), 2);
        assert_eq!(p.duplicates_combined, 0);
    }

    #[test]
    fn counts_replaced_characters() {
        let mut bytes = b"#EXTINF:-1,Caf".to_vec();
        bytes.extend_from_slice(&[0xE9, 0xFF]); // Latin-1 é + invalid byte
        bytes.extend_from_slice(b" TV\nhttp://example.com/a\n");
        let p = parse_catalog(&bytes).unwrap();
        assert!(p.replaced_characters >= 1);
        assert!(p.channels[0].original_name.contains('\u{FFFD}'));
    }

    #[test]
    fn caps_skipped_details_at_200() {
        let mut text = String::from("#EXTM3U\n#EXTINF:-1,Ok\nhttp://example.com/ok\n");
        for i in 0..250 {
            text.push_str(&format!("#EXTINF:-1,Bad {i}\nftp://example.com/{i}\n"));
        }
        let p = parse(&text).unwrap();
        assert_eq!(skipped(&p, SkipReason::UnsupportedScheme), 250);
        assert_eq!(p.skipped_entries.len(), 200);
        assert!(p.skipped_entries_truncated);
    }

    #[test]
    fn name_falls_back_to_tvg_name_then_host() {
        let p = parse("#EXTINF:-1 tvg-name=\"From Attr\",\nhttp://a.example.com/x\n#EXTINF:-1,   \nhttp://b.example.com/x\nhttp://c.example.com/x\n").unwrap();
        let names: Vec<&str> = p.channels.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["From Attr", "b.example.com", "c.example.com"]);
    }

    #[test]
    fn normalizes_metadata() {
        let p = parse("#EXTINF:-1 tvg-id=\"cnn.us\" tvg-logo=\"logo.png\" tvg-country=\"us\" tvg-language=\"English;spa\" group-title=\"News;Sports\",  US| CNN HD  [Geo-blocked]\nhttps://example.com/cnn\n").unwrap();
        let ch = &p.channels[0];
        assert_eq!(ch.name, "CNN");
        assert_eq!(ch.original_name, "  US| CNN HD  [Geo-blocked]");
        assert_eq!(ch.quality.as_deref(), Some("HD"));
        assert_eq!(ch.notes, vec!["Geo-blocked"]);
        assert_eq!(ch.country_code.as_deref(), Some("US"));
        assert_eq!(ch.country_name.as_deref(), Some("United States"));
        assert_eq!(ch.languages, vec!["en", "es"]);
        assert_eq!(ch.genres, vec![Genre::News, Genre::Sports]);
        assert_eq!(ch.logo_url, None);
        assert_eq!(ch.epg_id.as_deref(), Some("cnn.us"));
    }

    #[test]
    fn read_catalog_file_returns_name_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("news.m3u");
        std::fs::write(&path, b"http://example.com/a\n").unwrap();
        let (bytes, name) = read_catalog_file(&path).unwrap();
        assert_eq!(name, "news.m3u");
        assert_eq!(bytes, b"http://example.com/a\n");
        assert_eq!(
            read_catalog_file(&dir.path().join("missing.m3u")),
            Err(ImportRejectReason::ReadFailed)
        );
    }
}

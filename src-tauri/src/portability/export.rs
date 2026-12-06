//! Building the version 1 document and suggesting file names (specs/006 research.md R8, R11).
//!
//! Only what the contract lists goes in: no playlist ID, health, check times, scan data,
//! history or settings (spec FR-019).

use crate::db::playlists::{ExportPlaylist, StoredEntry};

use super::file::{EXTENSION, FilePlaylist, PlaylistFile};

/// Longest suggested file name stem, in characters.
pub const FILE_STEM_MAX: usize = 120;

/// `app` of exported files.
pub fn app_label() -> String {
    format!("StreamShelf {}", env!("CARGO_PKG_VERSION"))
}

fn stored_list(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
}

fn channel(entry: &StoredEntry) -> super::file::FileChannel {
    super::file::FileChannel {
        name: Some(entry.name.clone()),
        stream_url: Some(entry.stream_url.clone()),
        logo_url: entry.logo_url.clone(),
        country_code: entry.country_code.clone(),
        languages: stored_list(&entry.languages),
        genres: stored_list(&entry.genres),
        source_name: entry.source_name.clone(),
        channel_id: entry.channel_id.clone(),
    }
}

/// The document for `playlists` (each with its entries in position order).
pub fn document(playlists: &[ExportPlaylist], exported_at: &str) -> PlaylistFile {
    PlaylistFile::new(
        exported_at.to_owned(),
        app_label(),
        playlists
            .iter()
            .map(|p| FilePlaylist {
                name: p.summary.name.clone(),
                description: p.summary.description.clone(),
                created_at: Some(p.summary.created_at.clone()),
                updated_at: Some(p.summary.updated_at.clone()),
                channels: p.entries.iter().map(channel).collect(),
            })
            .collect(),
    )
}

/// `stem` made safe as a file name on every desktop system: `<>:"/\|?*` and control
/// characters become `_`, trailing dots and spaces go, and it is cut to 120 characters.
pub fn safe_stem(stem: &str) -> String {
    let replaced: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let (cut, _) = super::cut(replaced.trim(), FILE_STEM_MAX);
    let stem = cut.trim_end_matches(['.', ' ']).to_owned();
    if stem.is_empty() {
        "Playlist".to_owned()
    } else {
        stem
    }
}

/// Suggested name of a JSON export: the playlist's name for one, else
/// `StreamShelf playlists <date>`.
pub fn json_file_name(playlists: &[ExportPlaylist], all: bool, date: &str) -> String {
    let stem = match playlists {
        [one] if !all => safe_stem(&one.summary.name),
        _ => safe_stem(&format!("StreamShelf playlists {date}")),
    };
    format!("{stem}.{EXTENSION}")
}

/// Suggested name of an M3U export.
pub fn m3u_file_name(name: &str) -> String {
    format!("{}.m3u", safe_stem(name))
}

/// `name` with the export's extension when the user typed none that fits.
pub fn with_extension(file_name: &str, m3u: bool) -> String {
    let lower = file_name.to_lowercase();
    if m3u {
        if lower.ends_with(".m3u") || lower.ends_with(".m3u8") {
            return file_name.to_owned();
        }
        format!("{file_name}.m3u")
    } else {
        if lower.ends_with(".json") {
            return file_name.to_owned();
        }
        format!("{file_name}.{EXTENSION}")
    }
}

// 006 T042.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::playlist::PlaylistSummary;

    fn summary(name: &str) -> PlaylistSummary {
        PlaylistSummary {
            id: "pl_0123456789abcdef0123456789abcdef".to_owned(),
            name: name.to_owned(),
            description: "Early shows".to_owned(),
            entry_count: 2,
            created_at: "2026-12-01T08:00:00.000Z".to_owned(),
            updated_at: "2026-12-06T07:30:00.000Z".to_owned(),
        }
    }

    fn entry(position: u32, name: &str) -> StoredEntry {
        StoredEntry {
            playlist_id: "pl_0123456789abcdef0123456789abcdef".to_owned(),
            stream_key: format!("https://example.org/{position}"),
            entry_id: format!("pe_{position}"),
            position,
            name: name.to_owned(),
            stream_url: format!("https://example.org/{position}"),
            logo_url: Some("https://example.org/logo.png".to_owned()),
            country_code: Some("GB".to_owned()),
            languages: r#"["en","cy"]"#.to_owned(),
            genres: r#"["news"]"#.to_owned(),
            source_name: Some("Catalog".to_owned()),
            channel_id: (position == 0).then(|| "ch_0123456789abcdef0123456789abcdef".to_owned()),
            added_at: "2026-12-02T08:00:00.000Z".to_owned(),
        }
    }

    fn morning() -> ExportPlaylist {
        ExportPlaylist {
            summary: summary("Morning News"),
            entries: vec![entry(0, "First"), entry(1, "Second")],
        }
    }

    #[test]
    fn builds_playlists_and_entries_in_order() {
        let doc = document(&[morning()], "2026-12-06T12:00:00.000Z");
        assert_eq!(doc.format, "streamshelf-playlists");
        assert_eq!(doc.version, 1);
        assert_eq!(doc.exported_at.as_deref(), Some("2026-12-06T12:00:00.000Z"));
        assert!(doc.app.as_deref().unwrap().starts_with("StreamShelf "));
        let p = &doc.playlists[0];
        assert_eq!(p.name, "Morning News");
        assert_eq!(p.description, "Early shows");
        assert_eq!(p.created_at.as_deref(), Some("2026-12-01T08:00:00.000Z"));
        assert_eq!(p.updated_at.as_deref(), Some("2026-12-06T07:30:00.000Z"));
        let names: Vec<_> = p.channels.iter().map(|c| c.name.as_deref()).collect();
        assert_eq!(names, [Some("First"), Some("Second")]);
        let c = &p.channels[0];
        assert_eq!(c.stream_url.as_deref(), Some("https://example.org/0"));
        assert_eq!(c.logo_url.as_deref(), Some("https://example.org/logo.png"));
        assert_eq!(c.country_code.as_deref(), Some("GB"));
        assert_eq!(c.languages, ["en", "cy"]);
        assert_eq!(c.genres, ["news"]);
        assert_eq!(c.source_name.as_deref(), Some("Catalog"));
        assert_eq!(
            c.channel_id.as_deref(),
            Some("ch_0123456789abcdef0123456789abcdef")
        );
        assert_eq!(p.channels[1].channel_id, None);
    }

    #[test]
    fn has_no_playlist_id_health_or_settings() {
        let json = document(&[morning()], "2026-12-06T12:00:00.000Z").to_json();
        for word in [
            "pl_0123",
            "\"id\"",
            "health",
            "lastChecked",
            "entryId",
            "pe_",
            "position",
            "addedAt",
            "streamKey",
            "settings",
        ] {
            assert!(!json.contains(word), "{word} must not be exported");
        }
    }

    #[test]
    fn file_names_are_safe_and_short() {
        assert_eq!(
            safe_stem("News: <Live>/\"Now\"|?*"),
            "News_ _Live___Now____"
        );
        assert_eq!(safe_stem("Tab\there\u{7}"), "Tab_here_");
        assert_eq!(safe_stem("Trailing dots... "), "Trailing dots");
        assert_eq!(safe_stem(" ?? ").len(), 2);
        assert_eq!(safe_stem("..."), "Playlist");
        let long = "é".repeat(300);
        assert_eq!(safe_stem(&long).chars().count(), 120);
        assert_eq!(
            json_file_name(&[morning()], false, "2026-12-06"),
            "Morning News.streamshelf.json"
        );
        assert_eq!(
            json_file_name(&[morning()], true, "2026-12-06"),
            "StreamShelf playlists 2026-12-06.streamshelf.json"
        );
        assert_eq!(m3u_file_name("A/B"), "A_B.m3u");
    }

    #[test]
    fn adds_an_extension_when_missing() {
        assert_eq!(with_extension("list", false), "list.streamshelf.json");
        assert_eq!(with_extension("list.JSON", false), "list.JSON");
        assert_eq!(with_extension("list", true), "list.m3u");
        assert_eq!(with_extension("list.m3u8", true), "list.m3u8");
    }
}

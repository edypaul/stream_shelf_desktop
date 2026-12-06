//! M3U export of one playlist (specs/006 contracts/playlist-file.md "M3U export", spec FR-020).
//!
//! One `#EXTINF` and address pair per entry, in order. The Phase 2 importer reads the output
//! back with the same stream keys, so adding it as a source reconnects every entry.

use crate::db::playlists::StoredEntry;
use crate::discovery::stream_url::validate_stream_url;
use crate::models::channel::Genre;

/// The M3U text and how many entries were written or left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M3uExport {
    pub text: String,
    pub written: u32,
    /// Entries whose saved address no longer passes `validate_stream_url`.
    pub left_out: u32,
}

/// An attribute value: one line, without quotes or commas.
fn attr_value(text: &str) -> String {
    let cleaned: String = text.chars().filter(|c| *c != '"' && *c != ',').collect();
    super::clean_line(&cleaned)
}

/// A JSON array of strings as stored in `playlist_entries`; damaged text reads as empty.
fn stored_list(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
}

fn push_attr(line: &mut String, key: &str, value: &str) {
    let value = attr_value(value);
    if !value.is_empty() {
        line.push_str(&format!(" {key}=\"{value}\""));
    }
}

/// The M3U text for `entries` (in position order).
pub fn m3u(entries: &[StoredEntry]) -> M3uExport {
    let mut text = String::from("#EXTM3U\n");
    let mut written = 0;
    let mut left_out = 0;
    for entry in entries {
        let address = match validate_stream_url(&entry.stream_url) {
            Ok(valid) if !valid.original.chars().any(char::is_control) => valid.original,
            _ => {
                left_out += 1;
                continue;
            }
        };
        let mut line = String::from("#EXTINF:-1");
        if let Some(logo) = &entry.logo_url {
            push_attr(&mut line, "tvg-logo", logo);
        }
        if let Some(country) = &entry.country_code {
            push_attr(&mut line, "tvg-country", country);
        }
        push_attr(
            &mut line,
            "tvg-language",
            &stored_list(&entry.languages).join(";"),
        );
        let genres: Vec<&str> = stored_list(&entry.genres)
            .iter()
            .filter_map(|g| Genre::parse(g))
            .map(Genre::label)
            .collect();
        push_attr(&mut line, "group-title", &genres.join(";"));
        let name: String = super::clean_line(&entry.name)
            .chars()
            .filter(|c| *c != '"')
            .collect();
        line.push(',');
        line.push_str(name.trim());
        text.push_str(&line);
        text.push('\n');
        text.push_str(&address);
        text.push('\n');
        written += 1;
    }
    M3uExport {
        text,
        written,
        left_out,
    }
}

// 006 T043.
#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, url: &str) -> StoredEntry {
        StoredEntry {
            playlist_id: "pl_1".to_owned(),
            stream_key: url.to_owned(),
            entry_id: "pe_1".to_owned(),
            position: 0,
            name: name.to_owned(),
            stream_url: url.to_owned(),
            logo_url: None,
            country_code: None,
            languages: "[]".to_owned(),
            genres: "[]".to_owned(),
            source_name: None,
            channel_id: None,
            added_at: "2026-12-06T12:00:00.000Z".to_owned(),
        }
    }

    #[test]
    fn writes_the_header_and_one_pair_per_entry() {
        let mut news = entry("Example News", "https://example.org/live.m3u8");
        news.logo_url = Some("https://example.org/logo.png".to_owned());
        news.country_code = Some("GB".to_owned());
        news.languages = r#"["en"]"#.to_owned();
        news.genres = r#"["news"]"#.to_owned();
        let bare = entry("Bare", "http://example.org/bare");
        let out = m3u(&[news, bare]);
        assert_eq!(
            out.text,
            "#EXTM3U\n\
             #EXTINF:-1 tvg-logo=\"https://example.org/logo.png\" tvg-country=\"GB\" tvg-language=\"en\" group-title=\"News\",Example News\n\
             https://example.org/live.m3u8\n\
             #EXTINF:-1,Bare\n\
             http://example.org/bare\n"
        );
        assert_eq!((out.written, out.left_out), (2, 0));
    }

    #[test]
    fn strips_quotes_commas_and_line_breaks() {
        let mut e = entry("Say \"Hi\",\nthere", "https://example.org/a");
        e.logo_url = Some("https://example.org/l\".png".to_owned());
        e.genres = r#"["news","sports"]"#.to_owned();
        e.languages = r#"["en","es"]"#.to_owned();
        let out = m3u(&[e]);
        let line = out.text.lines().nth(1).unwrap();
        assert_eq!(
            line,
            "#EXTINF:-1 tvg-logo=\"https://example.org/l.png\" tvg-language=\"en;es\" group-title=\"News;Sports\",Say Hi, there"
        );
        assert_eq!(out.text.lines().count(), 3);
    }

    #[test]
    fn genres_use_display_names_and_unknown_ones_are_dropped() {
        let mut e = entry("A", "https://example.org/a");
        e.genres = r#"["documentary","bogus","kids"]"#.to_owned();
        let out = m3u(&[e]);
        assert!(out.text.contains("group-title=\"Documentary;Kids\""));
    }

    #[test]
    fn invalid_addresses_are_left_out_and_counted() {
        let entries = [
            entry("Good", "https://example.org/good"),
            entry("Ftp", "ftp://example.org/x"),
            entry("Creds", "https://user:pw@example.org/x"),
            entry("Junk", "not a url"),
        ];
        let out = m3u(&entries);
        assert_eq!((out.written, out.left_out), (1, 3));
        assert_eq!(
            out.text,
            "#EXTM3U\n#EXTINF:-1,Good\nhttps://example.org/good\n"
        );
    }

    #[test]
    fn an_empty_playlist_is_just_the_header() {
        assert_eq!(m3u(&[]).text, "#EXTM3U\n");
    }
}

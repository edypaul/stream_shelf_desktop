//! The portable playlist file and the M3U export (specs/006 research.md R8, R9, R11). Reading,
//! checking and writing live here; dialogs are opened by `commands::portability`. No Tauri
//! types here (constitution Principle V).
//!
//! The shared limits and text-cleaning helpers are used by `db::playlists` too, so a name typed
//! in the app and a name read from a file follow the same rules (data-model.md `Playlist.name`).

use sha2::{Digest, Sha256};

use crate::discovery::identity::hex;

pub mod export;
pub mod file;
pub mod import;
pub mod m3u_export;
pub mod write;

/// Most playlists (spec FR-010).
pub const MAX_PLAYLISTS: usize = 500;
/// Most entries in one playlist (spec FR-010).
pub const MAX_ENTRIES: usize = 5_000;
/// data-model.md `Playlist.name`, in characters.
pub const NAME_MAX: usize = 100;
/// data-model.md `Playlist.description`, in characters.
pub const DESCRIPTION_MAX: usize = 500;
/// data-model.md `PlaylistEntry.name`, in characters.
pub const CHANNEL_NAME_MAX: usize = 200;
/// data-model.md `PlaylistEntry.sourceName`, in characters.
pub const SOURCE_NAME_MAX: usize = 100;
/// Largest playlist file read (spec FR-023).
pub const FILE_MAX_BYTES: u64 = 10 * 1024 * 1024;

/// data-model.md `PlaylistEntry.entryId`: `pe_` + the first 32 hex characters of
/// SHA-256(stream key) (research.md R2).
pub fn entry_id(stream_key: &str) -> String {
    format!("pe_{}", &hex(&Sha256::digest(stream_key.as_bytes()))[..32])
}

/// One line of text: tabs and line breaks become spaces, other control characters are
/// removed, and the ends are trimmed.
pub fn clean_line(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\t' | '\n' | '\r' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Multi-line text: line breaks are kept (`\r\n` and `\r` become `\n`), tabs become spaces,
/// other control characters are removed, and the ends are trimmed.
pub fn clean_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter_map(|c| match c {
            '\n' => Some('\n'),
            '\t' | '\r' => Some(if c == '\t' { ' ' } else { '\n' }),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// `text` cut to at most `max` characters (not bytes), with trailing spaces removed after a
/// cut; the flag says whether it was cut.
pub fn cut(text: &str, max: usize) -> (String, bool) {
    match text.char_indices().nth(max) {
        None => (text.to_owned(), false),
        Some((at, _)) => (text[..at].trim_end().to_owned(), true),
    }
}

/// data-model.md `Playlist.nameKey`: the cleaned name lower-cased with Unicode rules
/// (research.md R10).
pub fn name_key(name: &str) -> String {
    clean_line(name).to_lowercase()
}

// 006 T005.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_id_is_pe_and_32_hex_of_the_stream_key() {
        let id = entry_id("https://example.com/live.m3u8");
        assert_eq!(id.len(), 35);
        assert!(id.starts_with("pe_"));
        assert!(
            id[3..]
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_eq!(
            id,
            entry_id("https://example.com/live.m3u8"),
            "deterministic"
        );
        assert_ne!(id, entry_id("https://example.com/other.m3u8"));
        // SHA-256("abc") starts with ba7816bf8f01cfea414140de5dae2223.
        assert_eq!(entry_id("abc"), "pe_ba7816bf8f01cfea414140de5dae2223");
    }

    #[test]
    fn clean_line_removes_controls_and_trims() {
        assert_eq!(clean_line("  Morning\tNews\r\n "), "Morning News");
        assert_eq!(clean_line("A\u{0}B\u{7}C\u{1b}[31m"), "ABC[31m");
        assert_eq!(
            clean_line("\u{202e}evil"),
            "\u{202e}evil",
            "format chars are not controls"
        );
        assert_eq!(clean_line(" \n\t "), "");
    }

    #[test]
    fn clean_text_keeps_line_breaks() {
        assert_eq!(
            clean_text(" One\r\nTwo\rThree\n\tFour\u{0} "),
            "One\nTwo\nThree\n Four"
        );
        assert_eq!(clean_text("\n\nText\n\n"), "Text");
    }

    #[test]
    fn cut_counts_characters_not_bytes() {
        assert_eq!(cut("abc", 3), ("abc".to_owned(), false));
        assert_eq!(cut("abcd", 3), ("abc".to_owned(), true));
        assert_eq!(cut("ééééé", 3), ("ééé".to_owned(), true));
        assert_eq!(
            cut("ab cd", 3),
            ("ab".to_owned(), true),
            "no trailing space after a cut"
        );
        assert_eq!(cut("", 0), (String::new(), false));
    }

    #[test]
    fn name_key_lower_cases_with_unicode_rules() {
        assert_eq!(name_key("ÉCOLE"), name_key("école"));
        assert_eq!(name_key("  Morning NEWS "), "morning news");
        assert_eq!(name_key("ΣΟΦΙΑ"), "σοφια");
        assert_ne!(name_key("News"), name_key("New s"));
    }
}

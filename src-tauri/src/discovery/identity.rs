//! Stable identifiers (research.md R5; data-model.md `Channel.id`, `Channel.metaHash`).

use sha2::{Digest, Sha256};

use super::NewChannel;

/// Lower-case hexadecimal of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[usize::from(b >> 4)] as char);
        out.push(DIGITS[usize::from(b & 0x0f)] as char);
    }
    out
}

/// `ch_` + first 32 hex characters of SHA-256(`source_id` + "\n" + `stream_key`).
pub fn channel_id(source_id: &str, stream_key: &str) -> String {
    let digest = Sha256::digest(format!("{source_id}\n{stream_key}").as_bytes());
    format!("ch_{}", &hex(&digest)[..32])
}

/// SHA-256 over the canonical metadata tuple. Equal hashes mean "unchanged" on update.
pub fn meta_hash(ch: &NewChannel) -> String {
    let mut languages = ch.languages.clone();
    languages.sort();
    let mut genres: Vec<&str> = ch.genres.iter().map(|g| g.as_str()).collect();
    genres.sort_unstable();
    let fields: [&str; 11] = [
        &ch.name,
        &ch.original_name,
        &ch.stream_url,
        ch.logo_url.as_deref().unwrap_or(""),
        ch.country_code.as_deref().unwrap_or(""),
        ch.group_title.as_deref().unwrap_or(""),
        ch.epg_id.as_deref().unwrap_or(""),
        ch.quality.as_deref().unwrap_or(""),
        &ch.notes.join("\u{1e}"),
        &languages.join("\u{1e}"),
        &genres.join("\u{1e}"),
    ];
    // Unit separator between fields so ("ab","c") and ("a","bc") differ.
    hex(&Sha256::digest(fields.join("\u{1f}").as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::channel::Genre;

    fn sample() -> NewChannel {
        NewChannel {
            line: 2,
            stream_key: "https://example.com/a".into(),
            stream_url: "https://example.com/a".into(),
            name: "A".into(),
            original_name: "A HD".into(),
            logo_url: None,
            country_code: Some("US".into()),
            country_name: Some("United States".into()),
            group_title: Some("News".into()),
            epg_id: None,
            quality: Some("HD".into()),
            notes: vec![],
            languages: vec!["en".into(), "es".into()],
            genres: vec![Genre::News],
        }
    }

    #[test]
    fn channel_id_is_deterministic_and_well_formed() {
        let id = channel_id("src_1", "https://example.com/a");
        assert_eq!(id, channel_id("src_1", "https://example.com/a"));
        assert_eq!(id.len(), 3 + 32);
        assert!(id.starts_with("ch_"));
        assert!(
            id[3..]
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
    }

    #[test]
    fn same_stream_in_another_source_gets_another_id() {
        assert_ne!(
            channel_id("src_1", "https://example.com/a"),
            channel_id("src_2", "https://example.com/a")
        );
    }

    #[test]
    fn meta_hash_ignores_language_order_but_sees_changes() {
        let a = sample();
        let mut b = sample();
        b.languages.reverse();
        assert_eq!(meta_hash(&a), meta_hash(&b));
        b.name = "B".into();
        assert_ne!(meta_hash(&a), meta_hash(&b));
        let mut c = sample();
        c.genres.push(Genre::Sports);
        assert_ne!(meta_hash(&a), meta_hash(&c));
    }
}

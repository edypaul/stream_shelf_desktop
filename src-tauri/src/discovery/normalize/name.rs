//! Deterministic channel-name cleaning (FR-011, research.md R6; data-model.md
//! `Channel.name`, `Channel.quality`, `Channel.notes`).

use std::sync::LazyLock;

use regex::{Captures, Regex};
use unicode_normalization::UnicodeNormalization;

use super::{country, language};

/// Result of cleaning one name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanName {
    pub name: String,
    pub quality: Option<String>,
    pub notes: Vec<String>,
}

/// Bracketed group `[...]` or `(...)` without nested brackets.
static BRACKET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\[(]([^\[\]()]*)[\])]").expect("valid regex"));

/// Leading tag: `|XX|`, `XX|`, `XX:` or `[XX]` (2–3 letters).
static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:\|([A-Za-z]{2,3})\||([A-Za-z]{2,3})\s*\||([A-Za-z]{2,3}):|\[([A-Za-z]{2,3})\])\s*",
    )
    .expect("valid regex")
});

/// Trailing `(XX)` or `[XX]`.
static SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*[\[(]([A-Za-z]{2,3})[\])]$").expect("valid regex"));

const SEPARATORS: &str = "|-_:•·*~=";

fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{FEFF}'
    )
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Steps 1–2: NFC, tabs to spaces, drop control and invisible characters, collapse spaces.
pub fn base_name(raw: &str) -> String {
    let cleaned: String = raw
        .nfc()
        .filter_map(|c| match c {
            '\t' => Some(' '),
            c if c.is_control() || is_invisible(c) => None,
            c => Some(c),
        })
        .collect();
    collapse(&cleaned)
}

/// Canonical quality label and rank (higher is better).
fn quality_of(token: &str) -> Option<(&'static str, u8)> {
    Some(match token.trim().to_ascii_lowercase().as_str() {
        "sd" => ("SD", 1),
        "480p" => ("480p", 1),
        "576p" => ("576p", 1),
        "hd" => ("HD", 2),
        "720p" => ("720p", 2),
        "fhd" => ("FHD", 3),
        "1080p" => ("1080p", 3),
        "uhd" => ("UHD", 4),
        "4k" => ("4K", 4),
        "2160p" => ("2160p", 4),
        _ => return None,
    })
}

fn note_of(content: &str) -> Option<&'static str> {
    match collapse(&content.to_lowercase().replace('-', " ")).as_str() {
        "geo blocked" => Some("Geo-blocked"),
        "not 24/7" => Some("Not 24/7"),
        _ => None,
    }
}

fn tag_matches(tag: &str, country: Option<&str>, languages: &[String]) -> bool {
    let is_country = country
        .zip(country::lookup_code(tag))
        .is_some_and(|(want, found)| want == found.code);
    is_country || language::matches_any(tag, languages)
}

/// Clean `raw` for display. `country` is the entry's ISO code and `languages` its stored
/// language codes; country or language labels are only removed when they match these.
pub fn clean_name(raw: &str, country: Option<&str>, languages: &[String]) -> CleanName {
    let base = base_name(raw);
    let mut best: Option<(&'static str, u8)> = None;
    let mut consider = |q: (&'static str, u8)| {
        if best.is_none_or(|b| q.1 > b.1) {
            best = Some(q);
        }
    };
    let mut notes: Vec<String> = Vec::new();

    // 3. Bracketed notes and quality labels.
    let without_brackets = BRACKET.replace_all(&base, |caps: &Captures| {
        let content = &caps[1];
        if let Some(note) = note_of(content) {
            if !notes.iter().any(|n| n == note) {
                notes.push(note.to_owned());
            }
            String::new()
        } else if let Some(q) = quality_of(content) {
            consider(q);
            String::new()
        } else {
            caps[0].to_owned()
        }
    });
    let mut s = collapse(&without_brackets);

    // 4. Leading country/language tag, only when it matches the metadata.
    if let Some(caps) = PREFIX.captures(&s)
        && let Some(tag) = (1..=4).find_map(|i| caps.get(i))
        && tag_matches(tag.as_str(), country, languages)
    {
        s = s[caps.get(0).map_or(0, |m| m.end())..].to_owned();
    }

    // 5. Trailing (XX) / [XX], same condition.
    if let Some(caps) = SUFFIX.captures(&s)
        && tag_matches(&caps[1], country, languages)
    {
        s.truncate(caps.get(0).map_or(s.len(), |m| m.start()));
    }

    // 6. Standalone quality words, never the first word ("HD Plus" stays).
    let words: Vec<&str> = s.split(' ').filter(|w| !w.is_empty()).collect();
    let mut kept: Vec<&str> = Vec::with_capacity(words.len());
    for (i, word) in words.iter().enumerate() {
        match quality_of(word) {
            Some(q) if i > 0 => consider(q),
            _ => kept.push(word),
        }
    }

    // 7. Leading/trailing separators.
    let trimmed = kept
        .join(" ")
        .trim_matches(|c: char| c.is_whitespace() || SEPARATORS.contains(c))
        .to_owned();
    let name = collapse(&trimmed);

    // 8. Fall back to the original when nothing meaningful is left.
    if name.is_empty() || !name.chars().any(char::is_alphabetic) {
        return CleanName {
            name: base,
            quality: None,
            notes: Vec::new(),
        };
    }
    CleanName {
        name,
        quality: best.map(|(label, _)| label.to_owned()),
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASES: &str = include_str!("../../../tests/fixtures/name_cases.tsv");

    fn langs(s: &str) -> Vec<String> {
        s.split(',')
            .filter(|x| !x.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// Reads one TSV cell; `\t` and `\u{...}`-style escapes are not needed, but `␣` marks a
    /// leading/trailing space so the file stays readable.
    fn cell(s: &str) -> String {
        s.replace('␣', " ")
            .replace("<ZWSP>", "\u{200B}")
            .replace("<TAB>", "\t")
    }

    /// T032 / SC-004: every reference case matches.
    #[test]
    fn reference_name_cases() {
        let mut count = 0;
        let mut failures = Vec::new();
        for (i, line) in CASES.lines().enumerate() {
            if i == 0 || line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            assert_eq!(cols.len(), 6, "line {}: expected 6 columns", i + 1);
            let raw = cell(cols[0]);
            let country = (!cols[1].is_empty()).then_some(cols[1]);
            let got = clean_name(&raw, country, &langs(cols[2]));
            let want_quality = (!cols[4].is_empty()).then(|| cols[4].to_owned());
            let want_notes = langs(cols[5]);
            if got.name != cell(cols[3]) || got.quality != want_quality || got.notes != want_notes {
                failures.push(format!("line {}: {raw:?} -> {got:?}", i + 1));
            }
            count += 1;
        }
        assert!(count >= 50, "need at least 50 cases, found {count}");
        assert!(failures.is_empty(), "mismatches:\n{}", failures.join("\n"));
    }

    #[test]
    fn deterministic_and_never_empty() {
        for raw in ["  US| CNN HD  [Geo-blocked]", "HD", "|||", "  ", "4K"] {
            let a = clean_name(raw, Some("US"), &[]);
            assert_eq!(a, clean_name(raw, Some("US"), &[]));
            if !base_name(raw).is_empty() {
                assert!(!a.name.is_empty(), "{raw:?}");
            }
        }
    }
}

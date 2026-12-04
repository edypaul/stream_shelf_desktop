//! Language lookup (research.md R7; data-model.md `channel_languages.language`).

use super::data::languages::LANGUAGES;

type Row = (&'static str, &'static str, &'static str, &'static str);

/// The stored code: ISO 639-1, or ISO 639-2/T when there is no 639-1 code.
fn stored_code(row: &Row) -> &'static str {
    if row.0.is_empty() { row.1 } else { row.0 }
}

fn find(raw: &str) -> Option<&'static Row> {
    let needle = raw.trim();
    if needle.is_empty() {
        return None;
    }
    LANGUAGES.iter().find(|row| {
        let (a, t, b, name) = **row;
        (!a.is_empty() && a.eq_ignore_ascii_case(needle))
            || t.eq_ignore_ascii_case(needle)
            || b.eq_ignore_ascii_case(needle)
            || name.to_lowercase() == needle.to_lowercase()
    })
}

/// Normalize a single code or English name to the stored code.
pub fn lookup(raw: &str) -> Option<&'static str> {
    find(raw).map(stored_code)
}

/// English name for a stored code.
pub fn name_of(code: &str) -> Option<&'static str> {
    LANGUAGES
        .iter()
        .find(|row| stored_code(row) == code)
        .map(|row| row.3)
}

/// All valid languages in a `tvg-language` value split on `;` and `,`, deduplicated in
/// order. Unknown values are dropped (FR-014).
pub fn parse(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for code in raw.split([';', ',']).filter_map(lookup) {
        if !out.iter().any(|c| c == code) {
            out.push(code.to_owned());
        }
    }
    out
}

/// True if `tag` names one of `codes` by any of its codes or its name.
pub fn matches_any(tag: &str, codes: &[String]) -> bool {
    lookup(tag).is_some_and(|code| codes.iter().any(|c| c == code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn table_is_well_formed_without_duplicates() {
        let mut codes = HashSet::new();
        let mut names = HashSet::new();
        for row @ (a, t, b, name) in LANGUAGES {
            assert!(a.is_empty() || (a.len() == 2 && a.chars().all(|c| c.is_ascii_lowercase())));
            assert!(
                t.len() == 3 && t.chars().all(|c| c.is_ascii_lowercase()),
                "{t}"
            );
            assert!(
                b.len() == 3 && b.chars().all(|c| c.is_ascii_lowercase()),
                "{b}"
            );
            assert!(codes.insert(stored_code(row)), "duplicate {a}/{t}");
            assert!(names.insert(name.to_lowercase()), "duplicate name {name}");
        }
        assert!(LANGUAGES.len() > 180);
    }

    #[test]
    fn lookups_by_any_code_or_name() {
        assert_eq!(lookup("en"), Some("en"));
        assert_eq!(lookup("SPA"), Some("es"));
        assert_eq!(lookup("fre"), Some("fr"));
        assert_eq!(lookup("fra"), Some("fr"));
        assert_eq!(lookup("French"), Some("fr"));
        assert_eq!(lookup("yue"), Some("yue"));
        assert_eq!(lookup("klingon"), None);
        assert_eq!(name_of("es"), Some("Spanish"));
    }

    #[test]
    fn parses_lists_in_order_without_duplicates() {
        assert_eq!(parse("English;spa"), vec!["en", "es"]);
        assert_eq!(parse("en, eng ,English;xx"), vec!["en"]);
        assert!(parse("").is_empty());
        assert!(matches_any("ENG", &["en".to_owned()]));
        assert!(!matches_any("US", &["en".to_owned()]));
    }
}

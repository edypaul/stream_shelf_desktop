//! Country lookup (research.md R7; data-model.md `Channel.countryCode`, `Channel.countryName`).

use super::data::countries::COUNTRIES;

/// A known ISO 3166-1 alpha-2 country.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Country {
    pub code: &'static str,
    pub name: &'static str,
}

/// Look up one code, case-insensitively. `UK` is accepted as an alias of `GB`.
pub fn lookup_code(raw: &str) -> Option<Country> {
    let upper = raw.trim().to_ascii_uppercase();
    let code = if upper == "UK" { "GB" } else { upper.as_str() };
    COUNTRIES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|&(code, name)| Country { code, name })
}

/// First valid country in a `tvg-country` value split on `;` and `,` (FR-013).
pub fn parse(raw: &str) -> Option<Country> {
    raw.split([';', ',']).find_map(lookup_code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn table_is_complete_and_well_formed() {
        assert_eq!(COUNTRIES.len(), 249);
        let mut seen = HashSet::new();
        for (code, name) in COUNTRIES {
            assert!(
                code.len() == 2 && code.chars().all(|c| c.is_ascii_uppercase()),
                "{code}"
            );
            assert!(!name.is_empty());
            assert!(seen.insert(*code), "duplicate {code}");
        }
    }

    #[test]
    fn lookups() {
        assert_eq!(parse("us").unwrap().name, "United States");
        assert_eq!(parse("UK").unwrap().code, "GB");
        assert_eq!(parse("XX"), None);
        assert_eq!(parse("int"), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("XX; fr ,de").unwrap().code, "FR");
    }
}

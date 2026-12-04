//! Search folding (research.md R2): lower-case, accents and compatibility forms removed,
//! whitespace collapsed. Builds each channel's stored `search_text` and `sort_name`.
//! No Tauri and no database types here (constitution Principle V).

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Fold text for matching and sorting: Unicode NFKD, combining marks removed, lower case,
/// runs of whitespace collapsed to one space, no leading or trailing space. Scripts without
/// case (Arabic, Japanese) keep their letters.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.nfkd() {
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        for lower in c.to_lowercase() {
            if is_combining_mark(lower) {
                continue;
            }
            if space {
                out.push(' ');
                space = false;
            }
            out.push(lower);
        }
    }
    out
}

/// The text a channel is searched by (data-model.md `Channel.searchText`): its clean name,
/// original name, country name, English language names and genre labels, folded.
pub fn search_text(
    name: &str,
    original_name: &str,
    country_name: Option<&str>,
    language_names: &[&str],
    genre_labels: &[&str],
) -> String {
    let mut parts: Vec<&str> = vec![name];
    if original_name != name {
        parts.push(original_name);
    }
    parts.extend(country_name);
    parts.extend_from_slice(language_names);
    parts.extend_from_slice(genre_labels);
    fold(&parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_case_and_accents() {
        assert_eq!(fold("Telefé"), "telefe");
        assert_eq!(fold("SÃO PAULO Notícias"), "sao paulo noticias");
        assert_eq!(fold("Österreich"), "osterreich");
        assert_eq!(fold("Canal Città"), "canal citta");
    }

    #[test]
    fn folds_compatibility_forms() {
        assert_eq!(fold("ＴＶ１"), "tv1"); // full-width letters and digits
        assert_eq!(fold("ﬁlm"), "film"); // ligature
        assert_eq!(fold("Channel²"), "channel2");
    }

    #[test]
    fn keeps_other_scripts() {
        assert_eq!(fold("Россия 24"), "россия 24");
        assert_eq!(fold("РОССИЯ"), "россия");
        assert_eq!(fold("الجزيرة"), "الجزيرة");
        // Arabic vowel marks are combining marks and are ignored, like accents.
        assert_eq!(fold("الْجَزِيرَة"), "الجزيرة");
        assert_eq!(fold("アニメ チャンネル"), "アニメ チャンネル");
    }

    #[test]
    fn collapses_whitespace() {
        assert_eq!(fold("  France \t 24\n"), "france 24");
        assert_eq!(fold("a\u{00A0}b"), "a b"); // no-break space
        assert_eq!(fold(""), "");
        assert_eq!(fold("   "), "");
    }

    #[test]
    fn dotted_capital_i_has_no_stray_mark() {
        assert_eq!(fold("İstanbul"), "istanbul");
    }

    #[test]
    fn search_text_joins_every_field() {
        assert_eq!(
            search_text(
                "Telefé",
                "AR: Telefé HD",
                Some("Argentina"),
                &["Spanish"],
                &["Entertainment"],
            ),
            "telefe ar: telefe hd argentina spanish entertainment"
        );
    }

    #[test]
    fn search_text_skips_missing_and_repeated_parts() {
        assert_eq!(
            search_text("Kids Zone", "Kids Zone", None, &[], &[]),
            "kids zone"
        );
        assert_eq!(
            search_text(
                "DW",
                "DW",
                Some("Germany"),
                &["English", "German"],
                &["News", "Documentary"]
            ),
            "dw germany english german news documentary"
        );
    }
}

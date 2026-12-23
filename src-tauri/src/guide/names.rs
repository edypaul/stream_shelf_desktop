//! Keys for matching channels to guide channels (specs/009-tv-guide research.md R7). No
//! Tauri types here (constitution Principle V).

/// data-model.md `guide_channels.id_key`: a guide ID compared ignoring letter case.
pub fn id_key(id: &str) -> String {
    id.trim().to_lowercase()
}

/// data-model.md `guide_channels.name_key`: a channel name compared ignoring letter case,
/// spaces and punctuation. Keeps only letters and digits, in any script.
pub fn name_key(name: &str) -> String {
    name.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

// 009 T004.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_keys_ignore_case_and_outer_spaces() {
        assert_eq!(id_key("BBC1.uk"), "bbc1.uk");
        assert_eq!(id_key(" bbc1.UK "), "bbc1.uk");
        assert_eq!(id_key("bbc1.uk"), id_key("BBC1.UK"));
    }

    #[test]
    fn name_keys_keep_only_letters_and_digits() {
        for name in ["BBC One", "bbc one", "BBC-One", "BBC  ONE!", "b.b.c. one"] {
            assert_eq!(name_key(name), "bbcone", "{name}");
        }
        assert_eq!(name_key("Télé 5"), "télé5");
        assert_eq!(name_key("Канал 1"), "канал1");
        assert_ne!(name_key("BBC One HD"), name_key("BBC One"));
        assert_eq!(name_key("—!—"), "");
    }
}

//! Removes addresses, folders, file names and quoted text from log lines
//! (contracts/diagnostics-report.md "Redaction rules"). The rules run in the contract's order;
//! when a rule can't tell where something ends, it removes more rather than less.

use std::sync::LazyLock;

use regex::{Captures, Regex};

/// Longest line kept, in characters; longer lines are cut and end with `…`.
pub const MAX_LINE_CHARS: usize = 500;

/// `scheme://` and everything up to the next whitespace.
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z][A-Za-z0-9+.\-]*://\S*").expect("valid pattern"));

/// A drive (`C:\`, `C:/`) or UNC (`\\server`) path start, not inside a word, then everything up
/// to a character a Windows path can't hold. The path's end is decided in [`last_component`].
static PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(^|[^A-Za-z0-9_])((?:[A-Za-z]:[\\/]|\\\\)[^"'<>|?*\r\n]*)"#)
        .expect("valid pattern")
});

/// An extension that ends a file name in a path.
static PATH_EXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.([A-Za-z0-9]{1,10})(?:\s|$|[:;,)\]])").expect("valid pattern"));

/// `file=`, not inside a longer key such as `profile=`.
static FILE_KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|[^A-Za-z0-9_])file=").expect("valid pattern"));

/// The next ` key=` after a `file=` value: where the value ends.
static NEXT_KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+[A-Za-z_][A-Za-z0-9_]*=").expect("valid pattern"));

/// Apply every rule to one log line.
pub fn line(raw: &str) -> String {
    let text = ADDRESS.replace_all(raw, |c: &Captures| host_of(&c[0]));
    let text = PATH.replace_all(&text, |c: &Captures| {
        format!("{}{}", &c[1], last_component(&c[2]))
    });
    let text = file_values(&text);
    let text = quotes(&text);
    cut(&text)
}

/// The host of `scheme://…`, without user, port, path or query; `[address]` if there is none.
fn host_of(address: &str) -> String {
    let rest = address.split_once("://").map_or("", |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or("");
    let host: String = if let Some(v6) = authority.strip_prefix('[') {
        match v6.split_once(']') {
            Some((inner, _)) if !inner.is_empty() => format!("[{inner}]"),
            _ => String::new(),
        }
    } else {
        authority
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
            .collect::<String>()
            .trim_end_matches('.')
            .to_owned()
    };
    if host.is_empty() {
        "[address]".to_owned()
    } else {
        host
    }
}

/// A path keeps only its file's extension: `*.<ext>`. The file name may hold spaces, so it ends
/// after the last `.<ext>` that is followed by whitespace, punctuation or the line's end; text
/// after that is kept. With no extension, the path names a folder and everything to the line's
/// end becomes `[folder]`.
fn last_component(path: &str) -> String {
    let last_sep = path
        .rfind(['\\', '/'])
        .expect("the pattern starts with a separator");
    let after = &path[last_sep + 1..];
    match PATH_EXT.captures_iter(after).last() {
        Some(c) => {
            let ext = c.get(1).expect("group 1");
            format!("*.{}{}", ext.as_str(), &after[ext.end()..])
        }
        None => "[folder]".to_owned(),
    }
}

/// `file=<name>.<ext>` becomes `file=*.<ext>`. The value runs to the next ` key=` or the end
/// of the line, since file names may hold spaces.
fn file_values(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    while let Some(m) = FILE_KEY.find_at(text, pos) {
        let value_start = m.end();
        let value_end = NEXT_KEY
            .find_at(text, value_start)
            .map_or(text.len(), |next| next.start());
        out.push_str(&text[pos..value_start]);
        let value = text[value_start..value_end].trim_end();
        out.push('*');
        if let Some((_, ext)) = value.rsplit_once('.')
            && !ext.is_empty()
            && ext.len() <= 10
            && ext.chars().all(|c| c.is_ascii_alphanumeric())
        {
            out.push('.');
            out.push_str(ext);
        }
        out.push_str(&text[value_start + value.len()..value_end]);
        pos = value_end;
    }
    out.push_str(&text[pos..]);
    out
}

/// Text in `"…"`, `“…”` or `'…'` becomes `"…"`. An unclosed `"` or `“` hides the rest of the
/// line. A `'` inside a word (an apostrophe, as in "couldn't") is not a quote.
fn quotes(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let close = match c {
            '"' => chars[i + 1..]
                .iter()
                .position(|&d| d == '"')
                .map(|p| i + 1 + p)
                .or(Some(chars.len())),
            '\u{201C}' => chars[i + 1..]
                .iter()
                .position(|&d| d == '\u{201D}')
                .map(|p| i + 1 + p)
                .or(Some(chars.len())),
            '\'' if i == 0 || !chars[i - 1].is_alphanumeric() => (i + 1..chars.len()).find(|&j| {
                chars[j] == '\'' && chars.get(j + 1).is_none_or(|n| !n.is_alphanumeric())
            }),
            _ => None,
        };
        match close {
            Some(end) => {
                out.push_str("\"…\"");
                i = end + 1;
            }
            None => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(MAX_LINE_CHARS) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

// 007 T027: one test per row of contracts/diagnostics-report.md "Redaction rules".
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_become_their_host() {
        assert_eq!(
            line("playing https://user:pw@cdn.example.com:8443/live/secret.m3u8?token=abc now"),
            "playing cdn.example.com now"
        );
        assert_eq!(line("from http://[2001:db8::1]:80/a"), "from [2001:db8::1]");
        assert_eq!(line("odd file:///C:/Users/x/list.m3u"), "odd [address]");
        assert_eq!(line("rtmp://live.example.org/app"), "live.example.org");
        assert_eq!(line("at (https://example.net/x)."), "at (example.net");
    }

    #[test]
    fn drive_and_unc_paths_keep_only_the_extension() {
        assert_eq!(
            line(r"opened C:\Users\Someone\My Files\private list.m3u"),
            "opened *.m3u"
        );
        assert_eq!(
            line(r"open failed path=\\server\share\Family\tv.m3u: denied"),
            "open failed path=*.m3u: denied"
        );
        assert_eq!(
            line("wrote D:/Exports/Morning News.streamshelf.json ok"),
            "wrote *.json ok"
        );
        assert_eq!(line(r"folder C:\Users\Someone\"), "folder [folder]");
        assert_eq!(line(r"in C:\Users\Someone\My Files"), "in [folder]");
        // Not a drive: a letter and a colon inside a word.
        assert_eq!(line(r"scan::writer ok"), "scan::writer ok");
    }

    #[test]
    fn file_values_keep_only_the_extension() {
        assert_eq!(
            line("playlists exported format=json playlists=1 file=Morning News.streamshelf.json"),
            "playlists exported format=json playlists=1 file=*.json"
        );
        assert_eq!(
            line("import file=Family TV.m3u added=3"),
            "import file=*.m3u added=3"
        );
        assert_eq!(line("import file=no extension"), "import file=*");
        assert_eq!(line("profile=main"), "profile=main");
    }

    #[test]
    fn every_quote_style_is_hidden() {
        assert_eq!(line(r#"renamed "Kids" to "News""#), r#"renamed "…" to "…""#);
        assert_eq!(line("channel 'Canal 24' failed"), r#"channel "…" failed"#);
        assert_eq!(line("name \u{201C}Sports\u{201D} kept"), r#"name "…" kept"#);
        assert_eq!(line(r#"Error("Morning News"#), r#"Error("…""#);
        assert_eq!(
            line("StreamShelf couldn't open it, it's gone"),
            "StreamShelf couldn't open it, it's gone"
        );
    }

    #[test]
    fn long_lines_are_cut() {
        let long = "x".repeat(MAX_LINE_CHARS + 20);
        let cut = line(&long);
        assert_eq!(cut.chars().count(), MAX_LINE_CHARS + 1);
        assert!(cut.ends_with('…'));
        let exact = "é".repeat(MAX_LINE_CHARS);
        assert_eq!(line(&exact), exact);
    }

    #[test]
    fn clean_lines_are_unchanged() {
        for clean in [
            "[2026-12-07][21:12:22][streamshelf_lib::scan::writer][INFO] offline check: the connection works; the scan continues",
            "[2026-12-07][21:18:34][streamshelf_lib::playback][INFO] playback started host=cdn.example.com kind=hls",
            "scan ended (trigger=manual, outcome=stopped, checked=1711, working=17)",
            "",
        ] {
            assert_eq!(line(clean), clean);
        }
    }
}

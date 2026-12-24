//! Line-based M3U/M3U8 reader (research.md R1). Pure and bounded: no recursion, no
//! backtracking, and it never acts on directives.

/// One entry as written in the file, before any validation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RawEntry {
    /// 1-based line of the `#EXTINF`, or of the URL for a plain entry.
    pub line: u32,
    /// Display title after the attribute list (`None` for plain entries).
    pub title: Option<String>,
    /// Attributes with lowercase keys, in file order.
    pub attrs: Vec<(String, String)>,
    /// `#EXTGRP` value, used only when there is no `group-title`.
    pub ext_group: Option<String>,
    pub url: String,
}

impl RawEntry {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct M3uDocument {
    pub entries: Vec<RawEntry>,
    /// Lines of `#EXTINF` entries that never got a URL.
    pub missing_url_lines: Vec<u32>,
    /// `#EXTM3U` or `#EXTINF` seen.
    pub has_marker: bool,
    /// The guide address the first `#EXTM3U` line names (`url-tvg`, else `x-tvg-url`; the
    /// first of a comma-separated list), unchecked (009 research.md R10).
    pub guide_url: Option<String>,
}

impl M3uDocument {
    pub fn entry_count(&self) -> usize {
        self.entries.len() + self.missing_url_lines.len()
    }
}

/// The file has more entries than allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooManyEntries;

fn starts_with_ignore_case(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// The guide address on an `#EXTM3U` line: `url-tvg`, else `x-tvg-url`, first of several.
fn header_guide_url(rest: &str) -> Option<String> {
    let (attrs, _) = parse_extinf(rest);
    ["url-tvg", "x-tvg-url"].iter().find_map(|key| {
        attrs
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.split(',').map(str::trim).find(|a| !a.is_empty()))
            .map(str::to_owned)
    })
}

/// Parse the part after `#EXTINF:` → (attributes, title).
fn parse_extinf(rest: &str) -> (Vec<(String, String)>, Option<String>) {
    let chars: Vec<char> = rest.chars().collect();
    let mut i = 0;
    let n = chars.len();
    let mut attrs = Vec::new();

    // Duration token (e.g. "-1"), up to whitespace or the title comma.
    while i < n && !chars[i].is_whitespace() && chars[i] != ',' {
        i += 1;
    }

    loop {
        while i < n && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= n {
            return (attrs, None);
        }
        if chars[i] == ',' {
            let title: String = chars[i + 1..].iter().collect();
            return (attrs, Some(title));
        }
        // Key.
        let key_start = i;
        while i < n && chars[i] != '=' && chars[i] != ',' && !chars[i].is_whitespace() {
            i += 1;
        }
        let key: String = chars[key_start..i]
            .iter()
            .collect::<String>()
            .to_lowercase();
        if i >= n || chars[i] != '=' {
            continue; // bare token without a value: ignore it
        }
        i += 1; // '='
        let value: String = if i < n && chars[i] == '"' {
            i += 1;
            let start = i;
            while i < n && chars[i] != '"' {
                i += 1;
            }
            let v = chars[start..i].iter().collect();
            if i < n {
                i += 1; // closing quote
            }
            v
        } else {
            let start = i;
            while i < n && !chars[i].is_whitespace() && chars[i] != ',' {
                i += 1;
            }
            chars[start..i].iter().collect()
        };
        if !key.is_empty() {
            attrs.push((key, value));
        }
    }
}

/// Read a playlist. Stops with [`TooManyEntries`] as soon as `max_entries` is exceeded.
pub fn read(text: &str, max_entries: usize) -> Result<M3uDocument, TooManyEntries> {
    let mut doc = M3uDocument::default();
    let mut pending: Option<RawEntry> = None;
    let mut count = 0usize;
    let bump = |count: &mut usize| {
        *count += 1;
        if *count > max_entries {
            Err(TooManyEntries)
        } else {
            Ok(())
        }
    };

    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    for (index, raw_line) in text.split('\n').enumerate() {
        let line_no = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if starts_with_ignore_case(line, "#EXTM3U") {
            if !doc.has_marker {
                // A leading space keeps the attribute parser from reading a duration.
                doc.guide_url = header_guide_url(&format!(" {}", &line["#EXTM3U".len()..]));
            }
            doc.has_marker = true;
        } else if starts_with_ignore_case(line, "#EXTINF:") {
            doc.has_marker = true;
            if let Some(prev) = pending.take() {
                doc.missing_url_lines.push(prev.line);
            }
            bump(&mut count)?;
            let (attrs, title) = parse_extinf(&line["#EXTINF:".len()..]);
            pending = Some(RawEntry {
                line: line_no,
                title,
                attrs,
                ..RawEntry::default()
            });
        } else if starts_with_ignore_case(line, "#EXTGRP:") {
            if let Some(entry) = pending.as_mut() {
                let group = line["#EXTGRP:".len()..].trim();
                if !group.is_empty() {
                    entry.ext_group = Some(group.to_owned());
                }
            }
        } else if line.starts_with('#') {
            // Other directives and comments are never acted on.
        } else if let Some(mut entry) = pending.take() {
            entry.url = line.to_owned();
            doc.entries.push(entry);
        } else {
            bump(&mut count)?;
            doc.entries.push(RawEntry {
                line: line_no,
                url: line.to_owned(),
                ..RawEntry::default()
            });
        }
    }
    if let Some(prev) = pending {
        doc.missing_url_lines.push(prev.line);
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_all(text: &str) -> M3uDocument {
        read(text, 50_000).unwrap()
    }

    #[test]
    fn header_names_a_guide_address() {
        let guide = |text: &str| read_all(text).guide_url;
        assert_eq!(
            guide("#EXTM3U url-tvg=\"https://g.example/a.xml.gz\"\nhttp://x/1\n").as_deref(),
            Some("https://g.example/a.xml.gz")
        );
        assert_eq!(
            guide("#EXTM3U x-tvg-url=https://g.example/b.xml\nhttp://x/1\n").as_deref(),
            Some("https://g.example/b.xml")
        );
        // First of several, quoted or not; url-tvg before x-tvg-url.
        assert_eq!(
            guide("#EXTM3U url-tvg=\" https://a.example/1.xml , https://b.example/2.xml\"\n")
                .as_deref(),
            Some("https://a.example/1.xml")
        );
        assert_eq!(
            guide("#EXTM3U x-tvg-url=\"https://b.example/x\" URL-TVG=https://a.example/u,https://c.example/v\n")
                .as_deref(),
            Some("https://a.example/u")
        );
        assert_eq!(guide("#EXTM3U\nhttp://x/1\n"), None);
        assert_eq!(guide("#EXTM3U url-tvg=\"\"\nhttp://x/1\n"), None);
        // Only the first header counts, and only a header.
        assert_eq!(
            guide("#EXTM3U\n#EXTM3U url-tvg=https://late.example/g\nhttp://x/1\n"),
            None
        );
        assert_eq!(
            guide("#EXTINF:-1 url-tvg=\"https://e.example/g\",A\nhttp://x/1\n"),
            None
        );
    }

    #[test]
    fn bom_crlf_and_attributes() {
        let text = "\u{FEFF}#EXTM3U\r\n#EXTINF:-1 tvg-id=\"cnn.us\" tvg-name=\"CNN\" tvg-logo=\"https://example.com/l.png\" tvg-country=\"US\" tvg-language=\"English\" group-title=\"News\",CNN HD\r\nhttps://example.com/cnn.m3u8\r\n";
        let doc = read_all(text);
        assert!(doc.has_marker);
        assert_eq!(doc.entries.len(), 1);
        let e = &doc.entries[0];
        assert_eq!(e.line, 2);
        assert_eq!(e.title.as_deref(), Some("CNN HD"));
        assert_eq!(e.attr("tvg-id"), Some("cnn.us"));
        assert_eq!(e.attr("tvg-country"), Some("US"));
        assert_eq!(e.attr("group-title"), Some("News"));
        assert_eq!(e.url, "https://example.com/cnn.m3u8");
    }

    #[test]
    fn quoted_values_may_contain_commas_and_equals() {
        let doc = read_all(
            "#EXTINF:-1 group-title=\"News, Weather\" tvg-name=\"a=b\",Title, with comma\nhttp://example.com/x\n",
        );
        let e = &doc.entries[0];
        assert_eq!(e.attr("group-title"), Some("News, Weather"));
        assert_eq!(e.attr("tvg-name"), Some("a=b"));
        assert_eq!(e.title.as_deref(), Some("Title, with comma"));
    }

    #[test]
    fn keys_are_lowercased_and_unquoted_values_work() {
        let doc = read_all("#EXTINF:0 TVG-ID=abc Group-Title=Sports,Title\nhttp://example.com/x\n");
        let e = &doc.entries[0];
        assert_eq!(e.attr("tvg-id"), Some("abc"));
        assert_eq!(e.attr("group-title"), Some("Sports"));
    }

    #[test]
    fn extgrp_directives_comments_and_blank_lines() {
        let text = "#EXTM3U\n#EXTINF:-1,Music One\n#EXTGRP:Music\n#EXTVLCOPT:http-user-agent=Evil\n\n# just a comment\n#KODIPROP:inputstream=x\nhttp://example.com/m\n";
        let doc = read_all(text);
        assert_eq!(doc.entries.len(), 1);
        let e = &doc.entries[0];
        assert_eq!(e.ext_group.as_deref(), Some("Music"));
        assert_eq!(e.url, "http://example.com/m");
        assert_eq!(e.line, 2);
        assert!(e.attrs.iter().all(|(k, _)| !k.contains("vlcopt")));
    }

    #[test]
    fn missing_urls_are_reported_at_the_extinf_line() {
        let text =
            "#EXTM3U\n#EXTINF:-1,First\n#EXTINF:-1,Second\nhttp://example.com/2\n#EXTINF:-1,Last\n";
        let doc = read_all(text);
        assert_eq!(doc.missing_url_lines, vec![2, 5]);
        assert_eq!(doc.entries.len(), 1);
        assert_eq!(doc.entries[0].title.as_deref(), Some("Second"));
        assert_eq!(doc.entry_count(), 3);
    }

    #[test]
    fn plain_url_lines_and_mixed_line_endings() {
        let doc = read_all("http://example.com/a\r\nhttp://example.com/b\n");
        assert!(!doc.has_marker);
        assert_eq!(doc.entries.len(), 2);
        assert_eq!(doc.entries[1].line, 2);
        assert_eq!(doc.entries[0].title, None);
        assert_eq!(doc.entries[0].url, "http://example.com/a");
    }

    #[test]
    fn extinf_without_title_comma() {
        let doc = read_all("#EXTINF:-1 tvg-id=\"x\"\nhttp://example.com/a\n");
        assert_eq!(doc.entries[0].title, None);
        assert_eq!(doc.entries[0].attr("tvg-id"), Some("x"));
    }

    #[test]
    fn stops_when_too_many_entries() {
        let text = "http://example.com/1\nhttp://example.com/2\nhttp://example.com/3\n";
        assert_eq!(read(text, 2), Err(TooManyEntries));
        assert!(read(text, 3).is_ok());
    }
}

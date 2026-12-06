//! HLS playlist rewriting (research.md R2): every URI in a playlist becomes a numbered
//! resource of the session, so the gateway only serves addresses the stream itself named
//! and the webview never sees an upstream address (FR-015). No Tauri types here
//! (constitution Principle V).

use url::Url;

use crate::validation::{MANIFEST_CAP, hls, sniff};

/// What a resource is, which decides its size cap and content type (research.md R3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    /// A master or media playlist (rewritten again when served).
    Playlist,
    /// A media segment, partial segment or init map.
    Segment,
    /// An `EXT-X-KEY` key.
    Key,
    /// A progressive MP4 or WebM file, served by byte ranges.
    Media,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewriteError {
    /// Over [`MANIFEST_CAP`].
    TooLarge,
    /// Not an HLS playlist.
    NotHls,
    /// A URI that cannot be resolved against the playlist's address.
    Malformed,
}

/// Kind of the resource named by a tag's `URI` attribute.
fn tag_kind(tag: &str) -> ResourceKind {
    match tag {
        "#EXT-X-KEY" | "#EXT-X-SESSION-KEY" => ResourceKind::Key,
        "#EXT-X-MEDIA" | "#EXT-X-I-FRAME-STREAM-INF" | "#EXT-X-RENDITION-REPORT" => {
            ResourceKind::Playlist
        }
        // EXT-X-MAP, EXT-X-PART, EXT-X-PRELOAD-HINT and anything else.
        _ => ResourceKind::Segment,
    }
}

/// Replace every `URI="…"` attribute value of a tag line.
fn rewrite_tag(
    line: &str,
    link: &mut impl FnMut(&str, ResourceKind) -> Result<String, RewriteError>,
) -> Result<String, RewriteError> {
    let tag = line.split(':').next().unwrap_or(line);
    let kind = tag_kind(tag);
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("URI=\"") {
        // Only a whole attribute name: preceded by ':' or ',' (not `XURI=`).
        let whole = at > 0 && matches!(rest.as_bytes()[at - 1], b':' | b',');
        let value_start = at + 5;
        let Some(len) = rest[value_start..].find('"') else {
            return Err(RewriteError::Malformed);
        };
        out.push_str(&rest[..value_start]);
        let value = &rest[value_start..value_start + len];
        if whole {
            out.push_str(&link(value, kind)?);
        } else {
            out.push_str(value);
        }
        rest = &rest[value_start + len..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Rewrite the playlist `body`, fetched from `base`, so every URI becomes
/// `<prefix>/<n>`, where `add` registers the absolute address and returns its number.
/// Comments, unknown tags and tags without a `URI` attribute are kept as they are.
pub fn rewrite(
    body: &[u8],
    base: &Url,
    prefix: &str,
    mut add: impl FnMut(Url, ResourceKind) -> u64,
) -> Result<Vec<u8>, RewriteError> {
    if body.len() > MANIFEST_CAP {
        return Err(RewriteError::TooLarge);
    }
    if !hls::is_hls(body) {
        return Err(RewriteError::NotHls);
    }
    let text = String::from_utf8_lossy(sniff::text_start(body));
    let is_master = text.contains("#EXT-X-STREAM-INF");
    let mut link = |uri: &str, kind: ResourceKind| -> Result<String, RewriteError> {
        let url = base.join(uri.trim()).map_err(|_| RewriteError::Malformed)?;
        Ok(format!("{prefix}/{}", add(url, kind)))
    };

    let mut out = String::with_capacity(text.len() + 256);
    for raw in text.split('\n') {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() {
            out.push_str(line);
        } else if trimmed.starts_with('#') {
            if trimmed.starts_with("#EXT") && trimmed.contains("URI=\"") {
                out.push_str(&rewrite_tag(trimmed, &mut link)?);
            } else {
                out.push_str(line);
            }
        } else {
            let kind = if is_master {
                ResourceKind::Playlist
            } else {
                ResourceKind::Segment
            };
            out.push_str(&link(trimmed, kind)?);
        }
        out.push('\n');
    }
    // `split` yields a final empty piece after a trailing newline; keep exactly one.
    while out.ends_with("\n\n") {
        out.pop();
    }
    Ok(out.into_bytes())
}

// 005 T016 — playlist rewriting.
#[cfg(test)]
mod tests {
    use super::*;

    const PREFIX: &str = "http://stream.localhost/0123456789abcdef0123456789abcdef";

    /// Rewrites `text` from `base`, numbering addresses from 1 like a session whose
    /// resource 0 is the playlist itself.
    fn run(text: &str, base: &str) -> (String, Vec<(String, ResourceKind)>) {
        let mut seen: Vec<(String, ResourceKind)> = Vec::new();
        let out = rewrite(
            text.as_bytes(),
            &Url::parse(base).unwrap(),
            PREFIX,
            |u, k| {
                if let Some(i) = seen.iter().position(|(s, _)| s == u.as_str()) {
                    return i as u64 + 1;
                }
                seen.push((u.to_string(), k));
                seen.len() as u64
            },
        )
        .unwrap();
        (String::from_utf8(out).unwrap(), seen)
    }

    #[test]
    fn master_variants_and_media_renditions_are_rewritten() {
        let master = "#EXTM3U\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"English\",URI=\"audio/en.m3u8\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=800000,AUDIO=\"aud\"\n\
            low/index.m3u8?token=abc\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2500000\n\
            https://cdn.example.com/high/index.m3u8\n\
            #EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=100000,URI=\"iframes.m3u8\"\n";
        let (out, seen) = run(master, "https://a.example.com/live/master.m3u8");
        assert_eq!(
            out,
            format!(
                "#EXTM3U\n\
                 #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"English\",URI=\"{PREFIX}/1\"\n\
                 #EXT-X-STREAM-INF:BANDWIDTH=800000,AUDIO=\"aud\"\n\
                 {PREFIX}/2\n\
                 #EXT-X-STREAM-INF:BANDWIDTH=2500000\n\
                 {PREFIX}/3\n\
                 #EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=100000,URI=\"{PREFIX}/4\"\n"
            )
        );
        assert_eq!(
            seen,
            vec![
                (
                    "https://a.example.com/live/audio/en.m3u8".into(),
                    ResourceKind::Playlist
                ),
                (
                    "https://a.example.com/live/low/index.m3u8?token=abc".into(),
                    ResourceKind::Playlist
                ),
                (
                    "https://cdn.example.com/high/index.m3u8".into(),
                    ResourceKind::Playlist
                ),
                (
                    "https://a.example.com/live/iframes.m3u8".into(),
                    ResourceKind::Playlist
                ),
            ]
        );
        assert!(!out.contains("example.com"), "no upstream address remains");
    }

    #[test]
    fn segments_keys_and_maps_are_rewritten_and_byteranges_kept() {
        let media = "#EXTM3U\r\n\
            #EXT-X-TARGETDURATION:6\r\n\
            #EXT-X-KEY:METHOD=AES-128,URI=\"../keys/k1?sig=xyz\",IV=0x01\r\n\
            #EXT-X-MAP:URI=\"init.mp4\",BYTERANGE=\"720@0\"\r\n\
            # a comment\r\n\
            #EXT-X-UNKNOWN-TAG:FOO=1\r\n\
            #EXTINF:6.0,\r\n\
            #EXT-X-BYTERANGE:1000@720\r\n\
            seg1.m4s\r\n\
            #EXTINF:6.0,\r\n\
            /abs/seg2.m4s\r\n";
        let (out, seen) = run(media, "https://a.example.com/live/low/index.m3u8");
        assert_eq!(
            out,
            format!(
                "#EXTM3U\n\
                 #EXT-X-TARGETDURATION:6\n\
                 #EXT-X-KEY:METHOD=AES-128,URI=\"{PREFIX}/1\",IV=0x01\n\
                 #EXT-X-MAP:URI=\"{PREFIX}/2\",BYTERANGE=\"720@0\"\n\
                 # a comment\n\
                 #EXT-X-UNKNOWN-TAG:FOO=1\n\
                 #EXTINF:6.0,\n\
                 #EXT-X-BYTERANGE:1000@720\n\
                 {PREFIX}/3\n\
                 #EXTINF:6.0,\n\
                 {PREFIX}/4\n"
            )
        );
        let kinds: Vec<_> = seen.iter().map(|(u, k)| (u.as_str(), *k)).collect();
        assert_eq!(
            kinds,
            vec![
                (
                    "https://a.example.com/live/keys/k1?sig=xyz",
                    ResourceKind::Key
                ),
                (
                    "https://a.example.com/live/low/init.mp4",
                    ResourceKind::Segment
                ),
                (
                    "https://a.example.com/live/low/seg1.m4s",
                    ResourceKind::Segment
                ),
                ("https://a.example.com/abs/seg2.m4s", ResourceKind::Segment),
            ]
        );
    }

    #[test]
    fn the_same_address_keeps_its_number() {
        let media = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6,\na.ts\n#EXTINF:6,\na.ts\n";
        let (out, seen) = run(media, "https://a.example.com/x/index.m3u8");
        assert_eq!(seen.len(), 1);
        assert_eq!(out.matches(&format!("{PREFIX}/1\n")).count(), 2);
    }

    #[test]
    fn whole_attribute_names_only() {
        let media = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n\
                     #EXT-X-DATERANGE:ID=\"x\",X-URI=\"keep\",X-COM-URI=\"keep\"\n\
                     #EXTINF:6,\na.ts\n";
        let (out, seen) = run(media, "https://a.example.com/x/index.m3u8");
        assert!(out.contains("X-URI=\"keep\""));
        assert_eq!(seen.len(), 1);
    }

    #[test]
    fn oversized_non_hls_and_malformed_input_is_refused() {
        let base = Url::parse("https://a.example.com/x/index.m3u8").unwrap();
        let add = |_: Url, _: ResourceKind| 1;
        let mut big = b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n".to_vec();
        big.resize(MANIFEST_CAP + 1, b'#');
        assert_eq!(
            rewrite(&big, &base, PREFIX, add),
            Err(RewriteError::TooLarge)
        );
        assert_eq!(
            rewrite(b"<html>not a playlist</html>", &base, PREFIX, add),
            Err(RewriteError::NotHls)
        );
        assert_eq!(
            rewrite(
                b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-KEY:METHOD=AES-128,URI=\"unterminated\n",
                &base,
                PREFIX,
                add
            ),
            Err(RewriteError::Malformed)
        );
        assert_eq!(
            rewrite(
                b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6,\nhttp://[bad\n",
                &base,
                PREFIX,
                add
            ),
            Err(RewriteError::Malformed)
        );
    }

    #[test]
    fn a_bom_and_leading_blank_lines_are_accepted() {
        let media = "\u{feff}\n#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6,\na.ts\n";
        let (out, _) = run(media, "https://a.example.com/x/index.m3u8");
        assert!(out.starts_with("#EXTM3U\n"));
    }
}

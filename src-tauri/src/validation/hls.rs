//! HLS playlists (research.md R3 stage 4): master vs media, the first variant, the last
//! segment or the init map, and protection.

use url::Url;

use super::sniff;

/// What to fetch next for an HLS playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hls {
    /// A master playlist: fetch its first variant.
    Master { variant: Url },
    /// A media playlist: fetch this segment (or init map). `encrypted` means AES-128,
    /// whose bytes cannot be sniffed.
    Media { target: Url, encrypted: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HlsError {
    /// SAMPLE-AES or a DRM key format.
    Protected,
    /// No variant or segment that can be probed.
    Unsupported,
}

/// DRM key formats (research.md R3).
const DRM_KEYFORMATS: [&str; 3] = [
    "urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed", // Widevine
    "com.microsoft.playready",
    "com.apple.streamingkeydelivery", // FairPlay
];

/// Whether `bytes` are an HLS playlist: `#EXTM3U` first, plus an HLS tag.
pub fn is_hls(bytes: &[u8]) -> bool {
    let start = sniff::text_start(bytes);
    if !start.starts_with(b"#EXTM3U") {
        return false;
    }
    let text = String::from_utf8_lossy(start);
    ["#EXTINF", "#EXT-X-STREAM-INF", "#EXT-X-TARGETDURATION"]
        .iter()
        .any(|tag| text.contains(tag))
}

/// 010 research.md R7, R8: a master playlist whose every variant declares its codecs and
/// offers only H.265 video (`hvc1`, `hev1`). A variant without `CODECS`, with another video
/// codec, or with sound only makes it `false`: nothing is guessed.
pub fn only_hevc(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(sniff::text_start(bytes));
    let mut variants = 0;
    for line in text.lines() {
        let Some(list) = line.trim().strip_prefix("#EXT-X-STREAM-INF:") else {
            continue;
        };
        variants += 1;
        let Some((_, codecs)) = attributes(list).into_iter().find(|(k, _)| k == "CODECS") else {
            return false;
        };
        let mut hevc = false;
        for codec in codecs.split(',').map(|c| c.trim().to_ascii_lowercase()) {
            if codec.starts_with("hvc1") || codec.starts_with("hev1") {
                hevc = true;
            } else if [
                "avc1", "avc3", "vp08", "vp09", "vp8", "vp9", "av01", "mp4v", "dvh", "dva",
            ]
            .iter()
            .any(|v| codec.starts_with(v))
            {
                return false;
            }
        }
        if !hevc {
            return false;
        }
    }
    variants > 0
}

/// Parse `KEY=VALUE,KEY="quoted, value"` attribute lists.
fn attributes(list: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = list.trim();
    while !rest.is_empty() {
        let Some(eq) = rest.find('=') else { break };
        let key = rest[..eq].trim().to_ascii_uppercase();
        rest = &rest[eq + 1..];
        let value;
        if let Some(stripped) = rest.strip_prefix('"') {
            let end = stripped.find('"').unwrap_or(stripped.len());
            value = stripped[..end].to_owned();
            rest = stripped.get(end + 1..).unwrap_or("");
        } else {
            let end = rest.find(',').unwrap_or(rest.len());
            value = rest[..end].trim().to_owned();
            rest = &rest[end..];
        }
        rest = rest
            .trim_start()
            .strip_prefix(',')
            .unwrap_or(rest)
            .trim_start();
        out.push((key, value));
    }
    out
}

fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// `Err(Protected)` for SAMPLE-AES or a DRM key format; `Ok(true)` for AES-128.
fn key_tag(list: &str) -> Result<bool, HlsError> {
    let attrs = attributes(list);
    let method = attr(&attrs, "METHOD")
        .unwrap_or("NONE")
        .to_ascii_uppercase();
    if method.starts_with("SAMPLE-AES") {
        return Err(HlsError::Protected);
    }
    if let Some(format) = attr(&attrs, "KEYFORMAT") {
        let format = format.to_ascii_lowercase();
        if DRM_KEYFORMATS.contains(&format.as_str()) {
            return Err(HlsError::Protected);
        }
    }
    Ok(method == "AES-128")
}

/// Whether a playlist declares SAMPLE-AES or a DRM key format in any `EXT-X-KEY` or
/// `EXT-X-SESSION-KEY` tag (research.md R4, R8).
pub fn is_protected(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(sniff::text_start(bytes));
    text.lines().map(str::trim).any(|line| {
        line.strip_prefix("#EXT-X-KEY:")
            .or_else(|| line.strip_prefix("#EXT-X-SESSION-KEY:"))
            .is_some_and(|list| key_tag(list).is_err())
    })
}

/// Parse a playlist fetched from `base`.
pub fn parse(bytes: &[u8], base: &Url) -> Result<Hls, HlsError> {
    let text = String::from_utf8_lossy(sniff::text_start(bytes));
    let resolve = |uri: &str| base.join(uri.trim()).map_err(|_| HlsError::Unsupported);

    let mut awaiting_variant = false;
    let mut first_variant: Option<String> = None;
    let mut is_master = false;
    let mut encrypted = false;
    let mut map: Option<String> = None;
    let mut last_segment: Option<String> = None;

    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with("#EXT-X-STREAM-INF:") {
            is_master = true;
            awaiting_variant = first_variant.is_none();
        } else if let Some(list) = line
            .strip_prefix("#EXT-X-KEY:")
            .or_else(|| line.strip_prefix("#EXT-X-SESSION-KEY:"))
        {
            encrypted = key_tag(list)? || encrypted;
        } else if let Some(list) = line.strip_prefix("#EXT-X-MAP:") {
            if map.is_none() {
                map = attr(&attributes(list), "URI").map(str::to_owned);
            }
        } else if line.starts_with('#') {
            continue;
        } else if awaiting_variant {
            first_variant = Some(line.to_owned());
            awaiting_variant = false;
        } else if !is_master {
            last_segment = Some(line.to_owned());
        }
    }

    if is_master {
        let uri = first_variant.ok_or(HlsError::Unsupported)?;
        return Ok(Hls::Master {
            variant: resolve(&uri)?,
        });
    }
    let target = map.or(last_segment).ok_or(HlsError::Unsupported)?;
    Ok(Hls::Media {
        target: resolve(&target)?,
        encrypted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/media/");

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{FIX}{name}")).unwrap()
    }

    fn base() -> Url {
        Url::parse("https://cdn.example.com/live/channel/index.m3u8?token=abc").unwrap()
    }

    #[test]
    fn detects_hls_text() {
        assert!(is_hls(&fixture("hls_master.m3u8")));
        assert!(is_hls(&fixture("hls_media.m3u8")));
        assert!(is_hls(b"\xEF\xBB\xBF\n#EXTM3U\n#EXT-X-TARGETDURATION:6\n"));
        assert!(!is_hls(b"<html>#EXTM3U</html>"));
        assert!(!is_hls(b"#EXTM3U\n"));
    }

    #[test]
    fn master_resolves_first_variant_against_the_playlist() {
        let hls = parse(&fixture("hls_master.m3u8"), &base()).unwrap();
        assert_eq!(
            hls,
            Hls::Master {
                variant: Url::parse("https://cdn.example.com/live/channel/low/index.m3u8").unwrap()
            }
        );
    }

    #[test]
    fn media_takes_the_last_segment() {
        match parse(&fixture("hls_media.m3u8"), &base()).unwrap() {
            Hls::Media { target, encrypted } => {
                assert_eq!(
                    target.as_str(),
                    "https://cdn.example.com/live/channel/seg-102.ts"
                );
                assert!(!encrypted);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn map_is_preferred() {
        let text = b"#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXT-X-MAP:URI=\"init.mp4\",BYTERANGE=\"720@0\"\n#EXTINF:4,\nseg1.m4s\n#EXTINF:4,\nseg2.m4s\n";
        match parse(text, &base()).unwrap() {
            Hls::Media { target, .. } => {
                assert_eq!(
                    target.as_str(),
                    "https://cdn.example.com/live/channel/init.mp4"
                )
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn aes128_is_allowed_and_marked_encrypted() {
        match parse(&fixture("hls_aes128.m3u8"), &base()).unwrap() {
            Hls::Media { encrypted, .. } => assert!(encrypted),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn drm_and_sample_aes_are_protected() {
        assert_eq!(
            parse(&fixture("hls_widevine.m3u8"), &base()),
            Err(HlsError::Protected)
        );
        for key in [
            "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://k\"",
            "#EXT-X-KEY:METHOD=SAMPLE-AES-CTR,URI=\"k\"",
            "#EXT-X-KEY:METHOD=AES-128,URI=\"k\",KEYFORMAT=\"com.microsoft.playready\"",
            "#EXT-X-KEY:METHOD=AES-128,URI=\"k\",KEYFORMAT=\"com.apple.streamingkeydelivery\"",
            "#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES,URI=\"k\"",
        ] {
            let text = format!("#EXTM3U\n#EXT-X-TARGETDURATION:6\n{key}\n#EXTINF:6,\na.ts\n");
            assert_eq!(
                parse(text.as_bytes(), &base()),
                Err(HlsError::Protected),
                "{key}"
            );
        }
    }

    #[test]
    fn playlists_without_targets_are_unsupported() {
        assert_eq!(
            parse(b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n", &base()),
            Err(HlsError::Unsupported)
        );
        assert_eq!(
            parse(b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n", &base()),
            Err(HlsError::Unsupported)
        );
    }

    #[test]
    fn attribute_lists_handle_quotes_and_commas() {
        let a = attributes("METHOD=AES-128,URI=\"https://k/a,b\",IV=0x1");
        assert_eq!(attr(&a, "URI"), Some("https://k/a,b"));
        assert_eq!(attr(&a, "IV"), Some("0x1"));
    }

    /// 010 T019: HEVC-only master playlists (research.md R7, R8).
    #[test]
    fn only_hevc_needs_every_variant_to_declare_h265_and_nothing_else() {
        let m = |variants: &[&str]| {
            let mut t = String::from("#EXTM3U\n");
            for (i, v) in variants.iter().enumerate() {
                t.push_str(&format!(
                    "#EXT-X-STREAM-INF:BANDWIDTH={},{v}\nv{i}.m3u8\n",
                    1000 + i
                ));
            }
            t.into_bytes()
        };
        assert!(only_hevc(&m(&[r#"CODECS="hvc1.1.6.L93.B0,mp4a.40.2""#])));
        assert!(only_hevc(&m(&[
            r#"CODECS="hev1.1.6.L93.B0""#,
            r#"CODECS="hvc1.2.4.L120.B0,ac-3""#
        ])));
        assert!(!only_hevc(&m(&[
            r#"CODECS="hvc1.1.6.L93.B0""#,
            r#"CODECS="avc1.64001f,mp4a.40.2""#
        ])));
        assert!(!only_hevc(&m(&[
            r#"CODECS="hvc1.1.6.L93.B0""#,
            "RESOLUTION=640x360"
        ])));
        assert!(!only_hevc(&m(&[r#"CODECS="mp4a.40.2""#])));
        assert!(!only_hevc(
            b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6,\ns.ts\n"
        ));
    }
}

//! Media signatures (research.md R3 stage 5). Decisions come from content, never from the
//! Content-Type header.

/// Bytes needed before [`is_media`] can decide for every signature (two TS packets after
/// a typical ID3 tag).
pub const SNIFF_BYTES: usize = 4096;

/// Length of a leading ID3v2 tag, if any.
pub(crate) fn id3_len(b: &[u8]) -> Option<usize> {
    if b.len() >= 10 && &b[..3] == b"ID3" {
        let size = b[6..10]
            .iter()
            .fold(0usize, |acc, &x| (acc << 7) | usize::from(x & 0x7f));
        let footer = if b[5] & 0x10 != 0 { 10 } else { 0 };
        Some(10 + size + footer)
    } else {
        None
    }
}

pub(crate) fn is_ts(b: &[u8]) -> bool {
    let start = id3_len(b).unwrap_or(0);
    b.len() > start + 188 && b[start] == 0x47 && b[start + 188] == 0x47
}

fn is_mp4(b: &[u8]) -> bool {
    const BOXES: [&[u8; 4]; 5] = [b"ftyp", b"styp", b"moof", b"sidx", b"moov"];
    b.len() >= 8 && BOXES.iter().any(|t| &b[4..8] == *t)
}

fn is_webm(b: &[u8]) -> bool {
    b.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
}

pub(crate) fn is_flv(b: &[u8]) -> bool {
    b.starts_with(b"FLV")
}

/// AAC ADTS: 12-bit sync word, layer 00.
fn is_adts(b: &[u8]) -> bool {
    b.len() >= 7 && b[0] == 0xFF && (b[1] & 0xF6) == 0xF0
}

/// MP3: an ID3 tag, or an MPEG audio frame header with valid fields.
fn is_mp3(b: &[u8]) -> bool {
    if id3_len(b).is_some() {
        return true;
    }
    b.len() >= 4
        && b[0] == 0xFF
        && (b[1] & 0xE0) == 0xE0
        && (b[1] >> 3) & 0x03 != 0x01 // version not reserved
        && (b[1] >> 1) & 0x03 != 0x00 // layer not reserved
        && (b[2] >> 4) != 0x0F // bitrate index not bad
        && (b[2] >> 4) != 0x00 // not "free" format
        && (b[2] >> 2) & 0x03 != 0x03 // sample rate not reserved
}

/// Whether `bytes` start like audio or video data.
pub fn is_media(bytes: &[u8]) -> bool {
    is_ts(bytes)
        || is_mp4(bytes)
        || is_webm(bytes)
        || is_flv(bytes)
        || is_adts(bytes)
        || is_mp3(bytes)
}

/// Stop reading once the bytes so far are recognized as media, or there are enough to
/// decide either way.
pub fn enough_to_decide(bytes: &[u8]) -> bool {
    bytes.len() >= SNIFF_BYTES || is_media(bytes)
}

/// Text after an optional UTF-8 BOM and leading whitespace.
pub fn text_start(bytes: &[u8]) -> &[u8] {
    let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let skip = b.iter().take_while(|c| c.is_ascii_whitespace()).count();
    &b[skip..]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts_packets(n: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..n {
            let mut p = vec![0u8; 188];
            p[0] = 0x47;
            out.extend(p);
        }
        out
    }

    fn id3(len: usize) -> Vec<u8> {
        let mut tag = b"ID3\x04\x00\x00".to_vec();
        let n = len;
        tag.extend([
            ((n >> 21) & 0x7f) as u8,
            ((n >> 14) & 0x7f) as u8,
            ((n >> 7) & 0x7f) as u8,
            (n & 0x7f) as u8,
        ]);
        tag.extend(vec![0u8; n]);
        tag
    }

    #[test]
    fn recognizes_each_signature() {
        assert!(is_media(&ts_packets(2)), "TS");
        let mut with_id3 = id3(300);
        with_id3.extend(ts_packets(2));
        assert!(is_ts(&with_id3), "TS after ID3");
        for t in [b"ftyp", b"styp", b"moof", b"sidx", b"moov"] {
            let mut b = vec![0, 0, 0, 24];
            b.extend_from_slice(t);
            b.extend([0u8; 16]);
            assert!(is_media(&b), "{}", String::from_utf8_lossy(t));
        }
        assert!(is_media(&[0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42]), "WebM");
        assert!(is_media(b"FLV\x01\x05\x00\x00\x00\x09"), "FLV");
        assert!(
            is_media(&[0xFF, 0xF1, 0x50, 0x80, 0x02, 0x1F, 0xFC]),
            "ADTS"
        );
        assert!(is_media(&[0xFF, 0xFB, 0x90, 0x64]), "MP3 frame");
        assert!(is_media(&id3(20)), "MP3 ID3");
    }

    #[test]
    fn rejects_text_and_noise() {
        let html = b"<!DOCTYPE html><html><body>Not found</body></html>";
        let json = br#"{"error": "not found"}"#;
        let text = b"Hello, this is plain text.";
        let noise: Vec<u8> = (0..512u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8 | 0x01)
            .map(|b| if b == 0xFF || b == 0x47 { 0x11 } else { b })
            .collect();
        for (name, bytes) in [
            ("html", &html[..]),
            ("json", &json[..]),
            ("text", &text[..]),
            ("empty", &[][..]),
            ("noise", &noise[..]),
            ("one ts packet", &ts_packets(1)[..]),
        ] {
            assert!(!is_media(bytes), "{name}");
        }
    }

    #[test]
    fn text_start_skips_bom_and_whitespace() {
        assert_eq!(text_start(b"\xEF\xBB\xBF \r\n#EXTM3U"), b"#EXTM3U");
    }
}

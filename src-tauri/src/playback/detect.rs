//! Format detection when Play is chosen (research.md R4, R8): the playback kind, or the
//! failure reason, from the first response. Decisions come from the bytes, never from the
//! address or the Content-Type header. No Tauri types here (constitution Principle V).

use crate::models::playback::{PlaybackFailure, PlaybackKind};
use crate::net::fetch::{FetchError, FetchResponse};
use crate::validation::{dash, hls, sniff};

pub const HLS_TYPE: &str = "application/vnd.apple.mpegurl";

/// A stream the player can play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detected {
    pub kind: PlaybackKind,
    /// Content type the gateway answers resource 0 with.
    pub media_type: &'static str,
    /// Length of a progressive file (from `Content-Length`).
    pub total_len: Option<u64>,
}

/// Stop reading the first response once it is clearly not a manifest (media bytes, or
/// enough of something else). HLS playlists and DASH manifests are read whole, up to the
/// cap, so protection anywhere in them is seen.
pub fn enough_to_decide(bytes: &[u8]) -> bool {
    sniff::enough_to_decide(bytes) && !hls::is_hls(bytes) && !dash::looks_like_mpd(bytes)
}

fn is_mp4_file(b: &[u8]) -> bool {
    b.len() >= 8 && &b[4..8] == b"ftyp"
}

fn is_webm_file(b: &[u8]) -> bool {
    b.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
}

/// The failure for an answer that is not 2xx (research.md R8).
pub fn failure_for_status(status: u16) -> PlaybackFailure {
    match status {
        404 | 410 => PlaybackFailure::NotFound,
        // 401, 403, 451 and every other 4xx: the server will not give it to us.
        400..=499 => PlaybackFailure::Refused,
        // 5xx, and 1xx/3xx answers that cannot be followed: no usable answer.
        _ => PlaybackFailure::NoAnswer,
    }
}

/// The failure for a request that produced no answer (research.md R8).
pub fn failure_for_error(error: FetchError) -> PlaybackFailure {
    match error {
        FetchError::Blocked => PlaybackFailure::BlockedAddress,
        // An address that cannot be requested at all: nothing on a server to find.
        FetchError::InvalidAddress => PlaybackFailure::NotFound,
        FetchError::TooManyRedirects => PlaybackFailure::Refused,
        // 007 research.md R12: a name that isn't found, or a refused connection, is
        // "couldn't be reached"; only a timeout is "didn't answer in time".
        FetchError::Dns | FetchError::Connect => PlaybackFailure::Unreachable,
        FetchError::Timeout | FetchError::Cancelled => PlaybackFailure::NoAnswer,
    }
}

/// Whether a failed request did not reach any server: a sign of no network (research.md
/// R8 `offline`).
pub fn is_unreachable(error: FetchError) -> bool {
    matches!(error, FetchError::Dns | FetchError::Connect)
}

/// Decide what the first response of the channel address is (research.md R4).
pub fn detect(resp: &FetchResponse) -> Result<Detected, PlaybackFailure> {
    if !(200..300).contains(&resp.status) {
        return Err(failure_for_status(resp.status));
    }
    let body = &resp.body;
    if hls::is_hls(body) {
        if hls::is_protected(body) {
            return Err(PlaybackFailure::Protected);
        }
        if resp.truncated {
            return Err(PlaybackFailure::Unsupported);
        }
        return Ok(Detected {
            kind: PlaybackKind::Hls,
            media_type: HLS_TYPE,
            total_len: None,
        });
    }
    if dash::looks_like_mpd(body) {
        return Err(if dash::is_protected(body) {
            PlaybackFailure::Protected
        } else {
            PlaybackFailure::Unsupported
        });
    }
    let media_type = if is_mp4_file(body) {
        "video/mp4"
    } else if is_webm_file(body) {
        "video/webm"
    } else {
        return Err(PlaybackFailure::Unsupported);
    };
    // An endless or unrangeable file cannot be served as bounded answers (research.md R3).
    let ranges = resp
        .accept_ranges
        .as_deref()
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("bytes"));
    match resp.content_length {
        Some(len) if ranges && len > 0 && resp.status == 200 => Ok(Detected {
            kind: PlaybackKind::Progressive,
            media_type,
            total_len: Some(len),
        }),
        _ => Err(PlaybackFailure::Unsupported),
    }
}

// 005 T017 — the success paths of detection.
#[cfg(test)]
mod tests {
    use std::path::Path;

    use url::Url;

    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/media/");
        std::fs::read(Path::new(dir).join(name)).unwrap()
    }

    fn response(body: Vec<u8>, ranges: bool, len: Option<u64>) -> FetchResponse {
        FetchResponse {
            status: 200,
            final_url: Url::parse("https://a.example.com/x").unwrap(),
            body,
            truncated: false,
            first_byte_at: None,
            content_type: None,
            etag: None,
            last_modified: None,
            content_length: len,
            content_range: None,
            accept_ranges: ranges.then(|| "bytes".to_owned()),
        }
    }

    #[test]
    fn hls_master_and_media_playlists_are_hls() {
        for name in ["hls_master.m3u8", "hls_media.m3u8", "hls_aes128.m3u8"] {
            let d = detect(&response(fixture(name), false, None)).unwrap();
            assert_eq!(d.kind, PlaybackKind::Hls, "{name}");
            assert_eq!(d.media_type, HLS_TYPE);
        }
    }

    #[test]
    fn a_truncated_playlist_is_unsupported() {
        let mut r = response(fixture("hls_media.m3u8"), false, None);
        r.truncated = true;
        assert_eq!(detect(&r), Err(PlaybackFailure::Unsupported));
    }

    #[test]
    fn rangeable_mp4_and_webm_files_are_progressive() {
        let d = detect(&response(fixture("fmp4_init.bin"), true, Some(5_000_000))).unwrap();
        assert_eq!(
            d,
            Detected {
                kind: PlaybackKind::Progressive,
                media_type: "video/mp4",
                total_len: Some(5_000_000),
            }
        );
        let d = detect(&response(fixture("webm_header.bin"), true, Some(1_000))).unwrap();
        assert_eq!(d.media_type, "video/webm");
    }

    #[test]
    fn files_without_ranges_or_length_are_unsupported() {
        for (ranges, len) in [(false, Some(1_000)), (true, None), (true, Some(0))] {
            assert_eq!(
                detect(&response(fixture("fmp4_init.bin"), ranges, len)),
                Err(PlaybackFailure::Unsupported),
                "ranges={ranges} len={len:?}"
            );
        }
    }

    #[test]
    fn reading_stops_early_for_media_but_not_for_playlists() {
        assert!(enough_to_decide(&fixture("ts_two_packets.bin")));
        assert!(!enough_to_decide(b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n"));
    }

    // 005 T032 — failure detection and mapping (research.md R4, R8).

    #[test]
    fn dash_is_unsupported_or_protected() {
        assert_eq!(
            detect(&response(fixture("dash_plain.mpd"), false, None)),
            Err(PlaybackFailure::Unsupported)
        );
        assert_eq!(
            detect(&response(fixture("dash_drm.mpd"), false, None)),
            Err(PlaybackFailure::Protected)
        );
        // A manifest is read past the sniff size, so protection late in it is seen.
        let mut long =
            b"<?xml version=\"1.0\"?>\n<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\">\n".to_vec();
        long.extend(b"<!-- padding -->\n".repeat(400));
        assert!(!enough_to_decide(&long));
        long.extend(b"<Period><AdaptationSet><ContentProtection/></AdaptationSet></Period></MPD>");
        assert_eq!(
            detect(&response(long, false, None)),
            Err(PlaybackFailure::Protected)
        );
    }

    #[test]
    fn protected_hls_is_protected() {
        assert_eq!(
            detect(&response(fixture("hls_widevine.m3u8"), false, None)),
            Err(PlaybackFailure::Protected)
        );
        let sample_aes: &[u8] =
            b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"k\"\n#EXTINF:6,\na.ts\n";
        assert_eq!(
            detect(&response(sample_aes.to_vec(), false, None)),
            Err(PlaybackFailure::Protected)
        );
        let fairplay: &[u8] = b"#EXTM3U\n#EXT-X-SESSION-KEY:METHOD=AES-128,URI=\"skd://x\",KEYFORMAT=\"com.apple.streamingkeydelivery\"\n#EXT-X-STREAM-INF:BANDWIDTH=1\nv.m3u8\n";
        assert_eq!(
            detect(&response(fairplay.to_vec(), false, None)),
            Err(PlaybackFailure::Protected)
        );
        // Plain AES-128 plays.
        assert!(detect(&response(fixture("hls_aes128.m3u8"), false, None)).is_ok());
    }

    #[test]
    fn transport_streams_pages_and_unknown_bytes_are_unsupported() {
        for body in [
            fixture("ts_two_packets.bin"),
            fixture("page.html"),
            fixture("aac_adts.bin"),
            b"hello, world".to_vec(),
            Vec::new(),
        ] {
            assert_eq!(
                detect(&response(body, true, Some(1_000))),
                Err(PlaybackFailure::Unsupported)
            );
        }
    }

    #[test]
    fn statuses_map_to_reasons() {
        use PlaybackFailure::*;
        for (status, reason) in [
            (401, Refused),
            (403, Refused),
            (451, Refused),
            (400, Refused),
            (429, Refused),
            (404, NotFound),
            (410, NotFound),
            (500, NoAnswer),
            (502, NoAnswer),
            (503, NoAnswer),
            (304, NoAnswer),
        ] {
            assert_eq!(failure_for_status(status), reason, "{status}");
            let mut r = response(fixture("hls_media.m3u8"), false, None);
            r.status = status;
            assert_eq!(detect(&r), Err(reason), "{status}");
        }
    }

    #[test]
    fn fetch_errors_map_to_reasons() {
        use PlaybackFailure::*;
        for (error, reason) in [
            (FetchError::Blocked, BlockedAddress),
            (FetchError::Dns, Unreachable),
            (FetchError::Connect, Unreachable),
            (FetchError::Timeout, NoAnswer),
            (FetchError::InvalidAddress, NotFound),
            (FetchError::TooManyRedirects, Refused),
        ] {
            assert_eq!(failure_for_error(error), reason, "{error:?}");
        }
        assert!(is_unreachable(FetchError::Dns));
        assert!(is_unreachable(FetchError::Connect));
        assert!(!is_unreachable(FetchError::Timeout));
        assert!(!is_unreachable(FetchError::Blocked));
    }
}

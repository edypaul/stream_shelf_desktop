//! Plain audio streams (010 research.md R5): finding and parsing MP3 (MPEG audio) and
//! ADTS-AAC frames, and the ID3 tag that times a packed-audio segment for the player.
//! No I/O and no Tauri types (constitution Principle V).

use crate::validation::sniff::id3_len;

/// How far past an optional leading ID3 tag the first frame is looked for.
pub const AUDIO_SEARCH: usize = 8 * 1024;

/// Consecutive frames that must parse, one right after another, before a stream counts as
/// audio: one frame header alone is too easy to find by chance.
const FRAMES_TO_SYNC: usize = 3;

/// The two framings of plain audio streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFormat {
    /// MPEG audio, layers I–III (MP3 and MP2).
    Mpeg,
    /// AAC in ADTS framing.
    Adts,
}

impl AudioFormat {
    /// Content type of the packed-audio segments.
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Mpeg => "audio/mpeg",
            Self::Adts => "audio/aac",
        }
    }
}

/// What one frame header says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    /// The whole frame, header included.
    pub len: usize,
    pub samples: u32,
    pub sample_rate: u32,
    /// Fields that stay the same from frame to frame (version, layer, rate).
    key: u32,
}

const ADTS_RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

/// ADTS: 12-bit sync, layer 00, a known rate and a length that holds the header.
fn adts_frame(b: &[u8]) -> Option<Frame> {
    if b.len() < 7 || b[0] != 0xFF || b[1] & 0xF6 != 0xF0 {
        return None;
    }
    let rate_index = (b[2] >> 2) & 0x0F;
    let sample_rate = *ADTS_RATES.get(rate_index as usize)?;
    let len = ((b[3] as usize & 0x03) << 11) | ((b[4] as usize) << 3) | (b[5] as usize >> 5);
    let header = if b[1] & 0x01 == 0 { 9 } else { 7 };
    if len <= header {
        return None;
    }
    let blocks = u32::from(b[6] & 0x03) + 1;
    Some(Frame {
        len,
        samples: 1024 * blocks,
        sample_rate,
        key: u32::from(rate_index) | 0x100,
    })
}

const BITRATES_V1: [[u32; 15]; 3] = [
    [
        0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
    ],
    [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
    ],
    [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ],
];
const BITRATES_V2: [[u32; 15]; 2] = [
    [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256,
    ],
    [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
];

/// MPEG audio: 11-bit sync, no reserved version, layer, bitrate or rate; "free" bitrate is
/// refused (its length can't be known from the header).
fn mpeg_frame(b: &[u8]) -> Option<Frame> {
    if b.len() < 4 || b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
        return None;
    }
    let version = (b[1] >> 3) & 0x03; // 3 = MPEG-1, 2 = MPEG-2, 0 = MPEG-2.5
    let layer = (b[1] >> 1) & 0x03; // 3 = I, 2 = II, 1 = III
    let bitrate_index = (b[2] >> 4) as usize;
    let rate_index = (b[2] >> 2) & 0x03;
    if version == 1 || layer == 0 || bitrate_index == 0 || bitrate_index == 15 || rate_index == 3 {
        return None;
    }
    let base = [44_100, 48_000, 32_000][rate_index as usize];
    let sample_rate = match version {
        3 => base,
        2 => base / 2,
        _ => base / 4,
    };
    let kbps = if version == 3 {
        BITRATES_V1[(3 - layer) as usize][bitrate_index]
    } else {
        BITRATES_V2[if layer == 3 { 0 } else { 1 }][bitrate_index]
    };
    let bitrate = kbps * 1000;
    let padding = u32::from((b[2] >> 1) & 0x01);
    let (len, samples) = match layer {
        3 => ((12 * bitrate / sample_rate + padding) * 4, 384),
        2 => (144 * bitrate / sample_rate + padding, 1152),
        _ if version == 3 => (144 * bitrate / sample_rate + padding, 1152),
        _ => (72 * bitrate / sample_rate + padding, 576),
    };
    Some(Frame {
        len: len as usize,
        samples,
        sample_rate,
        key: (u32::from(version) << 4) | (u32::from(layer) << 2) | u32::from(rate_index),
    })
}

/// The frame starting at `b`, in `format`.
pub fn frame(b: &[u8], format: AudioFormat) -> Option<Frame> {
    match format {
        AudioFormat::Mpeg => mpeg_frame(b),
        AudioFormat::Adts => adts_frame(b),
    }
}

/// The result of looking for audio frames at the start of a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioSearch {
    /// Frames of this format start at this offset.
    Found(AudioFormat, usize),
    NeedMore,
    NotAudio,
}

/// Whether [`FRAMES_TO_SYNC`] frames of `format` follow one another from `at`: `Some(true)`
/// yes, `Some(false)` no, `None` not enough bytes yet.
fn frames_follow(b: &[u8], at: usize, format: AudioFormat) -> Option<bool> {
    let mut pos = at;
    let mut key = None;
    for _ in 0..FRAMES_TO_SYNC {
        let rest = b.get(pos..).filter(|r| r.len() >= 9)?;
        let Some(f) = frame(rest, format) else {
            return Some(false);
        };
        if *key.get_or_insert(f.key) != f.key {
            return Some(false);
        }
        pos += f.len;
    }
    Some(true)
}

/// Looks for consecutive MP3 or ADTS frames within [`AUDIO_SEARCH`] bytes after an optional
/// ID3 tag. Content decides, never the Content-Type header (R3).
pub fn find(bytes: &[u8]) -> AudioSearch {
    if bytes.len() < 10 && !bytes.is_empty() && bytes.starts_with(&b"ID3"[..bytes.len().min(3)]) {
        return AudioSearch::NeedMore;
    }
    let start = id3_len(bytes).unwrap_or(0);
    if start > crate::playback::ts::PMT_READ_CAP {
        return AudioSearch::NotAudio;
    }
    let limit = start + AUDIO_SEARCH;
    let mut waiting = false;
    for o in start..bytes.len().min(limit) {
        if bytes[o] != 0xFF {
            continue;
        }
        for format in [AudioFormat::Adts, AudioFormat::Mpeg] {
            if frame(&bytes[o..], format).is_none() && bytes.len() - o >= 9 {
                continue;
            }
            match frames_follow(bytes, o, format) {
                Some(true) => return AudioSearch::Found(format, o),
                Some(false) => {}
                None => waiting = true,
            }
        }
        if waiting {
            return AudioSearch::NeedMore;
        }
    }
    if bytes.len() >= limit {
        AudioSearch::NotAudio
    } else {
        AudioSearch::NeedMore
    }
}

/// The owner of the ID3 `PRIV` frame hls.js reads a packed-audio segment's time from.
const TIMESTAMP_OWNER: &[u8] = b"com.apple.streaming.transportStreamTimestamp\0";

fn syncsafe(n: usize) -> [u8; 4] {
    [
        (n >> 21) as u8 & 0x7F,
        (n >> 14) as u8 & 0x7F,
        (n >> 7) as u8 & 0x7F,
        n as u8 & 0x7F,
    ]
}

/// An ID3v2.4 tag holding the segment's start time on the 90 kHz clock (33 bits, R5).
pub fn timestamp_tag(pts: u64) -> Vec<u8> {
    let body_len = TIMESTAMP_OWNER.len() + 8;
    let mut tag = b"ID3\x04\x00\x00".to_vec();
    tag.extend(syncsafe(10 + body_len));
    tag.extend(b"PRIV");
    tag.extend(syncsafe(body_len));
    tag.extend([0, 0]);
    tag.extend(TIMESTAMP_OWNER);
    tag.extend((pts & 0x1_FFFF_FFFF).to_be_bytes());
    tag
}

/// The time an ID3 tag from [`timestamp_tag`] holds, for tests and checks.
pub fn tag_timestamp(tag: &[u8]) -> Option<u64> {
    let at = tag
        .windows(TIMESTAMP_OWNER.len())
        .position(|w| w == TIMESTAMP_OWNER)?
        + TIMESTAMP_OWNER.len();
    let bytes: [u8; 8] = tag.get(at..at + 8)?.try_into().ok()?;
    Some(u64::from_be_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::tsgen::{adts_frame as adts, id3_tag, junk, mpeg_audio_frame};

    fn repeat(frame: &[u8], n: usize) -> Vec<u8> {
        frame.repeat(n)
    }

    #[test]
    fn parses_mp3_and_adts_frame_headers() {
        let mp3 = mpeg_frame(&mpeg_audio_frame(3)).unwrap();
        assert_eq!((mp3.len, mp3.samples, mp3.sample_rate), (417, 1152, 44_100));
        let mp2 = mpeg_frame(&mpeg_audio_frame(2)).unwrap();
        assert_eq!((mp2.len, mp2.samples, mp2.sample_rate), (576, 1152, 48_000));
        let aac = adts_frame(&adts(370)).unwrap();
        assert_eq!((aac.len, aac.samples, aac.sample_rate), (377, 1024, 48_000));
        // Reserved fields and "free" bitrate are refused.
        assert!(
            mpeg_frame(&[0xFF, 0xFB, 0x00, 0x44]).is_none(),
            "free bitrate"
        );
        assert!(
            mpeg_frame(&[0xFF, 0xFB, 0xF0, 0x44]).is_none(),
            "bad bitrate"
        );
        assert!(
            mpeg_frame(&[0xFF, 0xFB, 0x9C, 0x44]).is_none(),
            "reserved rate"
        );
        assert!(
            mpeg_frame(&[0xFF, 0xEB, 0x90, 0x44]).is_none(),
            "reserved version"
        );
    }

    #[test]
    fn finds_audio_after_an_id3_tag_or_junk() {
        let mp3 = repeat(&mpeg_audio_frame(3), 5);
        assert_eq!(find(&mp3), AudioSearch::Found(AudioFormat::Mpeg, 0));
        let aac = repeat(&adts(370), 5);
        assert_eq!(find(&aac), AudioSearch::Found(AudioFormat::Adts, 0));
        let mut tagged = id3_tag(300);
        tagged.extend(&aac);
        assert_eq!(find(&tagged), AudioSearch::Found(AudioFormat::Adts, 310));
        let mut joined = mpeg_audio_frame(3)[100..].to_vec(); // cut frame first
        joined.extend(&mp3);
        assert_eq!(find(&joined), AudioSearch::Found(AudioFormat::Mpeg, 317));
        // Not enough yet, then not audio.
        assert_eq!(find(&mp3[..500]), AudioSearch::NeedMore);
        assert_eq!(find(&junk(20_000)), AudioSearch::NotAudio);
        assert_eq!(find(b"#EXTM3U\n#EXT-X-VERSION:3\n"), AudioSearch::NeedMore);
        // One lone header in noise is not enough.
        let mut lone = junk(5_000);
        lone.extend(mpeg_audio_frame(3));
        lone.extend(junk(5_000));
        assert_eq!(find(&lone), AudioSearch::NotAudio);
    }

    #[test]
    fn the_timestamp_tag_is_an_id3_tag_hls_reads() {
        let tag = timestamp_tag(900_000);
        assert_eq!(&tag[..3], b"ID3");
        assert_eq!(id3_len(&tag), Some(tag.len()));
        assert_eq!(tag_timestamp(&tag), Some(900_000));
        assert_eq!(tag_timestamp(&timestamp_tag(1 << 34)), Some(0), "33 bits");
    }
}

//! TV guides (specs/009-tv-guide): reading XMLTV safely. Bytes or a file go through gzip
//! detection and a counting reader that stops at the unpacked limit, then the streaming
//! parser in [`xmltv`] (research.md R1, R2). No Tauri types here (constitution Principle V).

pub mod names;
pub mod times;
pub mod xmltv;

use std::io::{self, BufReader, Read};
use std::path::Path;

use chrono::{DateTime, Utc};
use flate2::read::MultiGzDecoder;

use crate::models::guide::{GuideError, GuideReport};

const MB: u64 = 1024 * 1024;

/// data-model.md "Constants".
pub const GUIDE_DOWNLOAD_MAX: usize = (100 * MB) as usize;
pub const GUIDE_UNPACKED_MAX: u64 = 500 * MB;
pub const GUIDE_CHANNELS_MAX: usize = 20_000;
pub const GUIDE_PROGRAMMES_MAX: usize = 1_000_000;
pub const WINDOW_BACK_HOURS: i64 = 6;
pub const WINDOW_AHEAD_HOURS: i64 = 72;
pub const GUIDE_REFRESH_AFTER_HOURS: i64 = 12;
pub const TITLE_MAX: usize = 200;
pub const DESCRIPTION_MAX: usize = 1_000;
pub const NAME_MAX: usize = 200;
/// Deepest element nesting accepted; XMLTV needs 3.
pub const DEPTH_MAX: usize = 16;

/// A channel as read from a guide (data-model.md `guide_channels`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideChannel {
    pub channel_id: String,
    pub id_key: String,
    pub display_name: String,
    pub name_key: String,
    pub name_unique: bool,
}

/// A programme as kept from a guide (data-model.md `programmes`). `channel` indexes
/// [`ParsedGuide::channels`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideProgramme {
    pub channel: usize,
    pub start: DateTime<Utc>,
    pub end: Option<DateTime<Utc>>,
    pub title: String,
    pub description: Option<String>,
}

/// Everything one read produced. `report.matched_channels` is filled when it is stored.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedGuide {
    pub attribution: Option<String>,
    pub channels: Vec<GuideChannel>,
    pub programmes: Vec<GuideProgramme>,
    pub report: GuideReport,
}

/// Read a guide held in memory (a download), plain or gzip.
pub fn read_bytes(bytes: &[u8], now: DateTime<Utc>) -> Result<ParsedGuide, GuideError> {
    read_from(bytes, now, GUIDE_UNPACKED_MAX)
}

/// [`read_bytes`] with another unpacked limit (tests use a small one).
#[cfg(test)]
pub(crate) fn read_bytes_with_limit(
    bytes: &[u8],
    now: DateTime<Utc>,
    limit: u64,
) -> Result<ParsedGuide, GuideError> {
    read_from(bytes, now, limit)
}

/// Read a guide file, plain or gzip. Files over [`GUIDE_DOWNLOAD_MAX`] are refused before
/// reading. Only `path` is touched; nothing it names is opened.
pub fn read_file(path: &Path, now: DateTime<Utc>) -> Result<ParsedGuide, GuideError> {
    let len = std::fs::metadata(path)
        .map_err(|_| GuideError::Damaged)?
        .len();
    if len > GUIDE_DOWNLOAD_MAX as u64 {
        return Err(GuideError::TooLarge);
    }
    let file = std::fs::File::open(path).map_err(|_| GuideError::Damaged)?;
    read_from(BufReader::new(file), now, GUIDE_UNPACKED_MAX)
}

fn read_from(
    mut input: impl io::BufRead,
    now: DateTime<Utc>,
    limit: u64,
) -> Result<ParsedGuide, GuideError> {
    let head = input.fill_buf().map_err(|_| GuideError::Damaged)?;
    let gzip = head.starts_with(&[0x1f, 0x8b]);
    let unpacked: Box<dyn Read + '_> = if gzip {
        Box::new(MultiGzDecoder::new(input))
    } else {
        Box::new(input)
    };
    let limited = Limited {
        inner: unpacked,
        left: limit,
    };
    xmltv::parse(BufReader::with_capacity(64 * 1024, limited), now)
}

/// The error a [`Limited`] reader returns once the unpacked limit is reached.
#[derive(Debug)]
pub(crate) struct UnpackedLimit;

impl std::fmt::Display for UnpackedLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("unpacked guide over the limit")
    }
}

impl std::error::Error for UnpackedLimit {}

/// Counts bytes read and fails with [`UnpackedLimit`] past `left`, so a gzip bomb stops at
/// the limit instead of filling memory (research.md R2).
struct Limited<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n as u64 > self.left {
            return Err(io::Error::other(UnpackedLimit));
        }
        self.left -= n as u64;
        Ok(n)
    }
}

/// Whether an I/O error came from the unpacked limit.
pub(crate) fn is_unpacked_limit(err: &io::Error) -> bool {
    err.get_ref().is_some_and(|e| e.is::<UnpackedLimit>())
}

/// One line of text from a guide: control characters removed, runs of whitespace collapsed,
/// trimmed, and at most `max` characters (research.md R11).
pub fn clean(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            space = !out.is_empty();
        } else if !c.is_control() {
            if space {
                out.push(' ');
                space = false;
            }
            out.push(c);
        }
    }
    out.chars().take(max).collect()
}

// 009 T008 (pipeline part).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_collapses_whitespace_and_caps() {
        assert_eq!(clean("  Evening\u{7}\t\n  News  ", 200), "Evening News");
        assert_eq!(clean(&"é".repeat(300), 200).chars().count(), 200);
        assert_eq!(clean("\u{0}\u{1b}", 10), "");
    }

    #[test]
    fn the_unpacked_limit_stops_a_reader() {
        let mut r = Limited {
            inner: &[0u8; 100][..],
            left: 10,
        };
        let mut buf = [0u8; 100];
        let err = r.read(&mut buf).unwrap_err();
        assert!(is_unpacked_limit(&err));
    }
}

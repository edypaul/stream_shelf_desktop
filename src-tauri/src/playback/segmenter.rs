//! Cutting a live stream into segments and writing the rolling live playlist (010 research.md
//! R2 for transport streams, R5 for plain MP3 and ADTS-AAC radio streams).
//!
//! The segmenter is fed bytes as they arrive and keeps at most [`PLAYLIST_SEGMENTS`] finished
//! segments plus the one being filled, so a session holds at most about 36 MB. No I/O and no
//! Tauri types (constitution Principle V).

use std::time::Duration;

/// data-model.md `SEGMENT_TARGET`: a segment is cut at the first random-access picture after
/// this much media time (R2).
pub const SEGMENT_TARGET: Duration = Duration::from_secs(2);

/// data-model.md `SEGMENT_MAX_TIME`: a segment is cut at the next picture start after this
/// much media time even without a random-access picture (R2).
pub const SEGMENT_MAX_TIME: Duration = Duration::from_secs(6);

/// data-model.md `SEGMENT_MAX_BYTES`: a segment is cut when it reaches this size (R2). Above
/// about 24 Mbit/s this comes before [`SEGMENT_TARGET`]; see R2's tradeoff note.
pub const SEGMENT_MAX_BYTES: usize = 6 * 1024 * 1024;

/// data-model.md `PLAYLIST_SEGMENTS`: finished segments listed in the playlist and kept.
pub const PLAYLIST_SEGMENTS: usize = 5;

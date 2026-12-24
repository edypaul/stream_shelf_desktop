//! The live session behind `live_ts` and `live_audio` playback (010 research.md R3, R6): one
//! reader task per session feeds the upstream bytes into the segmenter, and stops on Close,
//! another channel, a stall, the end of the stream, or a player that stopped asking.
//!
//! No Tauri types (constitution Principle V); the gateway reads the playlist and segments
//! from here.

use std::time::Duration;

/// data-model.md `LIVE_IDLE_LIMIT`: no bytes from the server for this long is a stall, and the
/// session records `stream_stopped` (R3).
pub const LIVE_IDLE_LIMIT: Duration = Duration::from_secs(10);

/// data-model.md `PLAYER_IDLE_LIMIT`: no playlist request from the player for this long stops
/// the reader, because the window went away (R3).
pub const PLAYER_IDLE_LIMIT: Duration = Duration::from_secs(20);

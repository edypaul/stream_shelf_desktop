-- 0005_playback: playback history for Recently Played
-- (see specs/005-channel-playback/data-model.md `PlaybackHistory`). Additive only.
-- Keyed by stream key, with no foreign key to `channels`, so entries survive source
-- removal (FR-021). Rows are written only while Keep playback history is on, and pruned to
-- the newest 200 after each write.

CREATE TABLE playback_history (
    stream_key     TEXT PRIMARY KEY NOT NULL,
    channel_name   TEXT NOT NULL CHECK (length(channel_name) BETWEEN 1 AND 200),
    last_played_at TEXT NOT NULL
) STRICT;

CREATE INDEX playback_history_recent ON playback_history (last_played_at DESC);

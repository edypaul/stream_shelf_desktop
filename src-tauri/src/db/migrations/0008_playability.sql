-- 0008_playability (specs/010-mpegts-playback data-model.md): why a channel whose check
-- passed can't be played in the built-in player. NULL means playable or not yet judged by a
-- check from this version. The upgrade adds the column and nothing else (FR-016).
ALTER TABLE channels ADD COLUMN cannot_play TEXT;

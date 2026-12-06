-- 0006_playlists (specs/006 data-model.md "Migration `0006_playlists`"): playlists gain a
-- case-insensitive name key; entries are keyed by stream instead of channel ID, with a saved
-- copy of the channel's details. Entry IDs are filled by the Rust hook that runs after this
-- script (`db::playlists::fill_entry_ids`); until then they hold the stream key, which is
-- already unique per playlist.

-- 1. Playlist.nameKey.
ALTER TABLE playlists ADD COLUMN name_key TEXT NOT NULL DEFAULT '';
UPDATE playlists SET name_key = lower(trim(name));
CREATE UNIQUE INDEX playlists_name_key ON playlists (name_key);

-- 2. PlaylistEntry. No foreign key to channels: entries outlive their channels.
CREATE TABLE playlist_entries (
    playlist_id  TEXT NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    stream_key   TEXT NOT NULL,
    entry_id     TEXT NOT NULL,
    position     INTEGER NOT NULL CHECK (position >= 0),
    name         TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    stream_url   TEXT NOT NULL,
    logo_url     TEXT,
    country_code TEXT,
    languages    TEXT NOT NULL DEFAULT '[]',
    genres       TEXT NOT NULL DEFAULT '[]',
    source_name  TEXT,
    channel_id   TEXT,
    added_at     TEXT NOT NULL,
    PRIMARY KEY (playlist_id, stream_key)
) STRICT;

CREATE INDEX playlist_entries_order ON playlist_entries (playlist_id, position);
CREATE UNIQUE INDEX playlist_entries_entry ON playlist_entries (playlist_id, entry_id);

-- 3. Copy old rows whose channel still exists, one per stream (lowest old position wins),
--    renumbered densely in old order. Rows whose channel is gone are dropped.
INSERT INTO playlist_entries (playlist_id, stream_key, entry_id, position, name, stream_url,
                              logo_url, country_code, languages, genres, source_name,
                              channel_id, added_at)
SELECT playlist_id, stream_key, stream_key,
       row_number() OVER (PARTITION BY playlist_id ORDER BY old_position, channel_id) - 1,
       name, stream_url, logo_url, country_code, languages, genres, source_name, channel_id,
       added_at
FROM (
    SELECT pc.playlist_id, c.stream_key, pc.position AS old_position, pc.channel_id,
           substr(c.name, 1, 200) AS name, c.stream_url, c.logo_url, c.country_code,
           (SELECT json_group_array(language)
              FROM (SELECT language FROM channel_languages
                     WHERE channel_id = c.id ORDER BY language)) AS languages,
           (SELECT json_group_array(genre)
              FROM (SELECT genre FROM channel_genres
                     WHERE channel_id = c.id ORDER BY genre)) AS genres,
           s.display_name AS source_name, pc.added_at,
           row_number() OVER (PARTITION BY pc.playlist_id, c.stream_key
                              ORDER BY pc.position, pc.channel_id) AS nth
    FROM playlist_channels pc
    JOIN channels c ON c.id = pc.channel_id
    JOIN sources s ON s.id = c.source_id
)
WHERE nth = 1;

-- 4. The old table and its index.
DROP INDEX idx_playlist_channels_order;
DROP TABLE playlist_channels;

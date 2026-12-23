-- 0007_tv_guide (specs/009-tv-guide data-model.md): guide sources the user adds, their
-- channels and the programmes kept in the window; and the guide address a playlist names.

-- 1. guide_sources. `location` is a file name or the full web address (never sent to the
--    interface, never logged).
CREATE TABLE guide_sources (
    id             TEXT PRIMARY KEY NOT NULL,
    name           TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    kind           TEXT NOT NULL CHECK (kind IN ('file', 'web')),
    location       TEXT NOT NULL,
    attribution    TEXT CHECK (attribution IS NULL OR length(attribution) <= 200),
    enabled        INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    added_at       TEXT NOT NULL,
    last_read_at   TEXT,
    last_report    TEXT,
    last_error     TEXT,
    last_error_at  TEXT,
    etag           TEXT,
    last_modified  TEXT
) STRICT;

CREATE INDEX guide_sources_added ON guide_sources (added_at, id);

-- 2. guide_channels.
CREATE TABLE guide_channels (
    id            INTEGER PRIMARY KEY,
    guide_id      TEXT NOT NULL REFERENCES guide_sources (id) ON DELETE CASCADE,
    channel_id    TEXT NOT NULL CHECK (length(channel_id) BETWEEN 1 AND 200),
    id_key        TEXT NOT NULL,
    display_name  TEXT NOT NULL CHECK (length(display_name) <= 200),
    name_key      TEXT NOT NULL,
    name_unique   INTEGER NOT NULL CHECK (name_unique IN (0, 1))
) STRICT;

CREATE UNIQUE INDEX guide_channels_id_key ON guide_channels (guide_id, id_key);
CREATE INDEX guide_channels_name_key ON guide_channels (guide_id, name_key);
CREATE INDEX guide_channels_id_key_any ON guide_channels (id_key);
CREATE INDEX guide_channels_name_key_any ON guide_channels (name_key);

-- 3. programmes, only inside the window (6 hours back, 3 days ahead).
CREATE TABLE programmes (
    guide_channel_id  INTEGER NOT NULL REFERENCES guide_channels (id) ON DELETE CASCADE,
    start_at          TEXT NOT NULL,
    end_at            TEXT,
    title             TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    description       TEXT CHECK (description IS NULL OR length(description) <= 1000)
) STRICT;

CREATE INDEX programmes_by_channel ON programmes (guide_channel_id, start_at);
CREATE INDEX programmes_by_end ON programmes (end_at);

-- 4. sources.guide_url: the playlist header's guide address, after the address rules.
ALTER TABLE sources ADD COLUMN guide_url TEXT;

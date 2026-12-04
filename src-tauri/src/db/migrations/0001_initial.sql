-- 0001_initial: all StreamShelf tables (see specs/001-desktop-foundation/data-model.md).
-- Only `settings` is used in Phase 1; the rest are structure-only for later phases.
-- Timestamps are ISO-8601 UTC TEXT; booleans are INTEGER 0/1.

CREATE TABLE settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL,              -- JSON-encoded value
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE sources (
    id             TEXT PRIMARY KEY NOT NULL,
    display_name   TEXT NOT NULL,
    location       TEXT NOT NULL,
    format         TEXT NOT NULL CHECK (format IN ('m3u', 'json', 'user_m3u')),
    refresh_policy TEXT,                   -- JSON
    attribution    TEXT,
    terms_url      TEXT,
    enabled        INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
) STRICT;

CREATE TABLE channels (
    id              TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    original_name   TEXT NOT NULL,
    stream_url      TEXT NOT NULL,
    logo_url        TEXT,
    country_code    TEXT,
    country_name    TEXT,
    group_title     TEXT,
    source_id       TEXT NOT NULL REFERENCES sources (id) ON DELETE RESTRICT,
    source_url      TEXT,
    epg_id          TEXT,
    health_status   TEXT NOT NULL DEFAULT 'unknown'
                    CHECK (health_status IN ('unknown', 'checking', 'healthy', 'degraded', 'unavailable')),
    last_checked_at TEXT,
    last_error      TEXT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
) STRICT;

CREATE INDEX idx_channels_name ON channels (name);
CREATE INDEX idx_channels_country_code ON channels (country_code);
CREATE INDEX idx_channels_health_status ON channels (health_status);
CREATE INDEX idx_channels_source_id ON channels (source_id);

CREATE TABLE channel_languages (
    channel_id TEXT NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    language   TEXT NOT NULL,
    PRIMARY KEY (channel_id, language)
) STRICT;

CREATE INDEX idx_channel_languages_language ON channel_languages (language);

CREATE TABLE channel_genres (
    channel_id TEXT NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    genre      TEXT NOT NULL,
    PRIMARY KEY (channel_id, genre)
) STRICT;

CREATE INDEX idx_channel_genres_genre ON channel_genres (genre);

CREATE TABLE playlists (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;

-- channel_id intentionally has NO foreign key: entries must survive a channel
-- disappearing from all sources (unresolved playlist item).
CREATE TABLE playlist_channels (
    playlist_id         TEXT NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    channel_id          TEXT NOT NULL,
    position            INTEGER NOT NULL,
    snapshot_name       TEXT,
    snapshot_stream_url TEXT,
    added_at            TEXT NOT NULL,
    PRIMARY KEY (playlist_id, channel_id)
) STRICT;

CREATE INDEX idx_playlist_channels_order ON playlist_channels (playlist_id, position);

CREATE TABLE health_checks (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id  TEXT NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    checked_at  TEXT NOT NULL,
    status      TEXT NOT NULL
                CHECK (status IN ('unknown', 'checking', 'healthy', 'degraded', 'unavailable')),
    stage       TEXT,
    error       TEXT,
    duration_ms INTEGER
) STRICT;

CREATE INDEX idx_health_checks_channel_time ON health_checks (channel_id, checked_at);

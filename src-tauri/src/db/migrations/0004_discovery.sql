-- 0004_discovery: derived columns for Discover and the logo cache
-- (see specs/004-discovery-experience/data-model.md). Additive only; existing rows are kept.
-- `search_text`, `sort_name` and `is_primary` are back-filled by the Rust hook that runs in
-- the same transaction (research.md R9).

ALTER TABLE channels ADD COLUMN is_primary   INTEGER NOT NULL DEFAULT 0 CHECK (is_primary IN (0, 1));
ALTER TABLE channels ADD COLUMN search_text  TEXT NOT NULL DEFAULT '';
ALTER TABLE channels ADD COLUMN sort_name    TEXT NOT NULL DEFAULT '';
ALTER TABLE channels ADD COLUMN recent_ok    INTEGER NOT NULL DEFAULT 0 CHECK (recent_ok >= 0);
ALTER TABLE channels ADD COLUMN recent_total INTEGER NOT NULL DEFAULT 0
    CHECK (recent_total >= recent_ok);

UPDATE channels SET
    recent_ok = (SELECT count(*) FROM health_checks h
                 WHERE h.channel_id = channels.id AND h.status IN ('healthy', 'degraded')),
    recent_total = (SELECT count(*) FROM health_checks h WHERE h.channel_id = channels.id);

CREATE INDEX idx_channels_primary_sort    ON channels (is_primary, sort_name, id);
CREATE INDEX idx_channels_primary_health  ON channels (is_primary, health_status);
CREATE INDEX idx_channels_primary_created ON channels (is_primary, created_at, id);
CREATE INDEX idx_channels_primary_country ON channels (is_primary, country_code);

CREATE TABLE logo_cache (
    url_hash     TEXT PRIMARY KEY NOT NULL,
    format       TEXT CHECK (format IN ('png', 'jpeg', 'gif', 'webp', 'ico')),
    bytes        INTEGER NOT NULL DEFAULT 0 CHECK (bytes BETWEEN 0 AND 1048576),
    fetched_at   TEXT,
    last_used_at TEXT NOT NULL,
    failed_until TEXT
) STRICT;
CREATE INDEX idx_logo_cache_used ON logo_cache (last_used_at);

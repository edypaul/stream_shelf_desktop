-- 0003_scan_lifecycle: stream checks, scheduling, web catalogs and scan history
-- (see specs/003-stream-validation-scan/data-model.md). Additive only; existing rows are kept.

ALTER TABLE channels ADD COLUMN consecutive_failures INTEGER NOT NULL DEFAULT 0;
ALTER TABLE channels ADD COLUMN failure_kind TEXT
    CHECK (failure_kind IN ('temporary', 'confirmed'));
CREATE INDEX idx_channels_source_health
    ON channels (source_id, health_status, name COLLATE NOCASE, id);

ALTER TABLE health_checks ADD COLUMN failure_kind TEXT
    CHECK (failure_kind IN ('temporary', 'confirmed'));

ALTER TABLE sources ADD COLUMN catalog_etag          TEXT;
ALTER TABLE sources ADD COLUMN catalog_last_modified TEXT;
ALTER TABLE sources ADD COLUMN last_refresh_at       TEXT;
ALTER TABLE sources ADD COLUMN last_refresh_error    TEXT;
ALTER TABLE sources ADD COLUMN last_refresh_error_at TEXT;
CREATE UNIQUE INDEX idx_sources_web_location ON sources (location) WHERE format = 'm3u';

CREATE TABLE scans (
    id                 INTEGER PRIMARY KEY,
    started_at         TEXT NOT NULL,
    ended_at           TEXT,
    trigger            TEXT NOT NULL CHECK (trigger IN ('startup', 'manual')),
    outcome            TEXT NOT NULL
                       CHECK (outcome IN ('running', 'finished', 'stopped', 'offline', 'failed')),
    checked            INTEGER NOT NULL DEFAULT 0,
    healthy            INTEGER NOT NULL DEFAULT 0,
    degraded           INTEGER NOT NULL DEFAULT 0,
    unavailable        INTEGER NOT NULL DEFAULT 0,
    catalogs_refreshed INTEGER NOT NULL DEFAULT 0,
    catalogs_failed    INTEGER NOT NULL DEFAULT 0
) STRICT;

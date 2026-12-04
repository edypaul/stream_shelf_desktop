-- 0002_catalog_ingestion: columns and indexes for importing playlist files
-- (see specs/002-catalog-ingestion/data-model.md). Additive only; existing rows are kept.

ALTER TABLE sources  ADD COLUMN last_imported_at TEXT;
ALTER TABLE sources  ADD COLUMN last_report      TEXT;              -- JSON ImportReport
ALTER TABLE channels ADD COLUMN stream_key       TEXT NOT NULL DEFAULT '';
ALTER TABLE channels ADD COLUMN quality          TEXT;              -- e.g. 'HD', '1080p'
ALTER TABLE channels ADD COLUMN notes            TEXT NOT NULL DEFAULT '[]'; -- JSON string[]
ALTER TABLE channels ADD COLUMN meta_hash        TEXT NOT NULL DEFAULT '';

CREATE INDEX idx_channels_stream_key  ON channels (stream_key);
CREATE INDEX idx_channels_source_name ON channels (source_id, name COLLATE NOCASE, id);

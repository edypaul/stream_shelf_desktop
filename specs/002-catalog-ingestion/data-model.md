# Data Model: Catalog Ingestion (002)

Builds on [001 data-model.md](../001-desktop-foundation/data-model.md). The tables `sources`,
`channels`, `channel_languages` and `channel_genres` already exist (migration `0001_initial`).
Migration **`0002_catalog_ingestion`** adds the columns and indexes below. The schema version
goes from 1 to 2, and existing rows are preserved: Phase 1 users have no sources or channels, and
settings are untouched.

## Migration 0002_catalog_ingestion

```sql
ALTER TABLE sources  ADD COLUMN last_imported_at TEXT;
ALTER TABLE sources  ADD COLUMN last_report      TEXT;              -- JSON ImportReport
ALTER TABLE channels ADD COLUMN stream_key       TEXT NOT NULL DEFAULT '';
ALTER TABLE channels ADD COLUMN quality          TEXT;              -- e.g. 'HD', '1080p'
ALTER TABLE channels ADD COLUMN notes            TEXT NOT NULL DEFAULT '[]'; -- JSON string[]
ALTER TABLE channels ADD COLUMN meta_hash        TEXT NOT NULL DEFAULT '';

CREATE INDEX idx_channels_stream_key  ON channels (stream_key);
CREATE INDEX idx_channels_source_name ON channels (source_id, name COLLATE NOCASE, id);
```

`ALTER TABLE … ADD COLUMN` keeps the existing `STRICT` and `CHECK` definitions. The upgrade test
(001's `upgrade_with_extra_migration_preserves_existing_rows` pattern) is extended to cover a
v1 → v2 upgrade with existing settings.

## Source

| Field | Column | Rules |
|---|---|---|
| id | `id` | `src_` + UUID v4 (simple form); immutable |
| displayName | `display_name` | 1–80 chars after trimming (FR-022). Defaults to the file stem, made unique with ` (2)`, ` (3)`, … |
| fileName | `location` | Original file name only, never a folder path (FR-027). At most 255 characters |
| format | `format` | `user_m3u` in this phase |
| attribution | `attribution` | `"Imported from <fileName>"` |
| termsUrl | `terms_url` | `NULL` for user files. Catalog providers (Phase 3) must set it (Principle I) |
| enabled | `enabled` | Default 1 (FR-024) |
| createdAt / updatedAt | `created_at`, `updated_at` | ISO-8601 UTC |
| lastImportedAt | `last_imported_at` | Set on every successful import or update |
| lastReport | `last_report` | JSON `ImportReport`, replaced on each import or update (FR-007) |
| channelCount | derived | `COUNT(*)` of its channels. Not stored |

**Lifecycle**:
1. **Added**: a successful first import creates the source and its channels in one transaction.
   A rejected file creates nothing.
2. **Updated**: the source and its channels are changed in place.
3. **Renamed**: changes `display_name` only.
4. **Switched off or on**: changes `enabled` only.
5. **Removed**: deletes its channels, then the source, in one transaction (FR-025).

## Channel

| Field | Column | Rules |
|---|---|---|
| id | `id` | `ch_` + first 32 hex of SHA-256(`source_id` + `\n` + `stream_key`) (research R5) |
| name | `name` | Cleaned name (R6); never empty |
| originalName | `original_name` | Title as supplied, with invalid bytes replaced by U+FFFD (FR-012); ≤ 512 chars |
| streamUrl | `stream_url` | Trimmed original string; http/https only, no credentials, ≤ 2,048 chars. Never sent to the UI or logs |
| streamKey | `stream_key` | Normalized URL without its fragment (R4); used for duplicates and cross-source sameness |
| logoUrl | `logo_url` | http/https only, else `NULL` (FR-016); ≤ 2,048 chars |
| countryCode / countryName | `country_code`, `country_name` | ISO 3166-1 alpha-2 + English name, or both `NULL` (FR-013) |
| groupTitle | `group_title` | Raw `group-title` / `#EXTGRP`; ≤ 512 chars |
| epgId | `epg_id` | Raw `tvg-id`; ≤ 512 chars |
| quality | `quality` | One of `SD HD FHD UHD 4K 480p 576p 720p 1080p 2160p`, or `NULL` |
| notes | `notes` | JSON array of known notes: `"Geo-blocked"`, `"Not 24/7"` |
| sourceId / sourceUrl | `source_id`, `source_url` | Owning source; `source_url` = source file name (Principle I attribution) |
| healthStatus | `health_status` | Always `unknown` when created in Phase 2 (FR-009). Preserved on update |
| lastCheckedAt / lastError | unchanged | `NULL` in Phase 2. Preserved on update |
| metaHash | `meta_hash` | SHA-256 of the canonical tuple (name, original name, stream URL, logo, country, group, EPG ID, quality, notes, languages, genres). Used to decide updated vs unchanged |
| createdAt / updatedAt | | `created_at` is set once. `updated_at` changes only when `meta_hash` changes (FR-023) |

**Languages** (`channel_languages`): rows of `(channel_id, language)`. The language is an ISO
639-1 code, or a 639-2/T code where no 639-1 code exists. Order is not stored; the UI sorts by
English name.

**Genres** (`channel_genres`): rows of `(channel_id, genre)`, where the genre is one of `news`,
`sports`, `movies`, `entertainment`, `kids`, `music`, `documentary`, `general` or `other`. Every
channel has at least one genre (`other` when there is no group).

## ImportReport (JSON in `sources.last_report`, returned by commands)

| Field | Type | Meaning |
|---|---|---|
| importedAt | string | ISO-8601 UTC |
| fileName | string | File that was read |
| totalEntries | number | Entries found (valid + skipped + combined duplicates) |
| added / updated / unchanged / removed | number | Diff against the source's previous channels. A first import has only `added` |
| duplicatesCombined | number | Entries merged into an earlier entry with the same `stream_key` |
| skipped | `{ reason: SkipReason; count: number }[]` | Totals per reason. Reasons with a count of 0 are omitted |
| skippedEntries | `{ line: number; reason: SkipReason }[]` | First 200 skipped entries in file order |
| skippedEntriesTruncated | boolean | `true` when more than 200 entries were skipped |
| replacedCharacters | number | Invalid byte sequences replaced with U+FFFD |

`SkipReason`: `missing_stream_url | unsupported_scheme | invalid_url | url_has_credentials |
field_too_long`.

**Invariant**: `totalEntries = added + updated + unchanged + Σ skipped.count + duplicatesCombined`.
`removed` is not part of this sum.

## Parsing intermediate types (Rust only, not persisted)

- **`RawEntry { line, title, attrs: Vec<(String, String)>, group, url }`**: the M3U reader's
  output (R1).
- **`ParsedCatalog { channels: Vec<NewChannel>, report_counts, skipped_entries, total_entries,
  replaced_characters }`**: the output of the pure parse and normalize step (R9).

## Validation rules summary

| Rule | Source |
|---|---|
| File ≤ 20 MiB, ≤ 50,000 entries, text not binary, ≥ 1 valid entry, otherwise the whole file is rejected | FR-003, R3 |
| URL: http/https with a host, no userinfo, ≤ 2,048 chars | FR-004/005, R4 |
| Name, title or attribute > 512 chars causes `field_too_long` (`tvg-logo` is exempt; it follows the logo rule below) | FR-004 |
| Display name 1–80 chars after trimming | FR-022 |
| Logo URL invalid or > 2,048 chars → dropped, entry kept | FR-016 |
| Unknown country or language → dropped | FR-013/014 |

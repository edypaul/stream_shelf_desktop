# Data Model: Desktop Foundation (001)

Storage: one SQLite file `%APPDATA%\dev.streamshelf.desktop\streamshelf.db`.
Schema version: `PRAGMA user_version` (see [research.md](research.md) R3/R4).
Conventions: timestamps are ISO-8601 UTC `TEXT` (`2026-12-03T12:00:00Z`); booleans are
`INTEGER` 0/1; IDs are `TEXT` unless noted; `PRAGMA foreign_keys = ON` on every connection.

Migration `0001_initial` creates **all** tables below. Only `settings` is read/written in this
phase; the others are structure-only for later phases (spec FR-013).

## settings *(used in Phase 1)*

| Column | Type | Rules |
|---|---|---|
| `key` | TEXT PK | One of the known setting keys |
| `value` | TEXT NOT NULL | JSON-encoded value |
| `updated_at` | TEXT NOT NULL | Set on every write |

### Settings (domain object, Rust source of truth)

| Field (TS / JSON) | Key | Type | Default | Validation |
|---|---|---|---|---|
| `scanOnStartup` | `scan_on_startup` | bool | `true` | — |
| `cacheTtlHours` | `cache_ttl_hours` | integer | `24` | 1–168 |
| `maxConcurrentChecks` | `max_concurrent_checks` | integer | `8` | 1–32 |
| `networkTimeoutSecs` | `network_timeout_secs` | integer | `10` | 2–60 |
| `keepPlaybackHistory` | `keep_playback_history` | bool | `true` | — |

Rules:
- Missing key or stored value that fails to parse/validate → default for that key only.
- Update = validate full merged object → write changed keys in one transaction (atomic).
- Reset = write all defaults in one transaction.

## AppStatus *(computed, not stored)*

| Field | Type | Notes |
|---|---|---|
| `appVersion` | string | From package metadata |
| `schemaVersion` | number \| null | `user_version`; null if store could not be opened |
| `supportedSchemaVersion` | number | Highest embedded migration |
| `dataStore` | `{ state: "ready" }` \| `{ state: "error", code, message }` | codes: `data_store_corrupt`, `data_store_too_new`, `data_dir_unwritable`, `migration_failed` |
| `dataDir` | string | Absolute path of the data folder |

State transitions (per launch): `initializing → ready` or `initializing → error`.
There is no transition out of `error` without restarting the app.

## Structure-only tables (later phases)

### sources

| Column | Type | Rules |
|---|---|---|
| `id` | TEXT PK | Stable provider ID |
| `display_name` | TEXT NOT NULL | |
| `location` | TEXT NOT NULL | Catalog URL or local path |
| `format` | TEXT NOT NULL | CHECK in (`m3u`, `json`, `user_m3u`) |
| `refresh_policy` | TEXT | JSON |
| `attribution` | TEXT | |
| `terms_url` | TEXT | |
| `enabled` | INTEGER NOT NULL DEFAULT 1 | |
| `created_at`, `updated_at` | TEXT NOT NULL | |

### channels

| Column | Type | Rules |
|---|---|---|
| `id` | TEXT PK | Stable ID (derivation defined in Phase 2) |
| `name` | TEXT NOT NULL | Clean display name |
| `original_name` | TEXT NOT NULL | As supplied by source |
| `stream_url` | TEXT NOT NULL | |
| `logo_url` | TEXT | |
| `country_code` | TEXT | ISO 3166-1 alpha-2 |
| `country_name` | TEXT | |
| `group_title` | TEXT | |
| `source_id` | TEXT NOT NULL | FK → `sources.id` ON DELETE RESTRICT |
| `source_url` | TEXT | |
| `epg_id` | TEXT | |
| `health_status` | TEXT NOT NULL DEFAULT `unknown` | CHECK in (`unknown`, `checking`, `healthy`, `degraded`, `unavailable`) |
| `last_checked_at` | TEXT | |
| `last_error` | TEXT | Safe, user-readable |
| `created_at`, `updated_at` | TEXT NOT NULL | |

Indexes: `name`, `country_code`, `health_status`, `source_id`.

### channel_languages / channel_genres

| Column | Type | Rules |
|---|---|---|
| `channel_id` | TEXT NOT NULL | FK → `channels.id` ON DELETE CASCADE |
| `language` / `genre` | TEXT NOT NULL | |

Primary key: (`channel_id`, `language`) / (`channel_id`, `genre`). Index on `language` / `genre`.

### playlists

| Column | Type | Rules |
|---|---|---|
| `id` | TEXT PK | |
| `name` | TEXT NOT NULL | |
| `description` | TEXT NOT NULL DEFAULT '' | |
| `created_at`, `updated_at` | TEXT NOT NULL | |

### playlist_channels

| Column | Type | Rules |
|---|---|---|
| `playlist_id` | TEXT NOT NULL | FK → `playlists.id` ON DELETE CASCADE |
| `channel_id` | TEXT NOT NULL | **No FK** — entry must survive channel loss (unresolved item) |
| `position` | INTEGER NOT NULL | 0-based order |
| `snapshot_name` | TEXT | Name at time of adding, for unresolved repair |
| `snapshot_stream_url` | TEXT | |
| `added_at` | TEXT NOT NULL | |

Primary key: (`playlist_id`, `channel_id`). Index: (`playlist_id`, `position`).

### health_checks

| Column | Type | Rules |
|---|---|---|
| `id` | INTEGER PK AUTOINCREMENT | |
| `channel_id` | TEXT NOT NULL | FK → `channels.id` ON DELETE CASCADE |
| `checked_at` | TEXT NOT NULL | |
| `status` | TEXT NOT NULL | Same CHECK set as `channels.health_status` |
| `stage` | TEXT | Validation stage reached |
| `error` | TEXT | Safe message |
| `duration_ms` | INTEGER | |

Index: (`channel_id`, `checked_at`).

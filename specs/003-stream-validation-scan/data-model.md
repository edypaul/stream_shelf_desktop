# Data Model: Stream Validation and Scan Lifecycle (003)

Schema v2 → v3 through migration `0003_scan_lifecycle`. The change is additive: no column is
removed or renamed, and existing rows keep their values. Field names below use the TypeScript
(camelCase) form, with the SQL column in backticks.

## Migration 0003_scan_lifecycle

```text
channels        + consecutive_failures INTEGER NOT NULL DEFAULT 0
                + failure_kind TEXT NULL CHECK (failure_kind IN ('temporary', 'confirmed'))
                + INDEX idx_channels_source_health (source_id, health_status, name COLLATE NOCASE, id)
health_checks   + failure_kind TEXT NULL CHECK (failure_kind IN ('temporary', 'confirmed'))
sources         + catalog_etag TEXT NULL
                + catalog_last_modified TEXT NULL
                + last_refresh_at TEXT NULL
                + last_refresh_error TEXT NULL
                + last_refresh_error_at TEXT NULL
                + UNIQUE INDEX idx_sources_web_location ON sources (location) WHERE format = 'm3u'
scans           + new table (below)
```

`channels.health_status` keeps its Phase 1 CHECK. The value `checking` is never written (research
R6). An upgrade test checks that a v2 database with sources, channels and settings migrates to v3
unchanged.

## Channel (health fields)

| Field | Column | Rules |
|---|---|---|
| healthStatus | `health_status` | `unknown` until the first check; then `healthy`, `degraded` or `unavailable` (FR-006). Never `checking` in storage |
| lastCheckedAt | `last_checked_at` | RFC 3339 UTC time of the last recorded check; `NULL` until checked |
| healthReason | `last_error` | Reason code from research R4: a failure reason when `unavailable`, `slow` / `recently_unreachable` when `degraded`, `NULL` when `healthy` or `unknown` |
| failureKind | `failure_kind` | `temporary` or `confirmed` when `unavailable`; `NULL` otherwise (FR-007) |
| consecutiveFailures | `consecutive_failures` | +1 for each recorded failure; reset to 0 by a pass. Drives backoff (FR-013) |
| nextCheckAt | (computed) | From research R5 with the current Check freshness; never stored |

**Unchanged by checks**: name, metadata, `meta_hash`, `updated_at` (a check is not a metadata
change), and `created_at`.

**Interaction with Phase 2 updates**: an update from a file or catalog keeps the health fields of
channels that remain (Phase 2 FR-023). New channels start `unknown` with `consecutive_failures = 0`.

**State transitions**:

```text
unknown ──check──▶ healthy | degraded | unavailable
healthy | degraded | unavailable ──check──▶ healthy | degraded | unavailable
(any) ──scan running, in flight──▶ "checking" (memory and events only)
```

## HealthCheck (history)

Existing table `health_checks`, one row per recorded check (FR-010).

| Field | Column | Rules |
|---|---|---|
| id | `id` | Autoincrement |
| channelId | `channel_id` | FK → channels, `ON DELETE CASCADE` (history goes with the channel) |
| checkedAt | `checked_at` | RFC 3339 UTC |
| status | `status` | `healthy`, `degraded` or `unavailable` |
| stage | `stage` | Failing stage: `address`, `safety`, `response`, `media` or `sample`; `NULL` on pass |
| reason | `error` | Reason code (research R4) or `NULL` |
| failureKind | `failure_kind` | `temporary`, `confirmed` or `NULL` |
| durationMs | `duration_ms` | Whole check, including the retry |

**Pruning**: after each writer batch, keep at most the 20 newest rows per channel, and delete rows
older than 30 days. Details show the newest 5.

## Source (web catalog fields)

Existing columns are reused. The **kind** is derived from `format`:

| format | kind | location holds |
|---|---|---|
| `user_m3u` | `file` | The original file name (Phase 2) |
| `m3u` | `web` | The normalized full catalog address (WHATWG serialization). Never sent to the webview in full and never logged (FR-035) |

| Field | Column | Rules |
|---|---|---|
| kind | (derived from `format`) | `file` or `web`, per the table above. A web source stores `format = 'm3u'` and its normalized address in `location` |
| catalogDisplay | (computed) | Web only: `host + path`, with no query, fragment or credentials |
| catalogEtag | `catalog_etag` | Last `ETag` received; sent as `If-None-Match`. Backend only |
| catalogLastModified | `catalog_last_modified` | Last `Last-Modified`; sent as `If-Modified-Since`. Backend only |
| lastRefreshAt | `last_refresh_at` | Last **successful** download or `304` |
| lastRefreshError | `last_refresh_error` | Reason code of the latest failed refresh; cleared by a success |
| lastRefreshErrorAt | `last_refresh_error_at` | Time of that failure |
| healthTotals | (computed) | Counts of `healthy`, `degraded`, `unavailable` and `unknown` channels (FR-029) |

**Validation**:
- A catalog address follows the stream address rules (http/https, host, no credentials,
  ≤ 2,048 characters) and must pass the address-safety check.
- Duplicates are refused through the unique partial index (`already_added`).
- The default display name is the last path segment without its extension, made unique (Phase 2
  rule); it falls back to the host.
- `attribution` is `User-provided` for web catalogs. File sources keep the Phase 2 text "Imported from <file name>", which already names a user-chosen source (constitution Principle I).

**Due for refresh**: kind `web`, enabled, and `last_refresh_at` is `NULL` or older than Check
freshness.

## Scan (new table `scans`)

| Field | Column | Rules |
|---|---|---|
| id | `id` INTEGER PRIMARY KEY | |
| startedAt | `started_at` TEXT NOT NULL | |
| endedAt | `ended_at` TEXT NULL | `NULL` while running |
| trigger | `trigger` TEXT NOT NULL | `startup`, `manual` |
| outcome | `outcome` TEXT NOT NULL | `running`, `finished`, `stopped`, `offline`, `failed`. A row left `running` at start-up (the app closed mid-scan) is set to `stopped` |
| checked | `checked` INTEGER NOT NULL | Distinct streams checked |
| healthy / degraded / unavailable | `healthy`, `degraded`, `unavailable` INTEGER NOT NULL | Result counts for this scan |
| catalogsRefreshed / catalogsFailed | `catalogs_refreshed`, `catalogs_failed` INTEGER NOT NULL | |

Only the newest 50 scans are kept. The newest finished row is the "last scan" in the status
indicator (FR-027).

## Channel (web sources)

| Field | Column | Rules |
|---|---|---|
| sourceUrl | `source_url` | For channels of a web catalog: the source's `catalogDisplay` (host + path, no query, fragment or credentials). Set on insert and on update, like the Phase 2 file name, so attribution never stores a token (constitution Principle I) |

## Settings

| Key | Type | Default | Rules |
|---|---|---|---|
| scanNoticeAcknowledged | boolean | `false` | New, hidden from the Settings form (research R9). Settable through `update_settings` |
| scanOnStartup, cacheTtlHours, maxConcurrentChecks, networkTimeoutSecs | (Phase 1) | (Phase 1) | Now used by the scanner. Read when each scan starts (FR-028) |

## In-memory types (no storage)

- **ScanStatus**: `state` (`idle`, `running`, `stopping`), `trigger`, `phase`
  (`refreshing_catalogs`, `checking`), `startedAt`, `due`, `checked`, `healthy`, `degraded`,
  `unavailable`, `notice` (a short message after a stop, offline or failure), and `lastScan`
  (a Scan row or `null`).
- **CheckOutcome**: `status`, `stage`, `reason`, `failureKind`, `durationMs`,
  `timeToMediaMs`. Produced by `validation::check_stream`, then turned into a stored result by the
  Unstable rule (research R4), which reads the previous 2 history rows.
- **HostGate**: a per-host semaphore of 2 and a `next_allowed` instant (research R6).

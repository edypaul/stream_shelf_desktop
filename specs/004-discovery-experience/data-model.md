# Data Model: Discovery Experience (004)

Extends [003 data-model.md](../003-stream-validation-scan/data-model.md). Schema goes from **v3 to
v4** through migration `0004_discovery`, which is additive: existing rows are kept, and derived
columns are back-filled in the same transaction (research R9).

## Channel (changed)

New columns, all derived from data already stored. None is ever edited by the user.

| Field | Column | Type | Rules |
|---|---|---|---|
| `Channel.isPrimary` | `is_primary` | INTEGER 0/1, NOT NULL, default 0 | 1 for exactly one channel per `stream_key` among channels of turned-on sources: the one whose source has the earliest `created_at` (then source `id`, then channel `id`). 0 for every channel of a turned-off source. Recomputed in the same transaction as any import, update, refresh, source on/off or removal (research R1) |
| `Channel.searchText` | `search_text` | TEXT, NOT NULL, default `''` | Folded (`fold()`: NFKD, combining marks removed, lower case, single spaces) concatenation of `name`, `original_name`, `country_name`, English language names, genre labels. Written whenever the channel is inserted or updated (research R2) |
| `Channel.sortName` | `sort_name` | TEXT, NOT NULL, default `''` | `fold(name)`; the Name sort key |
| `Channel.recentOk` | `recent_ok` | INTEGER, NOT NULL, default 0, ≥ 0 | Kept `health_checks` rows for this channel whose status is `healthy` or `degraded` |
| `Channel.recentTotal` | `recent_total` | INTEGER, NOT NULL, default 0, ≥ `recent_ok` | Kept `health_checks` rows for this channel (≤ 20). Both counters change in the same transaction that inserts and prunes history (research R3) |

**Derived, not stored**:
- **Reliability rank**: `healthy` 0, `degraded` 1, `unknown`/`checking` 2, `unavailable` 3.
- **Success share**: `recent_ok / max(recent_total, 1)`.

**Indexes** (migration 0004):
- `idx_channels_primary_sort ON channels (is_primary, sort_name, id)`: Name sort and the default
  view.
- `idx_channels_primary_health ON channels (is_primary, health_status)`: health counts.
- `idx_channels_primary_created ON channels (is_primary, created_at, id)`: Recently added.
- `idx_channels_primary_country ON channels (is_primary, country_code)`: country facet.
- `idx_channels_stream_key` (exists since 0002) serves the primary recompute.

Unchanged: `logo_url` stays stored and is never sent to the webview; the logo protocol looks it up
by channel `id` (research R6).

## LogoCache (new table `logo_cache`)

One row per distinct logo address that was requested while Show channel logos was on.

| Field | Column | Type | Rules |
|---|---|---|---|
| `LogoCache.urlHash` | `url_hash` | TEXT PRIMARY KEY | Hex SHA-256 of the normalized logo URL; also the file name in the cache folder |
| `LogoCache.format` | `format` | TEXT, NULL | `png`, `jpeg`, `gif`, `webp` or `ico` when a file is stored; NULL for a failure row |
| `LogoCache.bytes` | `bytes` | INTEGER, NOT NULL, default 0 | 0 < bytes ≤ 1,048,576 when a file is stored |
| `LogoCache.fetchedAt` | `fetched_at` | TEXT, NULL | Last successful download; the file is reused without network until `fetched_at` + 7 days |
| `LogoCache.lastUsedAt` | `last_used_at` | TEXT, NOT NULL | Last time it was served (updated at most once a minute); eviction order |
| `LogoCache.failedUntil` | `failed_until` | TEXT, NULL | Set to now + 24 h after a refused or failed download; no request before then |

Rules:
- The sum of `bytes` stays ≤ 100 MB: after a download pushes it over, the least recently used files
  are deleted until it is ≤ 90 MB (research R8).
- Turning **Show channel logos** off deletes every row and every file.
- No foreign key to `channels`: identical logo URLs are shared, and rows for logos no longer used
  age out through eviction.
- `idx_logo_cache_used ON logo_cache (last_used_at)` supports eviction.

## Settings (changed)

| Field | Key | Type | Default | Rules |
|---|---|---|---|---|
| `Settings.showChannelLogos` | `show_channel_logos` | boolean | `false` | FR-020. Turning it off cancels downloads and clears `logo_cache` and the cache folder (FR-020c) |

`Settings` and `SettingsPatch` gain the field (ts-rs regenerates the bindings).

## DiscoverQuery (value, not stored)

Sent with every Discover request; lives in the webview for the session (FR-013).

| Field | Type | Rules |
|---|---|---|
| `DiscoverQuery.text` | string | ≤ 200 characters (longer is cut); folded and split into ≤ 8 words of ≤ 64 characters; empty means no search |
| `DiscoverQuery.countries` | string[] | ISO 3166-1 alpha-2 codes or `"unknown"`; ≤ 50 values |
| `DiscoverQuery.languages` | string[] | Stored language codes or `"unknown"`; ≤ 50 values |
| `DiscoverQuery.genres` | Genre[] | The 9 Phase 2 genres; ≤ 9 values |
| `DiscoverQuery.sources` | string[] | Source IDs; ≤ 50 values; IDs of missing or turned-off sources match nothing |
| `DiscoverQuery.health` | HealthFilter | The Phase 3 type: `playable` (Working & unstable, default), `all`, `unavailable` (Not working), `unknown` (Not checked yet) |
| `DiscoverQuery.sort` | DiscoverSort | `name` (default), `country`, `recently_added`, `reliability` |

Validation happens in Rust: over-long lists or values are a `validation` error; unknown genre or
filter values are rejected by deserialization.

## Results (values, not stored)

- **ChannelCard**: `id`, `name`, `countryCode`, `countryName`, `quality`, `healthStatus`,
  `lastCheckedAt`, `healthReason`, `failureKind`, `hasLogo` (a logo address is stored; the webview
  shows an `<img>` only when this and the setting are true).
- **DiscoverPage**: `total`, `offset`, `items: ChannelCard[]`, `hiddenByHealth`.
- **FacetValue**: `value` (code, genre, source ID or `"unknown"`), `label`, `count`.
- **DiscoverFacets**: `countries`, `languages`, `genres`, `sources` (FacetValue lists sorted by
  label, Unknown last) and `health` (counts for each HealthFilter choice).
- **BrowseEntry**: `value`, `label`, `count` (Working and Unstable primaries).
- **ChannelDetail (changed)**: adds `sources: ChannelSourceRef[]` — every turned-on source holding
  the stream (`sourceId`, `sourceName`, `attribution`, `userProvided`), the primary's source first —
  and `hasLogo`. `sameStreamSourceCount` is kept for the Phase 3 per-source page.

## State transitions

- **isPrimary**: a channel becomes primary when it is the first-created source's copy of its
  stream among turned-on sources; it stops being primary when its source is turned off or removed,
  when an older source gains the same stream, or when the channel is removed. Exactly one primary
  per `stream_key` exists whenever at least one turned-on source holds it (tested invariant).
- **LogoCache row**: none → stored (download accepted) → stale after 7 days (refetched on next use;
  kept if the refetch fails) → evicted (LRU) or deleted (setting off). none → failed (24 h) →
  eligible again.

# Data Model: TV Guide (009)

Migration **`0007_tv_guide`** (schema v6 → v7). The 007 rule applies: the database is backed up
and checked before the upgrade. Times are UTC RFC 3339 strings with milliseconds.

## guide_sources (new)

| Column | Type | Rules |
|---|---|---|
| `id` | TEXT PK | `gs_` + 32 hex (random) |
| `name` | TEXT | 1–80 characters, editable; default: the file name, or the address's host |
| `kind` | TEXT | `file` or `web` |
| `location` | TEXT | file name only (never a path) for `file`; the full normalized address for `web` (never sent to the interface, never logged) |
| `attribution` | TEXT NULL | `generator-info-name` / `source-info-name` from the file, trimmed, ≤ 200; null shows "Added by you" |
| `enabled` | INTEGER | 1/0 |
| `added_at` | TEXT | sets precedence between guides (earliest first, R7) |
| `last_read_at` | TEXT NULL | last successful read |
| `last_report` | TEXT NULL | `GuideReport` JSON |
| `last_error` | TEXT NULL | `GuideError` code of the last failed refresh |
| `last_error_at` | TEXT NULL | |
| `etag`, `last_modified` | TEXT NULL | web only, for "not modified" |

## guide_channels (new)

| Column | Type | Rules |
|---|---|---|
| `id` | INTEGER PK | |
| `guide_id` | TEXT FK → guide_sources ON DELETE CASCADE | |
| `channel_id` | TEXT | the XMLTV `id`, ≤ 200 characters |
| `id_key` | TEXT | `lower(channel_id)` |
| `display_name` | TEXT | first `display-name`, cleaned, ≤ 200 |
| `name_key` | TEXT | lowercase letters and digits only (R7) |
| `name_unique` | INTEGER | 1 when no other channel of this guide has the same `name_key` |

Indexes: `(guide_id, id_key)` unique, `(guide_id, name_key)`.

## programmes (new)

| Column | Type | Rules |
|---|---|---|
| `guide_channel_id` | INTEGER FK → guide_channels ON DELETE CASCADE | |
| `start_at` | TEXT | UTC |
| `end_at` | TEXT NULL | UTC; null only for a channel's last programme without `stop` |
| `title` | TEXT | ≤ 200, "Untitled programme" when empty |
| `description` | TEXT NULL | ≤ 1,000 |

Index: `(guide_channel_id, start_at)` (Now: the last programme starting at or before the moment; Next: the first starting after it), and `(end_at)` for pruning. Kept only inside the window (R5).

## sources (changed)

| Column | Type | Rules |
|---|---|---|
| `guide_url` | TEXT NULL | the playlist header's `url-tvg` / `x-tvg-url`, normalized by the catalog address rules; null when absent or refused |

## Constants

| Name | Value |
|---|---|
| `GUIDE_DOWNLOAD_MAX` | 100 MB |
| `GUIDE_UNPACKED_MAX` | 500 MB |
| `GUIDE_CHANNELS_MAX` | 20,000 |
| `GUIDE_PROGRAMMES_MAX` | 1,000,000 (counted in the file, before the window) |
| `WINDOW_BACK` / `WINDOW_AHEAD` | 6 h / 72 h |
| `GUIDE_REFRESH_AFTER` | 12 h |
| `TITLE_MAX` / `DESCRIPTION_MAX` / `NAME_MAX` | 200 / 1,000 / 200 characters |

## Types sent to the interface (ts-rs)

### GuideSummary

`id`, `name`, `kind` (`file` \| `web`), `display` (file name, or host + path), `attribution`
(string \| null), `enabled`, `addedAt`, `lastReadAt`, `lastReport` (GuideReport \| null),
`lastError` ({ reason: GuideError, at } \| null). Never the full address.

### GuideReport

`guideChannels`, `programmesKept`, `outsideWindow`, `matchedChannels` (the user's primary
channels matched, by ID or name, at read time; shown as "matched when read"), `withoutOffset`, `skipped: { reason, count }[]`
with reasons `invalid_time`, `ends_before_start`, `unknown_channel`, `duplicate`.

### GuideError (refusals and failed refreshes)

`too_large`, `too_large_unpacked`, `too_many_channels`, `too_many_programmes`, `not_xmltv`,
`unsafe_xml` (DOCTYPE, unknown entity, nesting), `unsupported_encoding`, `damaged` (truncated
gzip, malformed XML), `blocked_address`, `download_failed`, `already_added`.

### NowNext

| Field | Type | Notes |
|---|---|---|
| `match` | `id` \| `name` \| `none` | `none`: no guide section is shown |
| `guideName` | string \| null | the guide that supplied Now (or Next) |
| `now` | Programme \| null | on air at the moment of the request |
| `next` | Programme \| null | the first programme starting after Now (or after the moment) |

`Programme`: `title`, `description` (string \| null), `startAt`, `endAt` (string \| null).

### SourceSummary (changed)

Gains `guideOffer: { display: string } | null`: host + path of the playlist's guide address when
no guide with that address exists (R10).

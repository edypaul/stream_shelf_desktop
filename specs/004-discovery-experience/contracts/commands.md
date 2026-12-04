# Contract: Tauri Commands (Phase 4 additions and changes)

Extends [003 contracts/commands.md](../../003-stream-validation-scan/contracts/commands.md). Every
type is generated with ts-rs into `src/lib/bindings/`, and the frontend calls commands only through
`src/lib/tauri.ts`. Errors are `AppError` with a safe message. No command returns a stream or logo
address. No new events: Discover reuses `scan-status` and `channel-health-updated` (Phase 3).

## Types

```ts
type DiscoverSort = "name" | "country" | "recently_added" | "reliability";

type DiscoverQuery = {
  text: string;              // ≤ 200 chars used; folded and split into ≤ 8 words in Rust
  countries: string[];       // ISO alpha-2 codes or "unknown"; ≤ 50
  languages: string[];       // stored language codes or "unknown"; ≤ 50
  genres: Genre[];           // ≤ 9
  sources: string[];         // source IDs; ≤ 50
  health: HealthFilter;      // Phase 3: "playable" (default) | "all" | "unavailable" | "unknown"
  sort: DiscoverSort;
};

type ChannelCard = {
  id: string;
  name: string;
  countryCode: string | null;
  countryName: string | null;
  quality: string | null;
  healthStatus: HealthStatus;
  lastCheckedAt: string | null;
  healthReason: HealthReason | null;
  failureKind: FailureKind | null;
  hasLogo: boolean;          // a logo address is stored (the address itself is never sent)
};

type DiscoverPage = { total: number; offset: number; items: ChannelCard[]; hiddenByHealth: number };

type FacetValue = { value: string; label: string; count: number };

type DiscoverFacets = {
  countries: FacetValue[];   // sorted by label, "Unknown" last
  languages: FacetValue[];
  genres: FacetValue[];
  sources: FacetValue[];     // turned-on sources only
  health: { playable: number; all: number; unavailable: number; unknown: number };
};

type BrowseKind = "country" | "language" | "genre";
type BrowseEntry = { value: string; label: string; count: number };

type ChannelSourceRef = {
  sourceId: string;
  sourceName: string;
  attribution: string;       // e.g. "User-provided", "Imported from news.m3u"
  userProvided: boolean;
};
```

## New commands

### `discover_channels(query: DiscoverQuery, offset: number, limit: number) -> DiscoverPage`

- Primary channels (research R1) of turned-on sources matching the search, every filter and the
  health choice, in the chosen sort with `id` as the final tie-breaker. `limit` is clamped to
  1–200.
- `total`: matches with the chosen health; `hiddenByHealth`: matches the health choice hides (0
  for `all`).
- Search: every folded word must occur somewhere in the channel's search text (research R2).
- **Errors**: `validation` (too many filter values), `data_store_unavailable`.
- **Performance**: first page + `total` + `hiddenByHealth` under 150 ms at 50,000 channels; the
  webview's 150 ms typing wait plus this keeps cards within 300 ms
  (research R4, SC-002).

### `discover_facets(query: DiscoverQuery) -> DiscoverFacets`

- For each of Country, Language, Genre and Source: every value present among primary channels
  matching the search, the health choice and **all other** filters, with its count. A chosen value
  with a count of 0 is still listed so its chip can be removed.
- `health`: the count for each health choice, given the search and all filters.
- **Errors**: as above.

### `list_browse_entries(kind: BrowseKind) -> BrowseEntry[]`

- Every country, language or genre among primary channels, with the number of Working and Unstable
  primaries (`count` may be 0 when all are Not working or Not checked yet; such entries are still
  listed). Sorted by label; `"unknown"` last for countries and languages.

## Changed commands

### `get_channel(channel_id) -> ChannelDetail` (changed)

- Adds `sources: ChannelSourceRef[]`: every turned-on source that holds the same stream, the
  primary's source first, then by source name. Adds `hasLogo`.
- Unchanged otherwise; still `not_found` when the channel is gone (FR-017).

### `check_channel(channel_id) -> ChannelDetail` (changed)

- Returns the extended `ChannelDetail`. Behaviour unchanged (Phase 3 FR-025).

### `get_settings` / `update_settings` (changed)

- `Settings.showChannelLogos: boolean` (default `false`) and the matching optional patch field.
- Setting it to `false` cancels logo downloads and deletes the logo cache before the command
  returns (FR-020c). Setting it to `true` changes nothing else.

### Source changes (`add_source_*`, `update_source_from_file`, `refresh_source`, `set_source_enabled`, `remove_source`)

- No signature change. Each recomputes primaries for the stream keys it touches in the same
  transaction (research R1), so the next Discover request is consistent.

## Logo protocol (not a command)

`GET http://logo.localhost/<channel_id>` (custom scheme `logo`, research R6):

| Condition | Response |
|---|---|
| Show channel logos is off | `404`, no lookup, no network |
| Channel unknown, or no logo address | `404` |
| Cached and fresh (< 7 days) | `200` with the stored bytes |
| Failure remembered (< 24 h) | `404`, no network |
| Otherwise | download (research R7): accepted → store and `200`; refused or failed → remember and `404` (a stale cached file is served instead when one exists) |

Every `200` has `Content-Type` from the detected format, `X-Content-Type-Options: nosniff`,
`Cache-Control: private, max-age=604800`. Only `GET` is answered; other methods get `405`.

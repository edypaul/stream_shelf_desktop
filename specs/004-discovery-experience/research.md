# Research: Discovery Experience (004)

Decisions for [plan.md](plan.md). The spec has no open questions (specify: Q1 = A, Q2 = C;
clarify: search anywhere, detail side panel, update notice), so each item records a design choice,
its reason, and the alternatives considered.

## R1 — One listing per stream ("primary" channel)

- **Decision**: Discover lists **primary channels**: for each `stream_key`, the channel whose
  source is turned on and was created first (`sources.created_at`, then `sources.id`, then
  `channels.id`). Filters, search, sorting, counts and browse pages all work on primary channels
  only, using the primary's own metadata (spec Assumptions "Representative values").
- **How**: a `channels.is_primary INTEGER NOT NULL DEFAULT 0` column with a partial index, kept
  correct by one function, `discovery::primary::recompute(tx, stream_keys)`. It runs in the same
  transaction as every change that can move a primary:
  - catalog import, update and web refresh: the stream keys touched by the import
  - turning a source on or off, and removing a source: that source's stream keys
  - migration 0004: all rows (backfill)
- **Rationale**: computing "first per stream" with a window function in every query costs a sort
  of all channels on each keystroke; a stored flag makes every Discover query a simple indexed
  filter. Primaries only move when sources change, which is rare and already transactional.
- **Alternatives**: a `ROW_NUMBER() OVER (PARTITION BY stream_key …)` CTE per query (measured cost
  grows with every facet query; 5 queries per search); a separate `listings` table (duplicates
  channel metadata and needs its own sync); showing duplicates (violates FR-002).
- **Health** needs no special handling: Phase 3 already writes each check result to every channel
  of the stream, so the primary carries the stream's health.

## R2 — Search (anywhere, every word, case- and accent-insensitive)

- **Decision**: a stored **`channels.search_text`** column: the clean name, original name,
  country name, English language names and genre labels, joined by spaces and **folded**
  (Unicode NFKD, combining marks removed, lower-cased, runs of whitespace collapsed). The query
  text is folded the same way, split on whitespace into at most 8 words (each up to 64
  characters; input over 200 characters is cut, FR-005), and each word becomes
  `instr(search_text, ?n) > 0`. Both sides are already folded, so a plain substring test is
  enough: no case-insensitive `LIKE`, and no character of the word (`%`, `_`, `\`) has a special
  meaning, so nothing needs escaping. All words must match (AND).
- **Folding** lives in `discovery/normalize/fold.rs` (Tauri-free, unit-tested), used both when
  writing `search_text` and when reading the query, so they always agree. It reuses the
  `unicode-normalization` crate already in the tree.
- **Rationale**: a substring test over one short column scans 50,000 rows in a few milliseconds and supports
  matching inside words exactly as clarified ("news" finds "Euronews"). Words are bound
  parameters, so any input is plain text.
- **Alternatives**: SQLite FTS5 with the `trigram` tokenizer (substring search, but words under 3
  characters fall back to a scan anyway, adds a virtual table to keep in sync, and diacritic
  folding would still be our own); FTS5 `unicode61` (word-prefix only — rejected by clarification
  Q1); searching in the webview (would ship every channel to the UI, against Principle V).
- **Writing it**: `apply_import_from` fills `search_text` for inserted and updated channels.
  Migration 0004 back-fills every row through a Rust hook (R9).

## R3 — Sorting

- **Decision**: stored keys, so every sort is `ORDER BY` an indexed column plus `channels.id` as
  the tie-breaker (stable paging):
  - **Name**: `sort_name` = folded clean name.
  - **Country**: `country_name IS NULL` (Unknown last), folded country name, `sort_name`.
  - **Recently added**: `created_at DESC`, then `sort_name`.
  - **Reliability**: health rank (Working 0, Unstable 1, Not checked yet 2, Not working 3), then
    success share DESC, then `sort_name`.
- **Success share** is stored as two counters on the channel, `recent_ok` and `recent_total`
  (checks that ended Working or Unstable, and all checks, among the history rows kept — at most 20,
  Phase 3 R6). `health::record_results` updates them in the same transaction that inserts and
  prunes history; migration 0004 back-fills them from `health_checks`. The share is compared as
  `recent_ok * 1.0 / MAX(recent_total, 1)`.
- **Rationale**: computing the share by joining `health_checks` (up to 20 rows per channel, about
  1 million rows at 50,000 channels) on each sorted page would miss the 300 ms target.
- **Alternatives**: a SQL view over history (same cost per query); sorting in the webview (needs
  the whole result set).

## R4 — Paging, counts and facets

- **Decision**: two read commands (contracts/commands.md):
  - `discover_channels(query, offset, limit)` returns one page (up to 200) plus `total` and
    `hiddenByHealth` (matches that the health choice hides).
  - `discover_facets(query)` returns, for Country, Language, Genre and Source, each value with
    its count **given the search and every other active filter** (FR-009), plus the health counts.
  The webview waits 150 ms after typing stops, asks for the page, and asks for facets once the page
  has arrived, so the cards come first. Budget (SC-002): 150 ms wait + ≤ 150 ms for the page and its
  counts = cards within 300 ms; facets within a further 300 ms.
- **Query building** is one Rust function, `db::discover::where_clause(query, skip, with_health)`,
  which returns SQL text with numbered parameters. `skip` names the filter left out when counting
  that filter's values; `with_health` adds the health choice (left out for `hiddenByHealth` and
  the health counts). Only fixed SQL fragments are ever concatenated; every user value is a bound
  parameter.
- **Offset paging** (`LIMIT/OFFSET`) over the sort index is fast enough at 50,000 rows (the
  webview requests pages near the visible range only); keyset paging was considered and deferred
  because random jumps with the scrollbar need offsets anyway.
- **Performance check**: an integration test inserts 50,000 channels across 3 sources and asserts
  that the first page with `total` and `hiddenByHealth` takes under 150 ms and the facets under
  300 ms (SC-002). SQLite is
  compiled with optimisation in test builds (`[profile.dev.package.libsqlite3-sys] opt-level = 3`)
  so the debug-build measurement is meaningful; the Rust code stays in debug mode.
- **Page cache**: connections set `PRAGMA cache_size = -65536` (64 MB). With SQLite's default
  (about 2 MB) a 50,000-channel search re-read its pages from disk on every query (about 210 ms);
  with the larger cache the same queries take 7–55 ms.

## R5 — Filters on languages and genres

- **Decision**: language and genre filters use `EXISTS (SELECT 1 FROM channel_languages l WHERE
  l.channel_id = c.id AND l.language IN (…))` (and the same for genres). "Unknown" means
  `NOT EXISTS (…)` for languages, `country_code IS NULL` for countries. Genres are never unknown:
  import always assigns at least "Other" (Phase 2).
- **Facet counts** for languages and genres group the junction tables joined to the filtered
  primary channels; a channel with two languages counts once in each.
- **Display names**: languages are stored as codes and named in Rust (`language::name_of`);
  countries use the stored `country_name`; genres use fixed labels. Facets are sorted by name, with
  Unknown last.

## R6 — Logos: delivery to the webview

- **Decision**: a custom URI scheme, **`logo`**, registered on the Tauri builder with
  `register_asynchronous_uri_scheme_protocol`. The webview loads
  `http://logo.localhost/<channel_id>` (the Windows form of `logo://localhost/…`). The handler:
  1. answers **404 at once when Show channel logos is off** (no lookup, no request);
  2. looks up the channel's `logo_url` (never sent to the webview);
  3. serves the cached file, or downloads it (R7), or answers 404 for a remembered failure.
- **CSP**: `img-src 'self' data: http://logo.localhost logo:` is added in `tauri.conf.json`.
  No capability changes: custom protocols are not capability-gated, and capabilities stay
  `core:default` and `log:default`.
- **Webview side**: `<ChannelLogo>` renders an `<img loading="lazy">` only while the setting is on;
  otherwise it renders the initials placeholder and no `<img>` at all, so SC-008 (0 requests when
  off) holds by construction. On `error` it falls back to the placeholder.
- **Rationale**: the browser handles laziness, decoding and caching of visible images; only cards
  actually rendered by the virtual grid ask for a logo (FR-020a). Channel IDs reveal nothing.
- **Alternatives**: a command returning `data:` URLs (base64 overhead through IPC for every card,
  and no browser lazy loading); exposing files through the asset protocol (needs the `fs`/asset
  scope capability — against Principle II); loading logo URLs directly in `<img>` (no size cap, no
  address safety, leaks every logo request even when "off" is mis-set).

## R7 — Logos: download and validation

- **Decision**: `logos::fetch(net, url)` in a Tauri-free `logos/` module:
  - the shared `Net` client (Phase 3): public `http`/`https` only, filtering resolver, redirects
    re-checked per hop, proxies off, and the **same per-host gates** (2 concurrent, 0.5 s apart),
    so logos and stream checks share politeness (FR-020d);
  - at most **4 logo downloads at once** in total (a semaphore), so a fast scroll cannot flood;
  - timeout 10 s, body cap **1 MB** (`FetchOptions`), `Accept: image/*`;
  - the format is decided by the **first bytes**, never by the server's content type: PNG, JPEG,
    GIF, WebP and ICO are accepted; SVG, HTML and anything else is refused;
  - dimensions are read from the header with the `imagesize` crate and images over 4,096 pixels on
    a side are refused (protects the webview from decompression bombs);
  - the served response sets the content type from the detected format,
    `X-Content-Type-Options: nosniff`, and `Cache-Control: private, max-age=604800`.
- **Logging**: `logo fetched host=…` / `logo refused host=… reason=…` only (FR-020d).
- **Dependency added**: `imagesize` (pure Rust, no dependencies, header-only parsing). Decoding and
  re-encoding thumbnails with the `image` crate was rejected as much larger and unnecessary.

## R8 — Logos: cache

- **Decision**: files in the app cache directory, `…\dev.streamshelf.desktop\logos\<sha256 of the
  normalized logo URL>`, with one row per URL in a new `logo_cache` table (data-model.md): size,
  format, `fetched_at`, `last_used_at`, and `failed_until` for failures.
  - **Reuse**: a cached logo is served without network for 7 days after `fetched_at`; after that it
    is fetched again on next use (the old file is served if the refetch fails).
  - **Failures**: any refused or failed download stores `failed_until = now + 24 h`; requests before
    then answer 404 without network.
  - **Size**: after each download, if the total exceeds **100 MB**, the least recently used files
    are deleted until it is under 90 MB.
  - **Off**: turning the setting off cancels in-flight downloads (a cancellation token replaced on
    each switch) and deletes the folder and all `logo_cache` rows (FR-020c).
  - `last_used_at` updates are batched (at most once per minute per logo) to avoid writes on every
    scroll.
- **Rationale**: keeping images out of the main database keeps it small and backups simple;
  the table gives LRU and failure memory with plain SQL. Identical logo URLs across channels share
  one file.
- **Alternatives**: blobs in SQLite (100 MB in the main database); the webview's HTTP cache only
  (no size control, no failure memory, survives turning the setting off).

## R9 — Migration 0004 and back-fill

- **Decision**: `0004_discovery.sql` adds `is_primary`, `search_text`, `sort_name`, `recent_ok`,
  `recent_total` to `channels`, the `logo_cache` table, and indexes (data-model.md). It is
  registered with `M::up_with_hook` (rusqlite_migration 2.9): the hook runs in the migration's
  transaction and fills `search_text`/`sort_name` with the Rust folding function and recomputes
  every primary. Counters are back-filled in SQL from `health_checks`. A failure rolls back to v3
  (Phase 1 FR-015).
- **Test**: `migrations.rs::phase3_database_upgrades_to_v4` builds a v3 database with two
  sources sharing a stream, accented names and history, upgrades it, and checks every new column.

## R10 — Discover state, live updates and the update notice

- **Decision**: a `discoverStore` (Zustand) holds the query, the loaded pages (by offset), totals,
  facets, the scroll offset and a `stale` flag for the session (FR-013).
  - **Live health**: cards apply the Phase 3 `channel-health-updated` patches through the existing
    `patchChannel` helper, so labels change in place and the result set does not (FR-021).
  - **Update notice**: when `scan-status` goes idle after a scan that checked channels or refreshed
    catalogs, or when the sources store reports an import, refresh, removal or on/off change,
    `stale` becomes true and Discover shows "Channel health changed — Update results" (a polite
    status message plus a button). Changing the search, a filter or the sort, or choosing the
    button, reloads from offset 0 and clears `stale`.
  - **Missing channel**: if a reload or Check again returns `not_found`, the card or panel shows
    "This channel is no longer in your sources" (FR-017).
- **Browse pages** set the store's query to a single filter and navigate to `/discover`
  (FR-019).

## R11 — Grid, keyboard and accessibility

- **Decision**: a virtual grid with `@tanstack/react-virtual` (already used), virtualizing **rows**
  of N cards where N comes from the container width (cards 176 px wide, 16 px gap). Pages of 120
  channels are requested for the rows near the viewport.
  - **Roles**: the grid is `role="grid"` with `aria-rowcount`/`aria-colcount` and
    `aria-rowindex`/`aria-colindex` on rendered cells, so screen readers know the full size even
    though most rows are not in the DOM.
  - **Keys**: one card is tabbable (roving tabindex); arrows move by card or row, Home/End by row,
    Ctrl+Home/Ctrl+End to the first/last channel, Page Up/Down by visible rows; the grid scrolls the
    focused card into view and requests its page if needed. Enter or Space opens the detail panel.
  - **Ctrl+F** focuses the search box while Discover is shown (`preventDefault`, so WebView2's find
    bar does not open). Escape in the search box clears it.
  - **Announcements**: after the debounced results arrive, a polite live region says
    "123 channels found" (FR-024); per-keystroke changes are not announced.
  - **Detail panel**: the Phase 3 Radix dialog pattern from `SourceChannelsPage` is extracted into
    a shared `ChannelDetailPanel` used by both pages; focus returns to the opening card.
- **Placeholder**: initials (first letters of up to two words) on a neutral tile whose shade is
  picked from a fixed palette by a hash of the name — decorative, `aria-hidden`, never conveying
  health.

## R12 — Testing (constitution Principle IV)

- **Rust unit tests**: folding (accents, case, non-Latin, RTL), query word splitting and escaping,
  where-clause building per filter combination, image signature detection and dimension limits,
  cache LRU eviction order, primary recompute rules.
- **Rust integration tests** (local data only, no internet):
  - `tests/discover.rs`: a fixture library with known countries, languages, genres, sources and
    health; table-driven cases for search, each filter, combinations, Unknown, counts, facets, and
    every sort (SC-004); duplicates across sources and turned-off sources (SC-006); default health
    (SC-007); 50,000-channel timing (SC-002).
  - `tests/logos.rs` against `wiremock`: setting off → 0 requests (SC-008); size cap, refused
    formats including SVG, oversized dimensions, private address and redirect to one (SC-009);
    failure memory; LRU cap; turning off deletes the cache; logs carry hosts only.
  - `tests/migrations.rs`: v3 → v4 upgrade.
- **Vitest**: Discover page (search debounce, chips, Clear all, counts, empty states, update notice,
  session restore), grid keyboard navigation and roles, detail panel focus return, browse pages,
  `ChannelLogo` (no `<img>` when off), the logos setting text.
- **Manual** (quickstart.md): usability timing (SC-001), scrolling 50,000 cards (SC-003), Narrator
  pass (SC-005), real logos from a public catalog.

## Dependencies added

| Crate / package | Why | Alternatives |
|---|---|---|
| `imagesize` (Rust) | Read image dimensions from headers to refuse oversized logos (R7) | `image` (decodes; far larger) |

No frontend packages are added. `unicode-normalization`, `sha2`, `reqwest`, `tokio`,
`@tanstack/react-virtual` and Radix are already dependencies.

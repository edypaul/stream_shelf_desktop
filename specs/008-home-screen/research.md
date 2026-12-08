# Research: Home Screen (008)

Decisions for [spec.md](spec.md). Each one records what was chosen, why, and what was rejected.

## R1 — One command, computed on read, no schema change

- **Decision**: Home is filled by one command, `get_home()`, that reads everything under one
  database lock and returns a `HomeView` ([data-model.md](data-model.md)). Nothing is stored:
  no table, no column, no migration.
- **Rationale**: every value Home shows already exists (channels with genres, health and
  `created_at`; `playback_history`; playlists with `updated_at`; sources with `enabled`). One
  round trip keeps the page consistent (rows from the same moment) and fast (SC-001). Computing on
  read means Home can never disagree with Discover or Recently Played.
- **Alternatives**: one command per row (8 round trips and rows that can disagree mid-scan);
  a cached "home" table refreshed after scans (a new migration and a second truth to keep in step).

## R2 — Genre rows: one ranked query for all five genres

- **Decision**: the five genre rows come from one query over primary channels whose health is
  `healthy` or `degraded` (Discover's `playable` filter), joined to `channel_genres` for
  `news, movies, sports, music, kids`, ranked with `ROW_NUMBER() OVER (PARTITION BY genre ORDER BY
  <Discover's Reliability order>)`, keeping ranks 1–13. Thirteen items tell whether there are more
  than 12 (for **See all**) without a count query.
- **Rationale**: one pass over the playable channels instead of five sorts; the order is the same
  expression as `discover::order_by(Reliability)`, so Home and Discover agree (spec Assumptions).
  `is_primary` already means "in a turned-on source, one channel per stream" (004), so each
  stream appears once per row (FR-010) with no extra work.
- **Alternatives**: calling `discover::page` five times (each also runs two count queries Home
  doesn't need); a fixed "top 12" stored after each scan (stale between scans).

## R3 — Featured channel

- **Decision**: when there is no Continue watching entry, the hero is the first primary channel in
  the Reliability order whose health is `healthy` (Working only, not Unstable), `LIMIT 1`. With
  none, the hero is a short panel pointing to Discover (FR-006).
- **Rationale**: "reliable" means the last check found playable media; Unstable is not featured.
  The choice is deterministic and changes only when health changes (spec Assumptions).
- **Alternatives**: random or daily rotation (surprising and untestable; can come later).

## R4 — Continue watching and the Recently Played row

- **Decision**: read `history::list_recent(0, 200)` once (at most 200 rows exist). The Recently
  Played row is its first 12 entries plus `total`; Continue watching is the first entry with a
  `channel_id` (still in a turned-on source), turned into a full `ChannelCard` by one lookup by
  ID. With **Keep playback history** off or no rows, both are absent (FR-005, FR-008).
- **Rationale**: reuses the 005 resolution (primary channel of a turned-on source) and the 007
  opaque `re_` IDs, so no stream key reaches the webview (FR-017).
- **Alternatives**: a new "last played available" SQL query (duplicates the resolution rules).

## R5 — Recently added row

- **Decision**: primary channels with `health_status <> 'unavailable'`, ordered `created_at DESC,
  sort_name, id`, `LIMIT 13`, using `idx_channels_primary_created`. **See all** opens Discover
  with its default filters and the sort set to Recently added.
- **Rationale**: matches FR-011 (Not checked yet included, Not working excluded) and Discover's
  existing Recently added sort.
- **Alternatives**: a "last N days" window (rows would vanish after a quiet week for no reason).

## R6 — My Playlists row

- **Decision**: `db::playlists::recent(conn, 13)`: playlists ordered `updated_at DESC, name_key`,
  with their entry counts, plus the total count. Choosing one opens `#/playlists/<id>`.
- **Rationale**: "most recently changed first" (FR-009) uses the stored `updated_at`; the full
  page keeps its A–Z order.

## R7 — Library state and the status line

- **Decision**: `HomeView.library` holds counts read in the same lock: sources, turned-on sources,
  primary channels, checked primary channels (`last_checked_at` set), playable primary channels,
  and the newest `last_checked_at`. The state is `no_sources` (no source rows), `all_off` (no
  turned-on source) or `ready`. The live part of the status line (a check running, its progress,
  **Check now**/**Stop**, the first-run notice) comes from the existing scan store, as in the
  sidebar.
- **Rationale**: "last checked" is the newest check of any channel, so a single **Check again** in
  details also counts; the scan store already handles progress, cancel and the notice, so Home
  adds no check behaviour (spec Assumptions).
- **Alternatives**: the last scan summary's end time (ignores single checks).

## R8 — Freshness while Home is open

- **Decision**: Home loads `get_home()` when shown. While a check runs, the scan store's live
  health map (filled from `channel-health-updated`) is applied to the cards already on Home with
  the existing `patchChannel` helper, as other pages do, without changing which cards are in a row
  or their order. Home loads
  again when a check ends, when history changes (the player store's play counter, Clear history),
  and when sources or playlists change through their stores.
- **Rationale**: FR-013 (no reshuffle mid-check) and FR-020 (one announcement per change).
- **Alternatives**: polling (wasteful); reloading on every health event (reshuffles rows).

## R9 — Row layout: wrapping lists, not carousels

- **Decision**: each row is a list of at most 12 items that wraps onto as many lines as the width
  needs, using the Discover card size. No sideways scrolling, no arrow buttons. Arrow keys move
  between items (left/right, and up/down across lines), Home/End to the row's ends, Tab leaves the
  row (one tab stop per row, roving `tabIndex`).
- **Rationale**: horizontal carousels need scroll buttons, hide content at 200% text and scroll
  sideways at 1024×640 (FR-019); wrapping meets the 007 rules with the existing card and focus
  styles. Twelve cards are two lines at 1280 px.
- **Alternatives**: horizontal scroll rows (the familiar streaming look, rejected for the reasons
  above); 6 items per row (too few to be useful).

## R10 — Opening Discover from a row

- **Decision**: a genre row's **See all** calls the Discover store's existing `showOnly("genre",
  value)` (as the Genres page does) and navigates to `#/discover`. Recently added's **See all**
  resets Discover to its defaults with the sort set to Recently added (one new store action,
  `showSorted(sort)`). "Nothing working" links to Discover with the health filter set to All
  (FR-015) through the same action with `health: "all"`.
- **Rationale**: reuses the 004 entry point, so Discover behaves exactly as when opened from
  Genres.

## R11 — Performance budget

- **Decision**: `get_home()` with 50,000 channels must take under 150 ms in release builds and
  300 ms in debug builds, as the median of 5 runs after a warm-up (the 007 R14 method). Together
  with rendering, Home shows within 1 second (SC-001).
- **Rationale**: the same budget as a Discover page; one ranked query plus a few `LIMIT` and count
  queries fit in it (measured during implementation).

## R12 — Text and honesty

- **Decision**: fixed texts are in [contracts/ui.md](contracts/ui.md). Health appears only through
  the existing health chip and "checked … ago". No text on Home uses "guaranteed", "live" or
  "online" (SC-004), checked by a test over the rendered page in every state.

## R13 — Docs

- **Decision**: Help → Getting started gains a short paragraph on Home; the README's feature list
  gains a Home section; the product spec §13 gets an italic note for 008 and §7.2 is marked as
  built. No new setting, so Settings and Help → Privacy are unchanged (Home adds no network use).

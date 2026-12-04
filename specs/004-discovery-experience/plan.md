# Implementation Plan: Discovery Experience

**Branch**: `004-discovery-experience` | **Date**: 2026-12-04 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/004-discovery-experience/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow.

## Summary

Let users find channels across all their sources: a searchable, filterable, sortable grid of
channel cards, a detail side panel, and Countries / Languages / Genres pages that open it filtered.
Logos are optional and private by default.

- **One card per stream**: a stored `is_primary` flag marks the first-added turned-on source's copy
  of each stream, recomputed in the same transaction as every source change
  ([research.md](research.md) R1).
- **Search**: a stored, folded `search_text` (name, original name, country, languages, genres) is
  matched word by word with `LIKE '%word%'`: case- and accent-insensitive, inside words, any order
  (R2).
- **Sorting and reliability**: stored `sort_name` and recent success counters make every sort an
  indexed `ORDER BY` (R3).
- **Paging and facets**: `discover_channels` returns a page with totals; `discover_facets` returns
  per-filter counts that respect the other filters. With a 150 ms typing wait, the page (≤ 150 ms)
  keeps cards within 300 ms at 50,000 channels; facets follow within a further 300 ms (R4,
  R5).
- **Logos (opt-in)**: a `logo` URI scheme serves logos by channel ID. Downloads reuse the Phase 3
  safe network client and host gates, accept only PNG/JPEG/GIF/WebP/ICO by signature (≤ 1 MB,
  ≤ 4,096 px), and are cached on disk (100 MB LRU, 7-day reuse, 24-hour failure memory). With the
  setting off nothing is requested (R6–R8).
- **UI**: a virtual card grid with full keyboard support, filter popovers with counts, chips, an
  update notice after scans, session memory, a shared detail panel, and three browse pages (R10,
  R11).
- **Schema**: migration `0004_discovery` (v4) adds the derived channel columns and the
  `logo_cache` table, back-filled by a Rust hook in the same transaction (R9,
  [data-model.md](data-model.md)).

## Technical Context

**Language/Version**: Rust stable 1.100 (MSVC, edition 2024) and TypeScript 6 (strict)

**Primary Dependencies**:
- **Existing**: Tauri 2, rusqlite 0.43 (bundled SQLite), rusqlite_migration 2.9, ts-rs,
  `unicode-normalization`, `sha2`, `reqwest` + the Phase 3 `net/` module, tokio, React 19,
  react-router, Zustand, Radix, `@tanstack/react-virtual`, `lucide-react`.
- **New**: `imagesize` (Rust; header-only image dimensions). No new frontend packages.
- **Build setting**: `[profile.dev.package.libsqlite3-sys] opt-level = 3`, so timing tests measure
  an optimized SQLite in debug builds (R4).

**Storage**: SQLite v3 → v4 through migration `0004_discovery` (additive, with a back-fill hook).
Logo files in the app cache directory, outside the database.

**Testing**:
- **Rust unit tests**: folding, query words and escaping, where-clause building, primary
  recompute, image signatures and dimensions, cache eviction.
- **Rust integration tests**: `tests/discover.rs` (fixture library; table-driven search, filters,
  facets and sorts; 50,000-channel timing), `tests/logos.rs` (local `wiremock`), and
  `tests/migrations.rs` (v3 → v4).
- **Vitest** with `mockIPC` for Discover, grid keyboard, detail panel, browse pages and the logo
  setting.
- **Excluded**: no public internet in automated tests.

**Target Platform**: Windows 10 1809+ / 11 x64, WebView2

**Project Type**: desktop-app (Tauri: Rust backend + React frontend)

**Performance Goals**:
- First cards within 1 s of opening Discover with 50,000 channels (SC-002).
- Cards within 300 ms after typing stops or a filter changes: 150 ms wait + page and counts
  ≤ 150 ms; facets ≤ 300 ms after that (SC-002).
- No main-thread stall over 100 ms while scrolling a 50,000-card grid (SC-003).

**Constraints**:
- Every user value reaches SQL as a bound parameter; the search is plain text (FR-005).
- No stream or logo address is sent to the webview or written to logs (hosts only).
- With Show channel logos off: 0 network requests from browsing (SC-008).
- Logos: public addresses only, ≤ 1 MB, raster formats by signature, ≤ 4,096 px, 4 downloads at
  once, per-host gates shared with scans, cache ≤ 100 MB.
- Capabilities stay `core:default` and `log:default`. The CSP gains `img-src` for the logo scheme.
- Pages ≤ 200 items; the webview never receives the whole result set (Principle V).

**Scale/Scope**:
- 3 new commands, 3 changed commands (`get_channel`, `check_channel`, settings) and 1 URI scheme.
- 1 migration, 1 table, 5 channel columns.
- Rust: `db/discover.rs`, `discovery/primary.rs`, `discovery/normalize/fold.rs`, `logos/`
  (3 files), `commands/discover.rs`.
- UI: Discover page, card grid, filter bar, detail panel extraction, three browse pages, one
  setting.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

Checked against constitution v1.1.0.

| Principle | Gate | Status |
|---|---|---|
| I. Lawful Sources | No new sources or crawling. Logos are fetched only from the address the catalog gives, without following links in content. Every listing keeps its source attribution, and the detail panel lists every source with "User-provided" where applicable | ✅ Pass |
| II. Untrusted Input & Least Privilege | Search text and filter values are bound SQL parameters with length and count limits (R2, R4). Logo downloads use the Phase 3 client: http/https only, private and loopback blocked through the resolver, redirects re-checked, timeout and 1 MB cap; formats decided by signature, SVG refused, dimensions capped (R7). Logos are requested only after the user turns them on, with the IP disclosure stated (FR-020). Logs carry hosts only. No new capabilities; only a CSP `img-src` entry for the app's own scheme (R6) | ✅ Pass |
| III. Honest Health | Default view is Working & unstable (as in Phase 3); Not working and Not checked yet stay reachable through the Health filter and are never deleted. Health shows label, icon and last-checked time; no "guaranteed" wording. Reliability sort orders by health and real check history only | ✅ Pass |
| IV. Tests Alongside (NON-NEGOTIABLE) | Folding, query building, primary recompute, image checks and the cache each ship with unit tests written first. Integration tests use fixtures and local `wiremock` only; the v3 → v4 migration is tested; malformed and hostile search input and hostile images are covered. Acceptance-critical UI (search, filters, keyboard grid, update notice, focus return, no `<img>` when off) has Vitest tests (R12) | ✅ Pass |
| V. Layered Architecture & Typed Contracts | `db/discover.rs`, `discovery/primary.rs`, `fold.rs` and `logos/` are Tauri-free; commands and the URI-scheme handler are thin glue. All types are ts-rs generated. Large collections are paged (≤ 200) and facets are aggregates; no event carries listings | ✅ Pass |
| VI. Local-First & Migrations | Additive migration 0004 with a transactional back-fill and an upgrade test. Discover state is session-only. Logo cache is local and deleted when the setting is turned off. Playlists untouched; no telemetry | ✅ Pass |
| VII. Responsive, Incremental | Queries run off the UI thread on the database worker; facets load after the first page; results are debounced; the grid is virtualized. Scans keep running independently, and the result set never reshuffles under the user (update notice). Scope is Phase 4 only: no playback, playlists or Home | ✅ Pass |
| Tech constraints | Same stack; one small Rust crate with a stated reason; no new frontend package | ✅ Pass |
| Workflow gates | [quickstart.md](quickstart.md) lists the full gate and manual scenarios S1–S13. The README gains "Finding channels" and "Channel logos" notes; the product spec already records the Phase 4 decisions | ✅ Pass |

**Post-design re-check (after Phase 1 artifacts)**: ✅ All gates still pass.
- The only new network path is logo download; it is unreachable while the setting is off (the
  handler returns before any lookup) and goes through the same `Net` policy as stream checks.
- Channel IDs are the only identifiers the webview sends for logos; addresses never cross the
  bridge.
- No Complexity Tracking entries are needed. The stored derived columns (R1–R3) are the simplest
  design that meets SC-002; the alternatives were measured against it in research.md.

## Project Structure

### Documentation (this feature)

```text
specs/004-discovery-experience/
├── plan.md              # This file
├── research.md          # Phase 0 output (R1–R12)
├── data-model.md        # Phase 1 output (migration 0004, derived channel fields, logo cache, query)
├── quickstart.md        # Phase 1 output (gate + manual scenarios S1–S13)
├── contracts/
│   ├── commands.md      # 3 new commands, changed types, logo protocol
│   └── ui.md            # Discover, cards, grid keys, detail panel, browse pages, logo setting
├── checklists/
│   └── requirements.md  # Spec quality checklist
└── tasks.md             # /speckit-tasks output (not created here)
```

### Source Code (repository root)

New (+) and changed (~) files only.

```text
docs/samples/discover_samples.m3u            # + manual test entries (quickstart.md)
README.md                                    # ~ finding channels, channel logos, privacy note

src-tauri/
├── Cargo.toml                               # ~ imagesize; dev profile opt-level for libsqlite3-sys
├── tauri.conf.json                          # ~ CSP img-src for the logo scheme
├── src/
│   ├── lib.rs                               # ~ register logo URI scheme and new commands
│   ├── state.rs                             # ~ holds the LogoService
│   ├── discovery/
│   │   ├── primary.rs                       # + recompute primaries for stream keys (R1)
│   │   └── normalize/fold.rs                # + fold() and search_text builder (R2)
│   ├── logos/                               # + Tauri-free
│   │   ├── mod.rs                           #   LogoService: serve(channel_id), on/off, cancellation
│   │   ├── fetch.rs                         #   bounded download, signature + dimension checks (R7)
│   │   └── cache.rs                         #   files + logo_cache rows, freshness, LRU (R8)
│   ├── db/
│   │   ├── mod.rs                           # ~ register 0004 with the back-fill hook
│   │   ├── migrations/0004_discovery.sql    # +
│   │   ├── discover.rs                      # + where-clause builder, page, facets, browse (R4, R5)
│   │   ├── channels.rs                      # ~ write search_text/sort_name; primaries after import; detail sources
│   │   ├── sources.rs                       # ~ recompute primaries on enable/disable/remove
│   │   ├── health.rs                        # ~ maintain recent_ok/recent_total
│   │   └── settings.rs                      # ~ show_channel_logos
│   ├── models/
│   │   ├── discover.rs                      # + DiscoverQuery, DiscoverSort, ChannelCard, DiscoverPage, FacetValue, DiscoverFacets, BrowseKind, BrowseEntry
│   │   ├── channel.rs                       # ~ ChannelSourceRef, ChannelDetail.sources, hasLogo
│   │   └── settings.rs                      # ~ showChannelLogos
│   └── commands/
│       ├── discover.rs                      # + discover_channels, discover_facets, list_browse_entries
│       └── settings.rs                      # ~ turning logos off clears the cache
└── tests/
    ├── common/mod.rs                        # ~ fixture library builder, bulk insert helper
    ├── discover.rs                          # +
    ├── logos.rs                             # +
    └── migrations.rs                        # ~ v3 → v4

src/
├── app/router.tsx                           # ~ (routes exist; pages replaced)
├── lib/tauri.ts                             # ~ discover wrappers
├── lib/bindings/                            # ~ regenerated
├── lib/initials.ts                          # + placeholder initials and tile shade
├── stores/discoverStore.ts                  # + query, pages, facets, scroll, stale (R10)
├── components/
│   ├── ChannelLogo.tsx                      # + <img> only when the setting is on
│   └── ChannelDetailPanel.tsx               # + extracted from SourceChannelsPage (shared)
└── features/
    ├── discover/
    │   ├── DiscoverPage.tsx                 # ~ replaces the placeholder
    │   ├── ChannelGrid.tsx                  # + virtual grid, roving focus, roles (R11)
    │   ├── ChannelCard.tsx                  # +
    │   ├── FilterBar.tsx                    # + filter popovers, chips, Clear all, sort
    │   ├── UpdateNotice.tsx                 # +
    │   └── *.test.tsx                       # +
    ├── browse/BrowsePage.tsx                # + shared by Countries, Languages, Genres
    ├── countries/, languages/, genres/      # ~ render BrowsePage with their kind
    └── settings/
        ├── settingsRules.ts                 # ~ Show channel logos field
        ├── SettingsPage.tsx                 # ~ section title
        └── sources/SourceChannelsPage.tsx   # ~ uses ChannelDetailPanel
```

**Structure Decision**: follows the product spec §8 layout and the Phase 3 pattern.
- **Rust**: discovery queries, primary selection, folding and logo handling are Tauri-free
  modules, testable without a window (Principle V). The logo URI handler and commands only
  translate between Tauri and these modules.
- **Frontend**: Discover owns its store and components under `features/discover`; the detail panel
  and logo component become shared components, since the per-source page and Discover both use
  them.

## Complexity Tracking

No constitution violations; table intentionally empty.

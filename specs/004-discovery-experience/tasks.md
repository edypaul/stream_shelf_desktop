# Tasks: Discovery Experience

**Input**: Design documents from `/specs/004-discovery-experience/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ (commands.md, ui.md), quickstart.md

**Tests**: Required. Constitution Principle IV makes tests mandatory for every normalizer, query builder and repository, and for UI behaviour that acceptance depends on. Test tasks come before the implementation they cover and should fail first. Automated tests use only local fixtures and local `wiremock` servers (research.md R12).

**Organization**: Tasks are grouped by user story, so each story can be implemented and tested on its own. Channel logos (FR-020–FR-020d) are cross-cutting and get their own phase after the stories.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Which user story this task belongs to (US1–US4)

## Path Conventions

- Backend: `src-tauri/src/`, tests in `src-tauri/tests/`
- Frontend: `src/`, tests beside components (`*.test.tsx`)
- Generated bindings: `src/lib/bindings/` (written by `cargo test`)

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependency, build setting, module skeletons, fixtures.

- [X] T001 Update `src-tauri/Cargo.toml`: add `imagesize` (research.md "Dependencies added") and `[profile.dev.package.libsqlite3-sys] opt-level = 3` (research.md R4). Run `cargo build`; confirm capabilities are unchanged.
- [X] T002 Create empty module skeletons with doc comments stating they are Tauri-free, and declare them:
  - `src-tauri/src/discovery/normalize/fold.rs` (in `normalize/mod.rs`)
  - `src-tauri/src/discovery/primary.rs` (in `discovery/mod.rs`)
  - `src-tauri/src/db/discover.rs` (in `db/mod.rs`)
  - `src-tauri/src/models/discover.rs` (in `models/mod.rs`)
  - `src-tauri/src/logos/mod.rs` with `fetch.rs` and `cache.rs` (in `lib.rs`)
  - `src-tauri/src/commands/discover.rs` (in `commands/mod.rs`)
- [X] T003 [P] Extend `src-tauri/tests/common/mod.rs` with a fixture-library builder: sources with known `created_at` order, channels with given names, countries (including none), language codes, genres, health and check history, plus a fast bulk-insert helper for 50,000 channels.
- [X] T004 [P] Create `docs/samples/discover_samples.m3u` as described in quickstart.md "Manual test material" (about 40 entries; accented and non-Latin names; one entry without country; three streams shared with `health_samples.m3u`; `.invalid` hosts except the Apple example).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Schema v4, folding, primary selection, success counters and shared types. Every story depends on them.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

### Tests for Foundation

- [X] T005 [P] Add `phase3_database_upgrades_to_v4` to `src-tauri/tests/migrations.rs`: a v3 database with two sources sharing a stream, accented names, languages, genres and health history upgrades with every row kept; data-model.md `Channel.isPrimary` is 1 only for the older source's copy, `Channel.searchText` and `Channel.sortName` are folded, `Channel.recentOk`/`Channel.recentTotal` match the history, and the `logo_cache` table and indexes exist. Update the supported version to 4 and fix other version assertions.
- [X] T006 [P] Write unit tests in `src-tauri/src/discovery/normalize/fold.rs`: case and accents removed ("Telefé" → "telefe"), compatibility forms folded, Cyrillic and Arabic kept (lower-cased where applicable), whitespace collapsed, empty input; the search-text builder joins name, original name, country name, language names and genre labels.
- [X] T007 [P] Write unit tests in `src-tauri/src/discovery/primary.rs` (in-memory DB): for each stream key the first-created turned-on source's channel is primary; turning that source off moves the primary to the next source; turning it back on moves it back; removing a source; a stream only in turned-off sources has no primary; exactly one primary per stream key (invariant helper reused by later tests).
- [X] T008 [P] Add tests to `src-tauri/tests/scan_lifecycle.rs`: recording results updates data-model.md `Channel.recentOk` and `Channel.recentTotal` together with history pruning (21 checks → total 20); Unstable counts as ok.

### Implementation for Foundation

- [X] T009 Write `src-tauri/src/db/migrations/0004_discovery.sql` per data-model.md: `Channel.isPrimary`, `Channel.searchText`, `Channel.sortName`, `Channel.recentOk`, `Channel.recentTotal`, the four `idx_channels_primary_*` indexes, and the `logo_cache` table (`LogoCache.urlHash`, `LogoCache.format`, `LogoCache.bytes`, `LogoCache.fetchedAt`, `LogoCache.lastUsedAt`, `LogoCache.failedUntil`) with `idx_logo_cache_used`. Counters are back-filled in SQL from `health_checks`.
- [X] T010 Implement `fold()` and `search_text()` in `src-tauri/src/discovery/normalize/fold.rs` (research.md R2). Make T006 pass.
- [X] T011 Implement `recompute(tx, stream_keys)` and `recompute_all(tx)` in `src-tauri/src/discovery/primary.rs` (research.md R1). Make T007 pass.
- [X] T012 Register 0004 in `src-tauri/src/db/mod.rs` with `M::up_with_hook`; the hook fills `search_text`/`sort_name` for every channel and calls `recompute_all` (research.md R9). Expose that refresh as a public function and call it, with the `recent_ok`/`recent_total` back-fill, at the end of `Env::bulk_library` in `src-tauri/tests/common/mod.rs`, which inserts rows directly. Make T005 pass.
- [X] T013 Keep the derived columns current on every write:
  - `src-tauri/src/db/channels.rs` `apply_import_from`: write `search_text` and `sort_name` for inserted and updated channels, then `primary::recompute` for every touched stream key, in the same transaction
  - `src-tauri/src/db/sources.rs`: `set_source_enabled` and `remove_source` recompute primaries for the source's stream keys in the same transaction
  - `src-tauri/src/db/health.rs` `record_results`: maintain `recent_ok`/`recent_total` with history pruning. Make T008 pass.
- [X] T014 [P] Create the shared types in `src-tauri/src/models/discover.rs` per contracts/commands.md "Types": `DiscoverSort`, `DiscoverQuery` (data-model.md `DiscoverQuery.text`, `DiscoverQuery.countries`, `DiscoverQuery.languages`, `DiscoverQuery.genres`, `DiscoverQuery.sources`, `DiscoverQuery.health`, `DiscoverQuery.sort` with their limits as a `validate()` method), `ChannelCard`, `DiscoverPage`, `FacetValue`, `DiscoverFacets`, `BrowseKind`, `BrowseEntry`; add `ChannelSourceRef` and `ChannelDetail.sources`/`hasLogo` to `src-tauri/src/models/channel.rs`. All with ts-rs export.
- [X] T015 [P] Add data-model.md `Settings.showChannelLogos` (default `false`) to `Settings` and `SettingsPatch` in `src-tauri/src/models/settings.rs` and its persistence in `src-tauri/src/db/settings.rs`, with a settings-repository test for the default and round-trip.

**Checkpoint**: Schema v4 with consistent derived data; all Phase 1–3 tests still pass.

---

## Phase 3: User Story 1 - Search across all channels (Priority: P1) 🎯 MVP

**Goal**: Discover shows one card per stream from all turned-on sources, searchable as you type, with the default health view, counts, empty states, live health and the update notice.

**Independent Test**: Import two sources sharing channels, check them, open Discover; search by part of the clean name, by the original name and by country name; the shared stream appears once and Not working channels stay hidden by default (spec US1).

### Tests for User Story 1

- [X] T016 [P] [US1] Write unit tests in `src-tauri/src/db/discover.rs` for the where-clause builder: text split into ≤ 8 folded words of ≤ 64 characters, input cut at 200 characters, `%`, `_` and `\` matched as plain text (research.md R2), every value a bound parameter, health condition per `HealthFilter`, only primaries of turned-on sources.
- [X] T017 [P] [US1] Write `src-tauri/tests/discover.rs` US1 cases on the fixture library: search inside words ("news" finds "Euronews"), any word order, accents and case ignored, original-name and country-name matches, special characters and 250-character input never error; `shared_stream_listed_once`; `turned_off_source_hidden`; `default_health_hides_not_working_and_not_checked`; `total` and `hiddenByHealth` correct; Name sort ignores accents; `fifty_thousand_channels_answer_quickly` (first page + `total` + `hiddenByHealth` < 150 ms; SC-002).
- [X] T018 [P] [US1] Write Vitest tests in `src/features/discover/DiscoverPage.test.tsx` (mockIPC): grid appears with counts; typing waits 150 ms, then makes one `discover_channels` call, with facets requested only after the page arrives; "N hidden by health filter" switches to All; no-sources and no-matches empty states; polite "N channels found" after results, not per keystroke; Ctrl+F focuses the search; Escape clears it; health patches from `channel-health-updated` change a card in place without a reload; after `scan-status` goes idle following a scan, "Channel health changed — Update results" appears and choosing it reloads from offset 0.
- [X] T019 [P] [US1] Write Vitest tests in `src/features/discover/ChannelGrid.test.tsx`: `grid` roles with `aria-rowcount`/`aria-colcount`; one tabbable card; arrows, Home/End, Ctrl+Home/End and Page Up/Down move focus per contracts/ui.md "Grid keyboard"; card accessible names include country and health; a right-to-left name ("الجزيرة") renders with `dir="auto"`; a card for a removed channel shows "This channel is no longer in your sources".

### Implementation for User Story 1

- [X] T020 [US1] Implement the where-clause builder and `page()` in `src-tauri/src/db/discover.rs` (research.md R2, R4) for text, health and the Name sort, returning `DiscoverPage` with `total` and `hiddenByHealth`; each `ChannelCard.hasLogo` is `logo_url IS NOT NULL` (the address itself is never returned). Make T016 and the US1 cases of T017 pass.
- [X] T021 [US1] Add the `discover_channels` command in `src-tauri/src/commands/discover.rs` (validates the query, runs on the database worker, maps errors) and register it in `src-tauri/src/lib.rs`.
- [X] T022 [US1] Add the `discoverChannels` wrapper to `src/lib/tauri.ts` and create `src/stores/discoverStore.ts` (research.md R10): query, pages by offset, totals, scroll offset, `stale`; debounced reload; health patches through `patchChannel`; `stale` set on scan end with checks or catalog refreshes and on source changes from `sourcesStore`.
- [X] T023 [P] [US1] Create `src/lib/initials.ts` (initials and tile shade from a name hash) with unit tests, and `src/components/ChannelLogo.tsx` rendering only the placeholder for now (the logo `<img>` arrives in T047).
- [X] T024 [US1] Create `src/features/discover/ChannelCard.tsx` (name with `dir="auto"` and the full name in `title`) and `src/features/discover/ChannelGrid.tsx` (research.md R11: virtual rows, page requests near the viewport, roving focus, roles, keys). Make T019 pass.
- [X] T025 [US1] Replace `src/features/discover/DiscoverPage.tsx`: search box, counts line, hidden-by-health button, empty states, loading and error states, live region, `UpdateNotice.tsx`, Ctrl+F handling (contracts/ui.md "Discover"). Make T018 pass.

**Checkpoint**: Users can find a validated channel by search (phase acceptance, first half).

---

## Phase 4: User Story 2 - Filter and sort (Priority: P2)

**Goal**: Country, Language, Genre, Health and Source filters with counts, chips and Clear all; four sorts; session memory.

**Independent Test**: On the fixture library, apply each filter alone and combined with a search; compare shown channels, counts and the order of every sort with the expected lists (spec US2).

### Tests for User Story 2

- [X] T026 [P] [US2] Extend `src-tauri/tests/discover.rs` with table-driven US2 cases (SC-004): each filter alone; several values in one filter (union); filters combined (intersection); Unknown country and language; source filter including a turned-off source ID (matches nothing); facets count values given the search and the other filters, keep chosen values with 0; health counts; Country, Recently added and Reliability sorts (health rank, then success share from `Channel.recentOk`/`Channel.recentTotal`, then name); over-long filter lists are a `validation` error; facets under 300 ms at 50,000 channels (SC-002).
- [X] T027 [P] [US2] Write Vitest tests in `src/features/discover/FilterBar.test.tsx`: each filter popover lists values with counts and a filter box above 12 values; multi-select; Health single choice with Phase 3 wording; chips with "Remove filter: …" names; Clear all keeps the sort; sort select; returning to Discover in the same session restores query, results and scroll position (FR-013).

### Implementation for User Story 2

- [X] T028 [US2] Extend `src-tauri/src/db/discover.rs` with the country, language, genre and source conditions (research.md R5), the `skip` parameter, `facets()` and the three other sorts (research.md R3). Make T026 pass.
- [X] T029 [US2] Add the `discover_facets` command in `src-tauri/src/commands/discover.rs` and register it.
- [X] T030 [US2] Add the `discoverFacets` wrapper; load facets after each page in `src/stores/discoverStore.ts`; keep the query, pages and scroll offset for the session.
- [X] T031 [US2] Create `src/features/discover/FilterBar.tsx` (popovers, chips, Clear all, sort select) and mount it in `DiscoverPage.tsx`. Make T027 pass.

**Checkpoint**: Search and filters together meet the phase acceptance criterion.

---

## Phase 5: User Story 3 - Channel details (Priority: P2)

**Goal**: A side panel with every field, every source and Check again, shared with the per-source page.

**Independent Test**: Open the detail view of a fixture channel in two sources; compare every field with the stored values; run Check again; close and confirm focus returns to the card (spec US3).

### Tests for User Story 3

- [X] T032 [P] [US3] Add tests to `src-tauri/tests/channel_health_queries.rs`: `get_channel` lists every turned-on source holding the stream, the primary's source first, with attribution and `userProvided`; a turned-off source is omitted; `hasLogo` reflects a stored logo address; `not_found` for a removed channel.
- [X] T033 [P] [US3] Write Vitest tests in `src/components/ChannelDetailPanel.test.tsx`: all fields with "Unknown" for missing values; "Originally: …" only when the name was cleaned; sources list with the "User-provided" tag; Check again updates the panel and the card; Escape and Close return focus to the opening card; a missing channel shows "This channel is no longer in your sources". Keep `SourceChannelsHealth.test.tsx` passing.

### Implementation for User Story 3

- [X] T034 [US3] Extend `detail()` in `src-tauri/src/db/channels.rs` with `sources` and `hasLogo` (contracts/commands.md `get_channel`). Make T032 pass.
- [X] T035 [US3] Extract the Phase 3 detail panel from `src/features/settings/sources/SourceChannelsPage.tsx` into `src/components/ChannelDetailPanel.tsx`, add the Discover fields and sources list (contracts/ui.md "Channel detail panel"; title with `dir="auto"`), and use it from both pages. Make T033 pass.

**Checkpoint**: Search, filters and details work together.

---

## Phase 6: User Story 4 - Browse by country, language, and genre (Priority: P3)

**Goal**: Countries, Languages and Genres list their values with working counts and open Discover filtered.

**Independent Test**: With the fixture library, open each page, compare entries and counts, choose one, and confirm Discover opens with exactly that filter (spec US4).

### Tests for User Story 4

- [X] T036 [P] [US4] Extend `src-tauri/tests/discover.rs` with `list_browse_entries` cases: every value among primaries, counts of Working and Unstable only, entries with 0 still listed, sorted by label with Unknown last for countries and languages.
- [X] T037 [P] [US4] Write Vitest tests in `src/features/browse/BrowsePage.test.tsx`: each page's heading and entries ("1 working channel", "No working channels"); choosing an entry sets only that filter (search empty, health default, sort kept) and navigates to `/discover`; empty state links to Settings.

### Implementation for User Story 4

- [X] T038 [US4] Implement `browse()` in `src-tauri/src/db/discover.rs` and the `list_browse_entries` command. Make T036 pass.
- [X] T039 [US4] Create `src/features/browse/BrowsePage.tsx`, add `listBrowseEntries` and a `showOnly(kind, value)` action to the store, and render it from `src/features/countries/CountriesPage.tsx`, `src/features/languages/LanguagesPage.tsx` and `src/features/genres/GenresPage.tsx`. Make T037 pass. (Depends on US2's filter model, T030.)

**Checkpoint**: All four stories work independently and together.

---

## Phase 7: Opt-in channel logos (cross-cutting, FR-020–FR-020d)

**Purpose**: Show logos only when the user turns them on, downloaded safely and cached within limits.

### Tests for logos

- [X] T040 [P] Write unit tests in `src-tauri/src/logos/fetch.rs`: signature detection for PNG, JPEG, GIF, WebP and ICO; SVG, HTML, empty and truncated data refused; dimensions over 4,096 px refused (via `imagesize`); the declared content type is ignored.
- [X] T041 [P] Write unit tests in `src-tauri/src/logos/cache.rs` (temp dir + in-memory DB): data-model.md `LogoCache.urlHash` file naming; reuse within 7 days of `LogoCache.fetchedAt`; `LogoCache.failedUntil` blocks requests for 24 h; eviction by `LogoCache.lastUsedAt` down to 90 MB once `LogoCache.bytes` total exceeds 100 MB; `last_used_at` written at most once a minute; `LogoCache.format` NULL on failure rows.
- [X] T042 [P] Write `src-tauri/tests/logos.rs` against local `wiremock`: `setting_off_makes_no_requests` (SC-008); 1 MB cap; SVG and HTML refused; oversized dimensions refused; private address and redirect to a private address blocked; failure remembered; served bytes have the detected content type and `nosniff`; at most 4 downloads at once and per-host gates respected; `turning_off_deletes_cache` (FR-020c); `logs_contain_hosts_only` (FR-020d).
- [X] T043 [P] Write Vitest tests: `src/components/ChannelLogo.test.tsx` (no `<img>` when the setting is off or `hasLogo` is false; `<img loading="lazy">` with the `logo.localhost` URL when on; falls back to the placeholder on error) and the Settings field test (label, description text, off by default, Restore defaults turns it off).

### Implementation for logos

- [X] T044 Implement `src-tauri/src/logos/fetch.rs` (research.md R7: shared `Net`, 10 s timeout, 1 MB cap, `Accept: image/*`, signature and dimension checks, host-only logging). Make T040 pass.
- [X] T045 Implement `src-tauri/src/logos/cache.rs` and the `LogoService` in `src-tauri/src/logos/mod.rs` (research.md R8: files in the app cache dir, `logo_cache` rows, 4-download semaphore, cancellation token, `clear()`). Make T041 pass.
- [X] T046 Register the `logo` URI scheme in `src-tauri/src/lib.rs` with `register_asynchronous_uri_scheme_protocol` (contracts/commands.md "Logo protocol"); hold the `LogoService` in `src-tauri/src/state.rs`; add `http://logo.localhost logo:` to `img-src` in `src-tauri/tauri.conf.json`; in `src-tauri/src/commands/settings.rs`, turning data-model.md `Settings.showChannelLogos` off cancels downloads and clears the cache before returning. Make T042 pass.
- [X] T047 Render the logo `<img>` in `src/components/ChannelLogo.tsx` when the setting is on, and add the "Show channel logos" field to `src/features/settings/settingsRules.ts` with the description from contracts/ui.md; rename the section in `src/features/settings/SettingsPage.tsx`. Make T043 pass.

**Checkpoint**: Logos appear only by choice; with the setting off, browsing makes no requests.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [X] T048 [P] Update `README.md` with "Finding channels" (Discover, search rules, filters, sorts, browse pages, update notice) and "Channel logos" (off by default; what turning it on reveals; limits; turning it off deletes the cache).
- [X] T049 [P] Review contrast and accessible names of the new controls (search, filter popovers, chips, sort, cards, grid, update notice, browse links, logo setting) against `src/styles/index.css` tokens; confirm hover and focus effects respect reduced motion. Record the results in `specs/004-discovery-experience/validation.md` (FR-024, FR-025).
- [X] T050 Confirm `docs/StreamShelf_Product_Specification.md` reflects every Phase 4 decision (§6.6 search semantics and the Working & unstable default; §7.2 detail side panel; §13 Phase 4 note) and update it where needed.
- [X] T051 Run the full quality gate from quickstart.md (fmt, clippy `-D warnings`, cargo test, lint, typecheck, vitest, build, binding drift check, capabilities unchanged) and fix all findings. Record the results in `specs/004-discovery-experience/validation.md`.
- [ ] T052 Run quickstart.md manual scenarios S1–S13 on Windows and record pass or fail with notes in `specs/004-discovery-experience/validation.md`.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: no dependencies.
- **Foundational (Phase 2)**: depends on Setup. It blocks every story.
- **US1 (Phase 3)**: depends on Foundational. It is the MVP.
- **US2 (Phase 4)**: depends on US1's query builder, store and page (T020, T022, T025).
- **US3 (Phase 5)**: depends on Foundational; it opens from US1 cards (T024) but its backend (T034) and panel extraction (T035) are independent of US2.
- **US4 (Phase 6)**: backend (T038) depends on Foundational and T028's language/genre conditions; the UI (T039) depends on US2's filter model (T030).
- **Logos (Phase 7)**: depends on Foundational (`logo_cache`, `Settings.showChannelLogos`) and T023 (`ChannelLogo`). Independent of US2–US4.
- **Polish (Phase 8)**: after the stories and logos that are delivered.

### Within Each Story

- Tests are written first and should fail. Then the DB and query code, then commands, then bindings and wrappers, then the UI.
- Re-run all earlier tests after T013, because it changes import, source toggling and result recording used by Phases 2 and 3.

### Parallel Opportunities

- **Setup**: T003 and T004.
- **Foundational**: tests T005–T008 together; T014 and T015 alongside T010–T013.
- **US1**: tests T016–T019 together; T023 alongside T020–T022.
- **US2**: tests T026 and T027.
- **US3**: tests T032 and T033; US3 can run alongside US2 after US1.
- **US4**: tests T036 and T037.
- **Logos**: tests T040–T043 together; the phase can run alongside US2–US4.
- **Polish**: T048 and T049.

---

## Parallel Example: User Story 1

```bash
# Tests first, all independent files:
Task: "T016 where-clause builder unit tests in db/discover.rs"
Task: "T017 tests/discover.rs US1 cases and 50,000-channel timing"
Task: "T018 DiscoverPage.test.tsx"
Task: "T019 ChannelGrid.test.tsx"

# Then, independent implementation:
Task: "T020 db/discover.rs page()"
Task: "T023 initials.ts and placeholder ChannelLogo"
```

## Parallel Example: Logos

```bash
Task: "T040 logos/fetch.rs unit tests"
Task: "T041 logos/cache.rs unit tests"
Task: "T042 tests/logos.rs"
Task: "T043 ChannelLogo and settings field Vitest tests"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 1 Setup → Phase 2 Foundational (schema v4, folding, primaries, counters).
2. Phase 3 US1: Discover with search, the default health view, counts and the update notice.
3. **Stop and validate**: a user can already find a validated channel by search.

### Incremental Delivery

1. US1 → MVP: search across all sources.
2. US2 → filters, counts and sorts. This completes the phase acceptance criterion ("using search and filters").
3. US3 → details and multi-source attribution.
4. US4 → browse pages.
5. Logos → opt-in logos with safe downloads.
6. Polish → docs, accessibility review, the gate and the manual scenarios. Then stop for review before Phase 5 (constitution Principle VII).

---

## Notes

- [P] tasks touch different files and have no unfinished dependencies.
- Every data-model.md constrained field is cited by the task that implements it: `Channel.isPrimary` (T005, T009, T011), `Channel.searchText` and `Channel.sortName` (T005, T009, T010, T013), `Channel.recentOk`/`Channel.recentTotal` (T008, T009, T013, T026), `LogoCache.*` (T009, T041, T045), `Settings.showChannelLogos` (T015, T046) and `DiscoverQuery.*` (T014, T016, T020, T028).
- Never commit the local database, the logo cache, or real broadcast content. Fixtures use `example.*`, `*.test` or `*.invalid` hosts and generated image bytes.

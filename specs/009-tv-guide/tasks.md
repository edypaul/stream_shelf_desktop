# Tasks: TV Guide

**Input**: Design documents from `/specs/009-tv-guide/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ (commands.md, ui.md), quickstart.md

**Tests**: Required. Constitution Principle IV: the parser, time handling, limits, matching, repository and migration each ship with tests, written first and seen failing. Automated tests use local fixture files and local wiremock servers only; none contacts the internet. Contrast themes, text size and real web guides are manual (quickstart.md G1–G6).

**Organization**: User Story 2 (guide sources) comes before User Story 1 (Now and Next) because Now and Next needs a guide to exist; both are P1 and together form the MVP. User Story 3 (P3) depends on US2.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Which user story this task belongs to (US1–US3)

## Path Conventions

- Backend: `src-tauri/src/`, tests in `src-tauri/tests/`, fixtures in `src-tauri/tests/fixtures/guides/`
- Frontend: `src/`, tests beside components (`*.test.tsx`)
- Generated bindings: `src/lib/bindings/` (written by `cargo test`)

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependencies, module skeletons, fixtures, test helpers.

- [X] T001 Add `quick-xml` and `flate2` (pure-Rust backend) to `src-tauri/Cargo.toml` with a comment pointing to research.md R13. Create module skeletons with doc comments and declare them: `src-tauri/src/guide/mod.rs`, `guide/xmltv.rs`, `guide/times.rs`, `guide/names.rs` (all Tauri-free), `src-tauri/src/guide_fetch.rs`, `src-tauri/src/db/guides.rs`, `src-tauri/src/models/guide.rs`, `src-tauri/src/state/guides.rs`, `src-tauri/src/commands/guides.rs`, `src-tauri/tests/guide.rs`; frontend `src/features/settings/guides/` (empty exports) and `src/components/NowNext.tsx`.
- [X] T002 [P] Fixture guides in `src-tauri/tests/fixtures/guides/`:
  - `sample.xml`: 4 channels (one with an upper-case ID, two sharing a display name), programmes with `+0100`, `-0500` and no offset, the short `YYYYMMDDhhmm` form, a missing `stop`, an overlapping and an exact duplicate programme, one for an unknown channel, one ending before it starts, one far outside the window, descriptions with control characters and a 1,500-character title, a `generator-info-name`;
  - `doctype.xml` (DOCTYPE), `entity.xml` (custom entity reference), `nesting.xml` (20 levels), `latin1.xml` (`encoding="ISO-8859-1"`), `not_xmltv.xml` (valid XML, other root), `truncated.xml.gz`.
  Times in fixtures are relative placeholders (`{NOW+2h}`) that a test helper fills, so the window logic is testable on any date. Large and gzip-bomb inputs are generated in tests, not stored.
  As built: `external.xml` (an external entity in an internal subset) was added; the truncated gzip is made in the test from `sample.xml`; `sample.xml` carries `<!DOCTYPE tv SYSTEM "xmltv.dtd">`, which is accepted (spec FR-003 refined, research.md R1).
- [X] T003 [P] Extend `src-tauri/tests/common/mod.rs`: `guide_text(name)` (fixture with placeholders filled), `write_guide(name, bytes)`, `gzip(bytes)`, `serve_guide(server, path, bytes, etag)`, and `env.add_guide_file(path)` / `env.add_guide_url(url)` through `AppState`.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Names, times, the streaming reader with its limits, storage and the migration. Every story needs them.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

  As built: `guide_text`, `gzip`, `serve_guide` and `env.write_guide` now; `env.add_guide_file` / `env.add_guide_url` come with T016, when the `AppState` methods they call exist.
- [X] T004 [P] Unit tests first in `src-tauri/src/guide/names.rs`: `id_key` lowercases (data-model.md `guide_channels.id_key`); `name_key` keeps only lowercase letters and digits, Unicode-aware ("BBC One", "bbc-one", "BBC  ONE!" → `bbcone`; "Télé 5" → `télé5`; "BBC One HD" ≠ "BBC One") (data-model.md `guide_channels.name_key`).
- [X] T005 Implement `src-tauri/src/guide/names.rs` (research.md R7).
- [X] T006 [P] Unit tests first in `src-tauri/src/guide/times.rs`: `YYYYMMDDhhmmss ±hhmm`, `YYYYMMDDhhmmss`, `YYYYMMDDhhmm` and `YYYYMMDDhhmm ±hhmm` to UTC; no offset flagged; invalid dates, hours and offsets rejected; a programme crossing a daylight-saving change keeps its true length.
- [X] T007 Implement `src-tauri/src/guide/times.rs` (research.md R6), returning UTC moments as the database's RFC 3339 form.
- [X] T008 Unit tests first in `src-tauri/src/guide/xmltv.rs` and `guide/mod.rs` with T002's fixtures:
  - `sample.xml` reads: channels with data-model.md `guide_channels.channel_id`, `guide_channels.display_name` (first one, cleaned, ≤ 200) and `guide_channels.name_unique`; programmes with data-model.md `programmes.title` (≤ 200, "Untitled programme" when empty), `programmes.description` (≤ 1,000, control characters removed), `programmes.start_at` and `programmes.end_at` (missing stop → next start; last one null); duplicates kept once; overlaps resolved; the report counts (data-model.md "GuideReport": `withoutOffset`, `outsideWindow`, skipped reasons); `guide_sources.attribution` from `generator-info-name` (≤ 200);
  - refusals with their `GuideError` code and nothing returned: `doctype.xml` and `entity.xml` → `unsafe_xml`, `nesting.xml` → `unsafe_xml`, `latin1.xml` → `unsupported_encoding`, `not_xmltv.xml` → `not_xmltv`, `truncated.xml.gz` → `damaged`;
  - limits from data-model.md "Constants": a generated gzip bomb stops at `GUIDE_UNPACKED_MAX` with `too_large_unpacked`; 20,001 generated channels → `too_many_channels`; 1,000,001 generated programmes → `too_many_programmes`; gzip is detected by its first bytes, not its name;
  - the window (`WINDOW_BACK`, `WINDOW_AHEAD`) keeps only programmes ending after now − 6 h and starting before now + 72 h.
- [X] T009 Implement the read pipeline in `src-tauri/src/guide/mod.rs` (bytes or file → gzip detection → counting reader with the limits → parser) and the streaming parser in `src-tauri/src/guide/xmltv.rs` with `quick-xml`: refuse DOCTYPE and any non-predefined entity, nesting deeper than 16, non-UTF-8 declared encodings; never fetch anything referenced (research.md R1, R2, R5, R6, R11).
- [X] T010 [P] Migration `src-tauri/src/db/migrations/0007_tv_guide.sql` registered in `src-tauri/src/db/mod.rs`: tables data-model.md `guide_sources` (with `guide_sources.name`, 1–80 characters, `guide_sources.location`, `guide_sources.kind`, `guide_sources.enabled`, `guide_sources.added_at`, `guide_sources.last_read_at`, `guide_sources.last_report`, `guide_sources.last_error`, `guide_sources.last_error_at`, `guide_sources.etag`, `guide_sources.last_modified`), `guide_channels` (with `guide_channels.guide_id` cascading on delete) and `programmes` (with `programmes.guide_channel_id` cascading on delete) and their indexes, and column data-model.md `sources.guide_url`. Test `v6_upgrades_to_v7_with_a_backup` in `src-tauri/tests/migrations.rs` (a v6 store upgrades, a `backups/streamshelf-v6-….db` is written first, data kept), and update the schema-version expectations.
- [X] T011 [P] Types in `src-tauri/src/models/guide.rs`, exported with ts-rs: data-model.md `GuideSummary`, `GuideReport`, `GuideError`, `GuideOutcome` (tagged by `status`), `NowNext` and `Programme`. `GuideSummary` carries `display` (file name or host + path), never the address.
- [X] T012 Unit tests first in `src-tauri/src/db/guides.rs`: replace a guide's channels and programmes in one transaction (a failure leaves the old data); list in `added_at` order; enable/disable; rename (data-model.md `guide_sources.name`, 1–80); remove cascades to channels and programmes and leaves `channels` untouched; `prune(now)` deletes programmes ending before now − 6 h; a successful read sets data-model.md `guide_sources.last_read_at` and `guide_sources.last_report` and clears `guide_sources.last_error` and `guide_sources.last_error_at`; a failed refresh sets those two and keeps the rest; `now_next(conn, channel_id, now)` for each rule in spec FR-011 (ID ignoring case; name only when unique and only when no guide has an ID match; first-added guide wins; another guide fills a gap; turned-off guides ignored; `match: none` for unmatched or unknown channels).
- [X] T013 Implement `src-tauri/src/db/guides.rs` (research.md R4, R5, R7, R8), with `now_next` using the `(guide_channel_id, start_at)` index.

**Checkpoint**: guides can be read, stored and queried; stories can start.

---

## Phase 3: User Story 2 - Add and manage guide sources (Priority: P1) 🎯 MVP

**Goal**: Settings → TV guide: add from file or address, report, refresh, update, on/off, rename, remove; refresh during checks.

**Independent Test**: quickstart.md G1, G3, G4; the tests below.

### Tests for User Story 2

- [X] T014 [P] [US2] Integration tests in `src-tauri/tests/guide.rs`:
  - `add_file_guide_reports_counts_and_matches` (report fields; `matchedChannels` counts ID and name matches);
  - `add_web_guide_plain_and_gzip` (wiremock), `refresh_not_modified_reads_nothing` (ETag), `failed_refresh_keeps_programmes_and_records_the_reason`;
  - `hostile_files_are_refused_and_change_nothing` (each fixture refusal, plus an existing guide's data unchanged on a refused update);
  - `blocked_and_already_added_addresses_are_refused`; `downloads_over_100_mb_are_refused` (served body over the cap);
  - `off_hides_programmes_and_keeps_them`, `remove_deletes_programmes_not_channels`, `rename_validates_length`;
  - `due_web_guides_refresh_with_catalogs` (a check refreshes a guide older than 12 hours and skips a fresh one) and `a_busy_import_blocks_guide_reads`;
  - `summaries_and_logs_carry_no_address_or_titles` (serialized summaries and captured logs contain no full address, path, guide name or programme text).
- [X] T015 [P] [US2] Vitest `src/features/settings/guides/GuidesSection.test.tsx`: empty state; add from file and from address (dialogs, report, errors as plain text); rows (attribution or "Added by you", badge and display, counts, last refresh failed); Refresh now / Update from file; switch; Remove confirmation; "Reading…" disables other actions; contracts/ui.md "Settings → TV guide" texts.

### Implementation for User Story 2

- [X] T016 [US2] `src-tauri/src/guide_fetch.rs`: add and refresh web guides through `net::fetch::fetch_bounded` with `GUIDE_DOWNLOAD_MAX`, the catalog address rules and conditional requests from data-model.md `guide_sources.etag` and `guide_sources.last_modified` (updated after each read); `refresh_due` for guides older than `GUIDE_REFRESH_AFTER` (data-model.md "Constants"); host-only logs (research.md R3, R9). File guides read in `src-tauri/src/state/guides.rs` from the picked path (only the file name is stored in data-model.md `guide_sources.location`).
- [X] T017 [US2] Commands in `src-tauri/src/commands/guides.rs` (contracts/commands.md, all but `add_guide_from_source` and `get_now_next`), each under the import lock with the file picker in Rust; register them in `src-tauri/src/lib.rs`; prune expired programmes at startup; call `guide_fetch::refresh_due` after catalogs in `src-tauri/src/scan/run.rs`.
- [X] T018 [US2] Wrappers in `src/lib/tauri.ts` and a `guidesStore` in `src/stores/guidesStore.ts` (list, add, update, refresh, rename, enable, remove, `reading` id, errors).
- [X] T019 [US2] UI in `src/features/settings/guides/`: `GuidesSection.tsx`, `GuideRow.tsx`, `AddGuideDialog.tsx`, `GuideReportView.tsx`, mounted in `src/features/settings/SettingsPage.tsx` after Sources (contracts/ui.md), reusing the Sources section's styles and patterns.

**Checkpoint**: guides can be added and managed; data is ready for display.

---

## Phase 4: User Story 1 - See what's on now and next (Priority: P1) 🎯 MVP

**Goal**: Now and Next in channel details, the player and the Home hero.

**Independent Test**: quickstart.md G2; the tests below.

### Tests for User Story 1

- [X] T020 [P] [US1] Integration tests in `src-tauri/tests/guide.rs`: `get_now_next` through `AppState` for an ID match, a name match (`match: name`), an unmatched channel, a channel whose programmes ran out (`now` and `next` null, `match` set), a turned-off guide; `now_next_is_fast_with_the_largest_guide` (20,000 guide channels and 1,000,000 programmes generated in SQL; median of 5 under 20 ms release / 40 ms debug).
- [X] T021 [P] [US1] Vitest:
  - `src/components/NowNext.test.tsx`: full and compact forms; times in local format (with a fixed time zone, across a daylight-saving change); "25 min left" and the named progress bar; no bar or time left without an end; description with More/Less; "No guide information right now"; "Matched by channel name"; nothing for `match: none`; refetch at the programme's end (fake timers);
  - cases in `src/components/ChannelDetailPanel.test.tsx`, `src/features/player/PlayerView.test.tsx` and `src/features/home/HomePage.test.tsx` that the block appears where contracts/ui.md says.

### Implementation for User Story 1

- [X] T022 [US1] `get_now_next` in `src-tauri/src/commands/guides.rs` and `AppState::now_next` in `src-tauri/src/state/guides.rs` (contracts/commands.md); wrapper in `src/lib/tauri.ts`. *As built: done with US2 (Phase 3), since the Settings list and the tests needed it.*
- [X] T023 [US1] `src/components/NowNext.tsx`: fetches when shown, refetches at the Now programme's end or every 60 s, and at once when the guides store's list changes (a guide turned off or removed disappears immediately, spec Edge Cases), stops while hidden; full (details) and compact (player, hero) forms; accessible names (contracts/ui.md "Accessibility").
- [X] T024 [US1] Show it in `src/components/ChannelDetailPanel.tsx` (full), `src/features/player/PlayerView.tsx` (compact Now in the top bar, Next in the info area) and `src/features/home/HomeHero.tsx` (Now line). *As built: the player has no separate info area, so Next sits at the right of the bottom control bar, before Close.*

**Checkpoint**: MVP: US2 + US1. Run G1–G4.

---

## Phase 5: User Story 3 - Use the guide address a playlist names (Priority: P3)

**Goal**: An **Add this guide** offer on sources whose playlist names a guide; nothing fetched before confirming.

**Independent Test**: quickstart.md G5; the tests below.

### Tests for User Story 3

- [X] T025 [P] [US3] Tests: `#EXTM3U` header parsing of `url-tvg` and `x-tvg-url` (first of several, quoted and unquoted) in `src-tauri/src/discovery/m3u.rs`; `playlist_guide_offer` in `src-tauri/tests/guide.rs` (import stores data-model.md `sources.guide_url` after the address rules, a local address is dropped, `SourceSummary.guideOffer` shows host + path only and disappears once a guide with that address exists, `add_guide_from_source` reads it, and no request is made before that call); Vitest offer and confirmation in `src/features/settings/sources/SourceRow.test.tsx`.

### Implementation for User Story 3

- [X] T026 [US3] Parse the header address in `src-tauri/src/discovery/m3u.rs`; store data-model.md `sources.guide_url` on import and refresh (`src-tauri/src/db/channels.rs`); add data-model.md `SourceSummary.guideOffer` in `src-tauri/src/models/source.rs` and `src-tauri/src/db/sources.rs`; `add_guide_from_source` in `src-tauri/src/commands/guides.rs`; the offer and confirmation in `src/features/settings/sources/SourceRow.tsx` (contracts/ui.md "Settings → Sources") (research.md R10). *As built: the address check lives in `discovery::guide_address` (catalog rules with the strict network policy; names are checked again when fetched), so file and web imports share it; `guideOffer` is `{ display }` as in data-model.md (research.md R10's `host` was not needed); `add_guide_from_source` is `guide_fetch::add_from_source`.*

**Checkpoint**: all stories done.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [X] T027 [P] Docs: `docs/samples/guide_sample.xml` (a small guide whose channel names match the test playlists, with times generated for "today" by a short note on how to refresh them); Help → a "TV guide" part in Sources or its own section in `src/features/help/` (adding a guide, matching, the window, privacy); README "TV guide" section; product spec §15 item 3 marked decided and an italic 009 note under §13. *(As built: the sample's four guide channels match four channels of `catalog_reference.m3u`, checked by `the_docs_sample_guide_reads` and `docs_sample_guide_matches_the_sample_playlist`; times are fixed to 24–25 December 2026 UTC and the README gives a PowerShell snippet to date them today. Help gets its own "TV guide" section after Sources.)*
- [X] T028 Timing: measure reading a generated guide of 100 MB compressed (SC-002) in a release build and record it; confirm the Discover and Home timing tests are unchanged with a large guide present (SC-003). *(As built: 40.2 s in a release build, 101 s in debug, for 98.8 MB packed and 921,600 programmes with 50,000 channels; `adding_a_100_mb_compressed_guide_takes_under_two_minutes` is ignored by default and reads `STREAMSHELF_TIMING_GUIDE`. Discover and Home do not read guide tables.)*
- [X] T029 Write `specs/009-tv-guide/validation.md`: accessibility check of the new parts, the full gate from quickstart.md (bindings clean, capabilities unchanged, schema 7, no CRLF), and the manual table G1–G6 for the run with the user. *(As built: G6 run by the assistant in headless Edge (200% text, forced colours, keyboard); it found the player's Now and Next lines squeezing the channel name at 200%, now hidden below 768 CSS px. G3 stays not run: it needs a real guide address.)*

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: no dependencies.
- **Foundational (Phase 2)**: depends on Setup; blocks all stories. T005 before T009 (names in the parser); T007 before T009; T009, T010, T011 before T013.
- **US2 (Phase 3)**: depends on Foundational.
- **US1 (Phase 4)**: depends on Foundational; its manual check needs US2 to add a guide, but its automated tests insert guides directly.
- **US3 (Phase 5)**: depends on US2 (adding a guide).
- **Polish (Phase 6)**: after all stories.

### Within Each Story

- Tests first; they must fail before the implementation.
- `guide/` and `db/guides.rs` before commands; commands before wrappers; wrappers before UI.
- Shared files edited in sequence: `src-tauri/tests/guide.rs`, `src-tauri/src/commands/guides.rs`, `src-tauri/src/lib.rs`, `src/lib/tauri.ts`.

### Parallel Opportunities

- Phase 1: T002 and T003 alongside T001.
- Phase 2: T004, T006, T010, T011 together; T008 after T002.
- US2: T014 and T015 together.
- US1: T020 and T021 together.
- Polish: T027 alongside T028.

---

## Parallel Example: Foundational

```text
Task: "T004 names tests in src-tauri/src/guide/names.rs"
Task: "T006 times tests in src-tauri/src/guide/times.rs"
Task: "T010 migration 0007 and its test"
Task: "T011 guide types in src-tauri/src/models/guide.rs"
```

---

## Implementation Strategy

### MVP First (User Stories 2 and 1)

1. Phase 1 Setup, then Phase 2 Foundational.
2. US2 (manage guides), then US1 (Now and Next).
3. **Stop and validate**: G1–G4 and the gate.

### Incremental Delivery

1. MVP (US2 + US1).
2. US3: the playlist's guide offer.
3. Polish: docs, timing, validation.

Each story adds value without breaking the earlier ones; review after each phase.

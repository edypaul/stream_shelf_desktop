---

description: "Task list for 002 Catalog Ingestion"
---

# Tasks: Catalog Ingestion

**Input**: Design documents from `/specs/002-catalog-ingestion/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/commands.md,
contracts/ui.md, quickstart.md

**Tests**: Included. Constitution Principle IV (NON-NEGOTIABLE) requires tests alongside every
parser, normalizer and repository; fixture-based integration tests; and UI tests for
acceptance-critical behaviour. Within each story, write the test tasks first and confirm they
fail. No test may touch the network.

**Organization**: Tasks are grouped by user story to enable independent implementation and testing of each story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (e.g., US1, US2, US3)
- Include exact file paths in descriptions

## Path Conventions

Tauri single repository (see plan.md → Project Structure):
- React frontend in `src/`
- Rust backend in `src-tauri/src/`
- Rust integration tests and fixtures in `src-tauri/tests/`
- Frontend tests colocated as `*.test.tsx`
- Pure ingestion logic in `src-tauri/src/discovery/`, which must not import `tauri` or `rusqlite`

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependencies and test fixtures

- [X] T001 Add the backend dependencies in `src-tauri/Cargo.toml`:
  - Add `tauri-plugin-dialog` 2, `url` 2, `unicode-normalization`, `regex` 1, and `uuid` 1 with feature `v4`.
  - Move `sha2` from `[dev-dependencies]` to `[dependencies]`.
  - Register `.plugin(tauri_plugin_dialog::init())` in `src-tauri/src/lib.rs`.
  - Confirm that `src-tauri/capabilities/default.json` stays `core:default` and `log:default` only (research.md R2, "Dependencies added").
  - Create the module skeleton so the parallel Phase 2 tasks never edit the same file:
    - `src-tauri/src/discovery/mod.rs` declaring `m3u`, `stream_url`, `identity` and `normalize`, and defining the `NewChannel` struct (fields per data-model.md Channel table; it is filled in by T022).
    - `src-tauri/src/discovery/normalize/mod.rs` declaring `name`, `country`, `language`, `genre` and `data`, plus `src-tauri/src/discovery/normalize/data/mod.rs` declaring `countries` and `languages`.
    - An empty stub file for each declared module, and `pub mod discovery` in `src-tauri/src/lib.rs`.
- [X] T002 [P] Add `@tanstack/react-virtual` to `package.json` dependencies (research.md R11).
- [X] T003 [P] Create the reference fixtures in `src-tauri/tests/fixtures/` (research.md R14):
  - **`catalog_reference.m3u`**: UTF-8 with a BOM and CRLF line endings, using `example.com`/`.org`/`.net` hosts only. It must include:
    - Every attribute: `tvg-id`, `tvg-name`, `tvg-logo`, `tvg-country`, `tvg-language`, `group-title`.
    - `#EXTGRP`, `#EXTVLCOPT` and `#KODIPROP` lines, plus comments and blank lines between an `#EXTINF` and its URL.
    - A quoted attribute containing `,` and `=`.
    - A plain URL entry with no `#EXTINF`.
    - Two same-source duplicates that differ only in host case and `#fragment`.
    - At least one entry for every `SkipReason`: missing URL (including at end of file), `rtmp:`, `file:`, `javascript:`, a Windows path, an invalid URL, `user:pass@`, and a URL over 2,048 characters.
    - An invalid logo, a logo URL over 2,048 characters (dropped, entry kept), an unknown country, the `UK` alias, `English;spa` languages, `News;Sports` genres, an unknown group, a name that is only `HD`, and an invalid UTF-8 byte.
  - **`catalog_reference.expected.json`**: every expected channel (id-independent fields) and the expected `ImportReport` counts and `skippedEntries` (data-model.md ImportReport).
  - **`catalog_reference_v2.m3u`**: the reference file with 2 entries added, 1 renamed and 1 removed.
  - **`not_a_playlist.bin`**: bytes containing NUL.
  - Copy all four to `docs/samples/`.
- [X] T004 [P] Create `src-tauri/tests/fixtures/name_cases.tsv` with at least 50 rows of `raw<TAB>country<TAB>languages<TAB>expected_name<TAB>expected_quality<TAB>expected_notes`. Cover every step of research.md R6, including:
  - `  US| CNN HD  [Geo-blocked]`
  - `HD Plus`
  - `BBC One Scotland`
  - `TV5Monde Asie`
  - `Fox US`
  - `(East)`
  - a prefix tag that does not match the entry's country
  - multiple quality labels
  - zero-width characters
  - an empty-result fallback

**Checkpoint**: `cargo build` and `npm install` succeed, and the fixtures are committed.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Contract types, migration, URL and identity rules, and the metadata normalizers that every story uses

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

- [X] T005 [P] Implement `ImportReport`, `SkipReason` and `ImportRejectReason` in `src-tauri/src/models/import.rs`. Use serde camelCase and derive `ts_rs::TS`, with snake_case string enums. Cite:
  - data-model.md `ImportReport.importedAt`, `ImportReport.fileName`, `ImportReport.totalEntries`, `ImportReport.added`, `ImportReport.updated`, `ImportReport.unchanged`, `ImportReport.removed`, `ImportReport.duplicatesCombined`, `ImportReport.skipped`, `ImportReport.skippedEntries` (≤ 200), `ImportReport.skippedEntriesTruncated`, `ImportReport.replacedCharacters`
  - data-model.md `SkipReason`
  - contracts/commands.md `ImportRejectReason`

  Add a unit test asserting the data-model.md ImportReport invariant through a helper `ImportReport::is_consistent()`.
- [X] T006 [P] Implement the remaining contract types, deriving `ts_rs::TS` with camelCase and using `u32` for counts and offsets (never `i64`):
  - In `src-tauri/src/models/source.rs`: `SourceFormat` and `SourceSummary` (cite data-model.md `Source.id`, `Source.displayName`, `Source.fileName`, `Source.format`, `Source.enabled`, `Source.createdAt`, `Source.lastImportedAt`, `Source.lastReport`, `Source.channelCount`), and `ImportOutcome` (tagged by `status`).
  - In `src-tauri/src/models/channel.rs`: `Genre` (data-model.md `channel_genres.genre` values), `Language`, `ChannelSummary`, `ChannelDetail` and `ChannelPage`. Cite data-model.md `Channel.name`, `Channel.quality`, `Channel.notes`, `Channel.countryCode`, `Channel.countryName`, `Channel.healthStatus`, `Channel.originalName`, `Channel.groupTitle`, `Channel.epgId`, `Channel.createdAt`, `Channel.updatedAt`.

  `ChannelDetail` exposes `streamHost` and never `streamUrl` or `logoUrl` (contracts/commands.md security notes). Register both modules in `src-tauri/src/models/mod.rs`.
- [X] T007 [P] Extend `AppError` and `ErrorCode` in `src-tauri/src/errors.rs`:
  - Add the codes `import_rejected`, `not_found` and `busy`.
  - Add an optional `rejectReason: ImportRejectReason` (`#[ts(optional)]`, skipped when `None`).
  - Add constructors `import_rejected(reason)`, which uses the plain-language messages of research.md R13 (for example "This file is larger than 20 MB."), plus `not_found(what)` and `busy()`.
  - Add unit tests for the serialized shape.
- [X] T008 Update `src-tauri/tests/migrations.rs` and write failing tests:
  - `supported_schema_version()` is 2.
  - A fresh DB has the new columns `sources.last_imported_at`, `sources.last_report`, `channels.stream_key`, `channels.quality`, `channels.notes` and `channels.meta_hash`, and the indexes `idx_channels_stream_key` and `idx_channels_source_name`.
  - A v1 DB created with only `0001` and holding a changed `settings` row upgrades to v2 with the row intact (quickstart C12).
- [X] T009 Write `src-tauri/src/db/migrations/0002_catalog_ingestion.sql` exactly as in data-model.md "Migration 0002", citing data-model.md `Source.lastImportedAt`, `Source.lastReport`, `Channel.streamKey`, `Channel.quality`, `Channel.notes`, `Channel.metaHash`. Append it to `BASE_MIGRATIONS` in `src-tauri/src/db/mod.rs`, and make T008 pass.
- [X] T010 [P] Implement `src-tauri/src/discovery/stream_url.rs`, with unit tests in the same file:
  - `validate_stream_url(&str) -> Result<ValidUrl, SkipReason>`: http/https with a host, no userinfo, ≤ 2,048 chars (data-model.md `Channel.streamUrl`).
  - `stream_key()`: the normalized URL without its fragment (data-model.md `Channel.streamKey`).
  - `validate_logo_url()`: returns `None` for a non-http(s), unparsable, credential-bearing or over-2,048-character logo URL; the channel is still imported and nothing is counted as skipped (data-model.md `Channel.logoUrl`).
  - `redact()`: returns `scheme://host` (research.md R4).

- [X] T011 [P] Implement `channel_id(source_id, stream_key)` (data-model.md `Channel.id`) and `meta_hash(&NewChannel)` (data-model.md `Channel.metaHash`, canonical tuple order) in `src-tauri/src/discovery/identity.rs`. Unit tests check that both are deterministic, that the ID format is `ch_` + 32 hex characters, and that the same key under a different source gives a different ID.
- [X] T012 [P] Implement the country table and lookup in `src-tauri/src/discovery/normalize/data/countries.rs` and `src-tauri/src/discovery/normalize/country.rs` (research.md R7; data-model.md `Channel.countryCode`, `Channel.countryName`):
  - 249 ISO 3166-1 alpha-2 codes with English names.
  - The `UK → GB` alias.
  - Case-insensitive lookup that splits on `;` and `,` and returns the first valid code.

  Unit tests cover table integrity (no duplicates, every code is two uppercase letters), `us`, `UK`, `XX`, `int` and multiple values.
- [X] T013 [P] Implement the language table and lookup in `src-tauri/src/discovery/normalize/data/languages.rs` and `src-tauri/src/discovery/normalize/language.rs` (research.md R7; data-model.md `channel_languages.language`):
  - ISO 639-1 codes with their 639-2/T and 639-2/B codes and English names.
  - Lookup by any code or English name, case-insensitive.
  - Splitting on `;` and `,`, deduplicating, and keeping order.

  Unit tests cover table integrity, `en`, `spa`, `fre`, `French`, `English;spa`, an unknown value and duplicates.
- [X] T014 [P] Implement the genre synonym map in `src-tauri/src/discovery/normalize/genre.rs` (research.md R8; data-model.md `channel_genres.genre`). It returns at least one genre (`other`), deduplicated in first-seen order. Unit tests cover every synonym row, `News;Sports`, an unknown group and an empty group.
- [X] T015 [P] Add an import-in-progress guard to `AppState` in `src-tauri/src/state.rs`. `try_begin_import() -> Option<ImportGuard>` uses an `AtomicBool`, and the guard resets it on drop. Unit tests: a second call while the guard is alive returns `None`, and the flag is released after the guard is dropped (research.md R10).

**Checkpoint**: `cargo test` passes, the migration reaches v2, and the normalizer unit tests are green.

---

## Phase 3: User Story 1 - Import a playlist file as a source (Priority: P1) 🎯 MVP

**Goal**: Users can add an M3U/M3U8 file through the native picker. Valid channels are stored atomically, and a report shows what was imported, skipped and combined.

**Independent Test**: Import `docs/samples/catalog_reference.m3u`. The report and stored channels match `catalog_reference.expected.json`, and a rejected file creates nothing (quickstart C1–C4, SC-001, SC-002, SC-005 for adds, SC-006).

### Tests for User Story 1 ⚠️

> Write these tests FIRST and make sure they FAIL before implementation

- [X] T016 [P] [US1] Write unit tests in `src-tauri/src/discovery/m3u.rs` (`#[cfg(test)]`) for:
  - BOM, CRLF and mixed line endings
  - all attributes, a quoted value containing `,` and `=`, and title extraction
  - `#EXTGRP` used only when `group-title` is absent
  - `#EXTVLCOPT`/`#KODIPROP`, comments and blank lines skipped without closing the pending entry
  - an `#EXTINF` followed by another `#EXTINF`, or by the end of file, recorded as `missing_stream_url` at the `#EXTINF` line
  - a plain URL line with no `#EXTINF`
  - correct 1-based line numbers
- [X] T017 [P] [US1] Write unit tests in `src-tauri/src/discovery/mod.rs` for `parse_catalog`:
  - Each `ImportRejectReason` is returned for: more than 20 MiB, 50,001 entries, NUL in the first 8 KiB, text with no playlist markers and no URL, and only invalid entries (`no_valid_entries`).
  - Each `SkipReason`, including `field_too_long` for titles or attributes over 512 characters (data-model.md `Channel.originalName`, `Channel.groupTitle`, `Channel.epgId`).
  - Same-source duplicates are combined: the first entry wins, languages and genres are merged, and `duplicatesCombined` is counted.
  - `replacedCharacters` is counted.
  - `skippedEntries` is capped at 200, with `skippedEntriesTruncated` set.
  - The report invariant holds.
  - The name falls back: title, then `tvg-name`, then stream host.
- [X] T018 [P] [US1] Write integration tests in a new `src-tauri/tests/catalog_import.rs`, using a temporary DB and fixtures:
  - `reference_fixture_matches_expected` (SC-001): every stored channel has `health_status = 'unknown'` (data-model.md `Channel.healthStatus`) and `source_url` = the file name (data-model.md `Channel.sourceUrl`).
  - `rejected_add_creates_nothing` (FR-003): no `sources` or `channels` rows exist afterwards.
  - `failed_add_rolls_back` (SC-005): before importing, create a test-only trigger `BEFORE INSERT ON channels WHEN NEW.original_name = 'FAIL_HERE' BEGIN SELECT RAISE(ABORT, 'test'); END` and use a file whose 50th entry is named `FAIL_HERE`. The import returns an error, and no `sources`, `channels`, `channel_languages` or `channel_genres` rows exist.
  - `ten_thousand_entries_import_under_5s` (SC-002, generated input).
  - `logs_contain_no_urls_or_paths` (SC-006): call `ingest::import_from_path` with a capturing `log::Log` installed, and assert that no record contains `?`, `@`, `://` followed by a path, a fixture query string, or the temporary directory path.
- [X] T019 [P] [US1] Write UI tests in `src/features/settings/sources/SourcesSection.test.tsx` using `mockIPC`:
  - the empty state
  - Add dialog → Choose file → `cancelled`: nothing changes and no message appears
  - `imported`: the row appears (name, file name, count, imported time) together with the report counts, and the polite live region announces the result
  - `import_rejected`: a `role="alert"` with the message appears and no row is added
  - Add and Update buttons are disabled while the request is pending
  - the import continues after the dialog is closed

### Implementation for User Story 1

- [X] T020 [US1] Implement the line-based M3U reader and attribute tokenizer in `src-tauri/src/discovery/m3u.rs`. It returns `RawEntry { line, title, attrs, group, url }` plus missing-URL skips (research.md R1, data-model.md "Parsing intermediate types"). Make T016 pass.
- [X] T021 [US1] Implement the basic `clean_name` in `src-tauri/src/discovery/normalize/name.rs`, covering research.md R6 steps 1, 2 and 8 only (Unicode NFC, removing control and invisible characters, collapsing whitespace, the empty or no-letter fallback). Return `CleanName { name, quality: None, notes: [] }`. US2 adds steps 3–7.
- [X] T022 [US1] Implement the parsing pipeline in `src-tauri/src/discovery/mod.rs`:
  - `read_catalog_file(path) -> Result<(Vec<u8>, file_name), ImportRejectReason>` checks the size in metadata and reads through `take(20 MiB + 1)`.
  - `parse_catalog(bytes, file_name) -> Result<ParsedCatalog, ImportRejectReason>` applies the binary and marker checks, lossy decoding with counting, the entry limit, URL validation, field limits, name, country, language and genre normalization, and deduplication by `stream_key` (research.md R3, R9).

  It produces `NewChannel` values with `meta_hash`, citing data-model.md `Channel.name`, `Channel.originalName`, `Channel.streamUrl`, `Channel.streamKey`, `Channel.logoUrl`, `Channel.groupTitle`, `Channel.epgId`. Make T017 pass.
- [X] T023 [US1] Implement `src-tauri/src/db/sources.rs`:
  - `list()` returns `SourceSummary` values with the derived `channelCount` (data-model.md `Source.channelCount`), ordered case-insensitively by name.
  - `unique_default_name(stem)` appends ` (2)`, ` (3)`, … (data-model.md `Source.displayName`).
  - `validate_display_name()` enforces 1–80 characters after trimming (data-model.md `Source.displayName`).
  - `get(id)`.
- [X] T024 [US1] Implement `apply_import(conn, source, parsed) -> ImportReport` in `src-tauri/src/db/channels.rs` for a **new** source, in a single transaction:
  - Insert the `sources` row: data-model.md `Source.id` (`src_` + UUID v4), `Source.fileName` (file name only, ≤ 255), `Source.format` (`user_m3u`), `Source.attribution`, `Source.termsUrl` (NULL), `Source.createdAt`, `Source.updatedAt`, `Source.lastImportedAt`, `Source.lastReport`.
  - Insert every channel with languages and genres, `health_status = 'unknown'`, and `created_at = updated_at = now`, using prepared statements. Set data-model.md `Channel.sourceId` (the new source) and `Channel.sourceUrl` (the source file name).
  - Any error rolls back.

  Register `sources` and `channels` in `src-tauri/src/db/mod.rs`.
- [X] T025 [US1] Implement the import service and its commands.
  - **Service**: add `import_from_path(state: &AppState, _guard: &ImportGuard, path, ImportTarget::New { display_name }) -> Result<ImportOutcome, AppError>` in `src-tauri/src/ingest.rs`. It contains no Tauri types. It reads and parses the file, calls `apply_import` under `with_db`, and logs only counts, skip reasons and the file extension, never the path or URLs (FR-030). Register `pub mod ingest` in `src-tauri/src/lib.rs`.
  - **Commands**: implement `list_sources` and `add_source_from_file` in `src-tauri/src/commands/sources.rs` (contracts/commands.md). `add_source_from_file` does this:
    1. Validate the optional `displayName`.
    2. Take the busy guard once (`try_begin_import`), or return `busy`. The guard is held across the picker so a second click cannot open a second picker.
    3. Open `app.dialog().file().add_filter("Playlist", &["m3u","m3u8"]).blocking_pick_file()` inside the async command. `None` returns `{status:"cancelled"}` and drops the guard.
    4. Run `ingest::import_from_path` in `tauri::async_runtime::spawn_blocking`, passing the guard.

  Register the commands in `src-tauri/src/lib.rs` and add `pub mod sources` in `src-tauri/src/commands/mod.rs`. Make T018 pass. Its tests call `ingest::import_from_path` directly with a guard from `AppState::try_begin_import`.
- [X] T026 [US1] Run `cargo test` to regenerate `src/lib/bindings/`. Add the typed wrappers `listSources()` and `addSourceFromFile(displayName?)` to `src/lib/tauri.ts`, and extend `isAppError` for the new codes.
- [X] T027 [P] [US1] Create the skip-reason wording map from contracts/ui.md "Skip reason wording" in `src/features/settings/sources/skipReasonText.ts`.
- [X] T028 [US1] Create `src/stores/sourcesStore.ts` (Zustand) holding:
  - `sources`, `importing`, `lastOutcome`, `error` and `announcement`
  - the actions `load()` and `add(displayName?)`

  The import must survive component unmount (research.md R10).
- [X] T029 [P] [US1] Create `src/features/settings/sources/ImportReportView.tsx`:
  - counts for added, updated, unchanged, removed, combined and skipped by reason
  - replaced characters, shown only when greater than 0
  - a scrollable list of skipped entries ("Line 42: Missing stream URL")
  - "…and N more" when truncated (contracts/ui.md "Import report")
- [X] T030 [P] [US1] Create `src/features/settings/sources/AddSourceDialog.tsx` using Radix Dialog semantics or the existing AlertDialog primitives:
  - an optional Name field, at most 80 characters, with a hint
  - Choose file… and Cancel buttons
  - a spinner with "Importing…" and disabled buttons while busy (contracts/ui.md)
- [X] T031 [US1] Create `src/features/settings/sources/SourcesSection.tsx` and a basic `src/features/settings/sources/SourceRow.tsx`:
  - the section heading, explanation and empty state
  - rows with name, file name, "N channels", relative import time with the absolute time in `title`, and the last-import summary
  - a polite live region and the rejection alert

  Mount it above About & diagnostics in `src/features/settings/SettingsPage.tsx`. Make T019 pass.

**Checkpoint**: quickstart C1–C4 work in `npm run tauri dev`. US1 is a usable MVP.

---

## Phase 4: User Story 2 - See clean, organized channel data (Priority: P2)

**Goal**: Names are cleaned fully (quality badges, notes, prefix and suffix tags). A virtualized per-source channel list with a detail panel lets users verify the import.

**Independent Test**: Import the reference fixture, open View channels, and check every channel's name, badge, notes, country, languages and genres against the fixture. The detail panel shows the original name and stream host but never a full URL. A 50,000-channel list is smooth (quickstart C5, C10 list part, SC-004, SC-008).

### Tests for User Story 2 ⚠️

- [X] T032 [P] [US2] Write a table-driven test in `src-tauri/src/discovery/normalize/name.rs` that loads `src-tauri/tests/fixtures/name_cases.tsv` via `include_str!` and asserts 100% of rows match (SC-004). Also assert that the output is deterministic (run twice) and the name is never empty. Cite data-model.md `Channel.name`, `Channel.quality`, `Channel.notes`.
- [X] T033 [P] [US2] Add integration tests to `src-tauri/tests/catalog_import.rs`:
  - `list_source_channels`: ordered by name case-insensitively then `id`; `limit` clamped to 1–200; offsets; `total`.
  - `get_channel`: returns `originalName`, `groupTitle`, `epgId`, `streamHost` (redacted), `sourceName`, and a `sameStreamSourceCount` of 1 when a second source imports the same URL (FR-019).
  - The serialized `ChannelDetail` JSON contains no `streamUrl`, no `logoUrl` and no query string.
  - A page from a 50,000-channel source loads in under 100 ms (SC-008 backend part).
  - `not_found` for unknown IDs.
- [X] T034 [P] [US2] Write UI tests in `src/features/settings/sources/SourceChannelsPage.test.tsx` using `mockIPC`:
  - The header shows the count and "Not checked yet".
  - Rows show the name, quality badge, notes, country, languages and genres.
  - No Play control exists.
  - Enter or click opens the detail panel, which shows the original name and stream host; Escape closes it and returns focus.
  - Arrow keys and Home/End move between rows.
  - An unknown source shows "Source not found" with a back link.
  - Later pages are requested with `offset` while scrolling.

### Implementation for User Story 2

- [X] T035 [US2] Complete `clean_name` in `src-tauri/src/discovery/normalize/name.rs` with research.md R6 steps 3–7:
  - bracketed notes and quality groups
  - the matching prefix tag
  - the matching country suffix
  - word-bounded quality tokens, except when the token is the first word, keeping the highest rank in canonical form
  - stripping separators

  Use the `regex` crate with patterns compiled once (`std::sync::LazyLock`). This sets data-model.md `Channel.quality` and `Channel.notes`. Make T032 pass, and re-run T017 and T018.
- [X] T036 [US2] Implement `page(conn, source_id, offset, limit) -> ChannelPage` and `detail(conn, channel_id) -> ChannelDetail` in `src-tauri/src/db/channels.rs`:
  - Use the `idx_channels_source_name` order.
  - Join the languages (with English names from the language table, sorted by name) and the genres.
  - Compute `streamHost` with `stream_url::redact`.
  - Count `sameStreamSourceCount` through `idx_channels_stream_key` (data-model.md `Channel.streamKey`).
  - A switched-off source returns `{ total: 0, items: [] }` (data-model.md `Source.enabled`).
- [X] T037 [US2] Implement `list_source_channels` and `get_channel` in `src-tauri/src/commands/channels.rs`, and register them in `src-tauri/src/lib.rs` and `src-tauri/src/commands/mod.rs`. Regenerate the bindings and add `listSourceChannels()` and `getChannel()` to `src/lib/tauri.ts`. Make T033 pass.
- [X] T038 [US2] Create `src/features/settings/sources/SourceChannelsPage.tsx`:
  - The header has a back link, the name, and "N channels · Not checked yet".
  - The list is a `@tanstack/react-virtual` list with `role="list"`, labelled "Channels in <source>", fetching 200-row pages.
  - Each row shows the name, a quality badge (outlined pill), note chips, country, languages, genres, and a neutral "Not checked yet" chip.
  - The detail side panel has dialog semantics.
  - Keyboard navigation and a loading skeleton are included.

  Add the route `#/settings/sources/:sourceId` in `src/app/router.tsx` with Settings shown as active in the nav. Add a **View channels** link in `SourceRow.tsx`. Make T034 pass (contracts/ui.md "Channel list page").

**Checkpoint**: quickstart C5 passes, and the reference channels look clean.

---

## Phase 5: User Story 3 - Keep sources up to date and under control (Priority: P3)

**Goal**: Update a source from a new file in place, with stable identities. Rename it, switch it off and on, and remove it while keeping playlist entries.

**Independent Test**: Update from the identical file, which reports 0/0/0. Update from v2, which reports 2/1/1. Switch the source off and on, then remove it (quickstart C6–C9, C14, SC-003, SC-005, SC-007).

### Tests for User Story 3 ⚠️

- [X] T039 [P] [US3] Add integration tests to `src-tauri/tests/catalog_import.rs`:
  - `reimport_identical_is_a_noop` (SC-003): every ID and `updated_at` is unchanged.
  - The v2 update reports 2 added, 1 updated and 1 removed. Unchanged channels keep `created_at`, `updated_at`, `health_status`, `last_checked_at` and `last_error` (set beforehand through SQL). The renamed channel gets a new `updated_at` but keeps its `created_at` (data-model.md `Channel.createdAt`, `Channel.updatedAt`, `Channel.metaHash`).
  - `rejected_update_leaves_catalog_unchanged` (SC-005): compare a full ordered dump of `sources`, `channels`, `channel_languages` and `channel_genres` before and after.
  - `failed_update_rolls_back` (SC-005): after importing the reference file, add the same `FAIL_HERE` trigger (on INSERT and UPDATE) and update from a file whose later entry is `FAIL_HERE`. The update returns an error, and the full ordered dump is identical before and after.
  - `removing_source_keeps_playlist_entries` (SC-007): insert `playlists` and `playlist_channels` rows that reference the source's channels, then remove the source and update it away; the entry count is unchanged.
  - Removed channels' `channel_languages`, `channel_genres` and `health_checks` rows are gone.
- [X] T040 [P] [US3] Write integration tests in a new `src-tauri/tests/sources_repo.rs`:
  - `rename` validates 1–80 characters after trimming (empty, 81 characters, and whitespace-only are rejected; a trimmed value is saved) (data-model.md `Source.displayName`).
  - `set_enabled` toggles the flag without touching channels (data-model.md `Source.enabled`).
  - `remove` deletes the source and its channels in one transaction.
  - `not_found` is returned for unknown IDs.
  - The default-name uniqueness rule holds.
- [X] T041 [P] [US3] Write UI tests in `src/features/settings/sources/SourceRow.test.tsx` using `mockIPC`:
  - inline rename (Enter saves; Escape cancels; the validation message is linked via `aria-describedby`)
  - the "Use this source" switch, with "Off: channels kept" shown and View channels disabled when off
  - Update from file… showing the report, and `cancelled` doing nothing
  - the Remove AlertDialog: focus lands on Cancel, Cancel leaves everything unchanged, and Remove takes the row out

### Implementation for User Story 3

- [X] T042 [US3] Extend `apply_import` in `src-tauri/src/db/channels.rs` to update an existing source as a diff, in one transaction:
  1. Load the existing `(id, meta_hash)` pairs.
  2. Insert new channels.
  3. Update channels whose `meta_hash` changed, replacing their language and genre rows and setting a new `updated_at`.
  4. Count the rest as unchanged and leave them untouched.
  5. Delete channels that are missing from the file.
  6. Update `sources.location` (data-model.md `Source.fileName`), `last_imported_at`, `last_report` and `updated_at` (data-model.md `Source.updatedAt`). Unchanged channels keep data-model.md `Channel.sourceUrl`; inserted and updated channels set it to the new file name.

  Health fields are never written (research.md R9; data-model.md `Channel.metaHash`, `Channel.healthStatus`, `Channel.createdAt`, `Channel.updatedAt`). Make T039 pass.
- [X] T043 [US3] Implement `rename`, `set_enabled` and `remove` in `src-tauri/src/db/sources.rs`. `rename` and `set_enabled` set a new data-model.md `Source.updatedAt`. `remove` deletes the channels and then the source in one transaction, because `sources` is `ON DELETE RESTRICT`. Make T040 pass.
- [X] T044 [US3] Implement `update_source_from_file`, `rename_source`, `set_source_enabled` and `remove_source` in `src-tauri/src/commands/sources.rs` (contracts/commands.md):
  - The update follows the same picker, busy-guard and `spawn_blocking` path as add, calling `ingest::import_from_path` with `ImportTarget::Existing { source_id }` added to `src-tauri/src/ingest.rs`.
  - `remove_source` returns `busy` while an import runs.

  Register the commands in `src-tauri/src/lib.rs`. Regenerate the bindings and add the wrappers to `src/lib/tauri.ts`.
- [X] T045 [US3] Add the store actions `update`, `rename`, `setEnabled` and `remove` to `src/stores/sourcesStore.ts`. Complete `src/features/settings/sources/SourceRow.tsx` with:
  - inline rename
  - a Radix Switch labelled "Use this source"
  - the Update from file… button
  - the Remove AlertDialog with the contracts/ui.md wording, a danger action and initial focus on Cancel
  - a "Last import details" disclosure that reuses `ImportReportView`

  Make T041 pass.

**Checkpoint**: quickstart C6–C9 and C14 pass.

---

## Phase 6: Polish & Cross-Cutting Concerns

**Purpose**: Documentation, quality gate, manual validation

- [X] T046 [P] Update `README.md` with a "Sources" section covering:
  - how to add a playlist file
  - the limits (20 MB, 50,000 entries)
  - that nothing is fetched or played yet
  - the sample files in `docs/samples/`
  - the PowerShell execution-policy note for Spec Kit scripts
- [X] T047 [P] Review contrast and the accessible names of all new controls (badges, chips, switch, dialogs, list) against the Phase 1 theme tokens in `src/styles/index.css`, adding tokens only if needed with their contrast ratios in comments (FR-031).
- [X] T048 Run the full quality gate from quickstart.md and fix all findings: fmt, clippy `-D warnings`, cargo test, lint, typecheck, vitest and build. Confirm `git status --short src/lib/bindings` is empty after `cargo test` and that `src-tauri/bindings/` does not exist.
- [ ] T049 Run quickstart.md manual scenarios C1–C14 on Windows and record pass or fail with notes in `specs/002-catalog-ingestion/validation.md`.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: T001 first. T002, T003 and T004 [P] can run alongside T001.
- **Foundational (Phase 2)**: Depends on T001. It BLOCKS all user stories.
  - T005, T006 and T007 [P].
  - T008 → T009.
  - T010–T015 [P]. They touch separate files only; the `mod.rs` files and `NewChannel` already exist from T001.
- **User stories (Phase 3–5)**: All depend on Foundational.
- **Polish (Phase 6)**: After the stories you want to ship.

### User Story Dependencies

- **US1 (P1)**: After Foundational. No dependency on other stories.
- **US2 (P2)**: After Foundational.
  - T035 (name cleaning) and T036 and T037 (queries) are testable without US1's UI, using DB fixtures.
  - The UI (T038) needs the Sources row from T031 for its View channels link, or it can be mounted standalone in tests.
- **US3 (P3)**: Needs US1's `apply_import` (T024) and the command plumbing (T025), which it extends. Its UI extends `SourceRow` from T031.

### Within Each User Story

- Tests are written and FAIL before implementation.
- Build in this order: discovery (pure) → db repository → commands → bindings and `tauri.ts` → store → UI.
- Re-run the earlier stories' tests after T035 and T042, because both change shared code.

### Parallel Opportunities

- **Setup**: T002, T003, T004.
- **Foundational**: T005, T006, T007, T010, T011, T012, T013, T014, T015.
- **US1**: the tests T016, T017, T018 and T019; then T027, T029 and T030 alongside the backend tasks T020–T025.
- **US2**: the tests T032, T033 and T034.
- **US3**: the tests T039, T040 and T041.

---

## Parallel Example: Foundational

```text
Task: "T010 stream_url.rs validate/stream_key/redact + tests"
Task: "T012 countries table + lookup + tests"
Task: "T013 languages table + lookup + tests"
Task: "T014 genre synonym map + tests"
```

## Parallel Example: User Story 1

```text
# Tests together:
Task: "T016 m3u reader unit tests in src-tauri/src/discovery/m3u.rs"
Task: "T017 parse_catalog unit tests in src-tauri/src/discovery/mod.rs"
Task: "T018 catalog_import integration tests in src-tauri/tests/catalog_import.rs"
Task: "T019 SourcesSection UI tests"

# UI pieces while the backend is built:
Task: "T027 skipReasonText.ts"
Task: "T029 ImportReportView.tsx"
Task: "T030 AddSourceDialog.tsx"
```

## Parallel Example: User Story 3

```text
Task: "T039 update/remove integration tests in src-tauri/tests/catalog_import.rs"
Task: "T040 sources repository tests in src-tauri/tests/sources_repo.rs"
Task: "T041 SourceRow UI tests"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Complete Phase 1: Setup.
2. Complete Phase 2: Foundational. This is CRITICAL because it blocks all stories.
3. Complete Phase 3: User Story 1.
4. **STOP and VALIDATE**: quickstart C1–C4, plus SC-001, SC-002 and SC-006 in `cargo test`.
5. Commit.

### Incremental Delivery

1. Setup + Foundational → v2 schema, normalizers, URL rules.
2. US1 → import with report (MVP) → validate → commit.
3. US2 → clean names and channel list → validate → commit.
4. US3 → update, rename, switch off and on, remove → validate → commit.
5. Polish → full gate and C1–C14 → phase review. Per the constitution, product Phase 3 does not start until this review is done.

---

## Notes

- [P] tasks = different files, no dependencies
- [Story] label maps task to specific user story for traceability
- Verify tests fail before implementing
- Commit after each task or logical group
- `discovery/` must stay pure: no `tauri::` or `rusqlite::` imports (constitution Principle V)
- Never log a full URL, query string, file path or file contents (FR-030)
- No test or code path may make a network request in this phase

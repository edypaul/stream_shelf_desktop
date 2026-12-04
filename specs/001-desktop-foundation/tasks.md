---

description: "Task list for 001 Desktop Foundation"
---

# Tasks: Desktop Foundation

**Input**: Design documents from `/specs/001-desktop-foundation/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/commands.md,
contracts/ui-routes.md, quickstart.md

**Tests**: Included. Constitution Principle IV (NON-NEGOTIABLE) requires tests alongside every
validator and repository, migration integration tests, and UI tests for acceptance-critical
behavior. Within each story, write the test tasks first and confirm they fail.

**Organization**: Tasks are grouped by user story to enable independent implementation and testing of each story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (e.g., US1, US2, US3)
- Include exact file paths in descriptions

## Path Conventions

Tauri single repository (see plan.md → Project Structure): React frontend in `src/`, Rust
backend in `src-tauri/src/`, Rust integration tests in `src-tauri/tests/`, frontend tests
colocated as `*.test.tsx`.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Project initialization and tooling

- [X] T001 Scaffold the app with `npm create tauri-app@latest` (React + TypeScript, npm) into a temporary folder outside the repo, then move `index.html`, `package.json`, `vite.config.ts`, `tsconfig*.json`, `src/`, `src-tauri/` into the repo root, delete the template `greet` command and demo assets, and confirm `npm install` succeeds (research.md R2)
- [X] T002 Configure `src-tauri/tauri.conf.json`: productName `StreamShelf`, identifier `dev.streamshelf.desktop`, main window label `main`, 1280×800 default, `minWidth` 1024, `minHeight` 640, centered, dark `backgroundColor` (research.md R8, R13)
- [X] T003 Add backend dependencies and set the library name `streamshelf_lib` in `src-tauri/Cargo.toml`: `tauri-plugin-single-instance`, `tauri-plugin-log`, `rusqlite` (feature `bundled`), `rusqlite_migration`, `serde`, `serde_json`, `thiserror`, `ts-rs`, `chrono`; dev-dependencies `tempfile`, `sha2` (plan.md Technical Context)
- [X] T004 [P] Add frontend dependencies and scripts in `package.json`: `tailwindcss` + `@tailwindcss/vite`, `@radix-ui/react-switch`, `@radix-ui/react-alert-dialog`, `lucide-react`, `react-router`, `zustand`; dev: `vitest`, `jsdom`, `@testing-library/react`, `@testing-library/jest-dom`, `@testing-library/user-event`, `eslint`, `typescript-eslint`, `eslint-plugin-jsx-a11y`, `eslint-plugin-react-hooks`, `prettier`; scripts `lint`, `typecheck` (`tsc --noEmit`), `test` (`vitest run`), `format`
- [X] T005 [P] Create `eslint.config.js` (flat config: typescript-eslint strict, jsx-a11y recommended, react-hooks) and `.prettierrc`; enable `"strict": true` in `tsconfig.json`
- [X] T006 [P] Configure Vitest (`test.environment = "jsdom"`, `setupFiles`) in `vite.config.ts` and create `src/test/setup.ts` importing `@testing-library/jest-dom/vitest` and calling `clearMocks()` from `@tauri-apps/api/mocks` after each test
- [X] T007 [P] Replace `src-tauri/capabilities/default.json` so window `main` grants only `core:default` and `log:default` (research.md R14)
- [X] T008 [P] Create `README.md` with prerequisites, `npm install`, `npm run tauri dev`, and the quality-gate commands from quickstart.md

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Data store, error model, typed bridge, app state, theme — required by every story

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

- [X] T009 [P] Implement `AppError` (variants → codes `validation`, `data_store_unavailable`, `internal`; serialized as `{ code, message, field? }`; derives `ts_rs::TS`; `field` is `Option<SettingKey>` with `#[serde(skip_serializing_if = "Option::is_none")]` and `#[ts(optional)]` so TS emits `field?: SettingKey`; `SettingKey` is a camelCase string enum of the five settings fields) in `src-tauri/src/errors.rs` (contracts/commands.md → AppError; research.md R6)
- [X] T010 [P] Implement `AppStatus` and `DataStoreState` (serde camelCase, tagged by `state`, derive `ts_rs::TS`) in `src-tauri/src/models/app_status.rs` and `src-tauri/src/models/mod.rs`, citing data-model.md `AppStatus.appVersion`, `AppStatus.schemaVersion` (nullable; Rust type `Option<u32>`, never `i64`, so ts-rs emits `number | null` not `bigint`), `AppStatus.supportedSchemaVersion` (`u32`), `AppStatus.dataStore` (error codes), `AppStatus.dataDir`
- [X] T011 [P] Write migration `src-tauri/src/db/migrations/0001_initial.sql` creating all eight tables and indexes per data-model.md, citing each constrained field: `settings.key`, `settings.value`, `settings.updated_at`; `sources.id`, `sources.display_name`, `sources.location`, `sources.format`, `sources.enabled`, `sources.created_at`, `sources.updated_at`; `channels.id`, `channels.name`, `channels.original_name`, `channels.stream_url`, `channels.source_id`, `channels.health_status`, `channels.created_at`, `channels.updated_at`; `channel_languages.channel_id`, `channel_languages.language`; `channel_genres.channel_id`, `channel_genres.genre`; `playlists.id`, `playlists.name`, `playlists.description`, `playlists.created_at`, `playlists.updated_at`; `playlist_channels.playlist_id`, `playlist_channels.channel_id` (no FK), `playlist_channels.position`, `playlist_channels.added_at`; `health_checks.id`, `health_checks.channel_id`, `health_checks.checked_at`, `health_checks.status`
- [X] T012 Write failing integration tests in `src-tauri/tests/migrations.rs` (use `tempfile`): fresh file → `user_version` = 1, all 8 tables and listed indexes exist, `foreign_keys` on; reopening a v1 DB is a no-op that preserves an inserted `settings` row; applying an extra test-only migration on top of v1 preserves existing rows (SC-004); a DB with `user_version` above supported returns `data_store_too_new` and its SHA-256 is unchanged; a file containing garbage returns `data_store_corrupt` and its SHA-256 is unchanged (SC-007); a deliberately broken extra migration on top of v1 returns `migration_failed`, leaves `user_version` = 1, and preserves an inserted `settings` row (FR-015); a CHECK violation on `channels.health_status` is rejected
- [X] T013 Implement `open_verified(path)` and `run_migrations(conn, extra)` in `src-tauri/src/db/mod.rs` following research.md R4 order exactly (create-if-missing → read `user_version` → too-new check → `quick_check` → only then WAL, foreign_keys, migrations in transactions), returning `DataStoreState` error codes from data-model.md `AppStatus.dataStore`; make T012 pass
- [X] T014 Implement `AppState` (data-store connection behind `Mutex<Option<Connection>>`, cached `AppStatus`) in `src-tauri/src/state.rs`
- [X] T015 Wire `src-tauri/src/lib.rs`: register `tauri-plugin-single-instance` first (on second launch: unminimize + focus window `main`, FR-011), `tauri-plugin-log` (research.md R10); in `setup`, resolve `app_data_dir()`, create it (failure → `data_dir_unwritable`), call `open_verified`, store `AppState`; never panic on data-store errors; keep `src-tauri/src/main.rs` calling `streamshelf_lib::run()`
- [X] T016 Implement `get_app_status` in `src-tauri/src/commands/app.rs` and `src-tauri/src/commands/mod.rs`, register it in `src-tauri/src/lib.rs` (contracts/commands.md → get_app_status: never fails, error reported inside `dataStore`)
- [X] T017 Add a ts-rs export test that writes bindings to `src/lib/bindings/` and create `src/lib/tauri.ts` with a typed `getAppStatus()` wrapper around `invoke` (research.md R5; only IPC entry point per Principle V)
- [X] T018 [P] Create theme tokens in `src/styles/index.css` (Tailwind v4 `@theme`: near-black background, charcoal surfaces, warm/red accent, visible focus-ring utility, `motion-reduce` handling) and import it in `src/main.tsx`
- [X] T019 Create `src/stores/appStatusStore.ts` (Zustand) that loads status via `getAppStatus()` once at startup

**Checkpoint**: `cargo test` passes migrations tests; `npm run tauri dev` opens a window backed by a verified data store

---

## Phase 3: User Story 1 - Launch the app and move between sections (Priority: P1) 🎯 MVP

**Goal**: Dark shell with eight-section, keyboard-accessible navigation and empty states

**Independent Test**: Launch on Windows; visit all eight sections by mouse and by keyboard only (quickstart.md V1–V5, V12, V13)

### Tests for User Story 1 ⚠️

> **NOTE: Write these tests FIRST, ensure they FAIL before implementation**

- [X] T020 [P] [US1] Write `src/components/NavSidebar.test.tsx`: eight links in the exact order/labels of contracts/ui-routes.md; active link has `aria-current="page"`; ArrowDown/ArrowUp move focus; Enter activates; nav has `aria-label="Primary"`
- [X] T021 [P] [US1] Write `src/components/AppShell.test.tsx` (render with a memory/hash router): skip-to-content link focuses `#content`; main region receives focus after navigation; unknown route redirects to Home; Home shows hero placeholder and "No channel sources loaded yet"; Discover, Countries, Languages, Genres, My Playlists, Recently Played each render an explanatory empty state

### Implementation for User Story 1

- [X] T022 [P] [US1] Create `src/components/EmptyState.tsx` (icon with `aria-hidden`, heading, explanatory text)
- [X] T023 [P] [US1] Create `src/components/NavSidebar.tsx` per contracts/ui-routes.md (active indicator = accent bar + bold weight, not color alone; `motion-safe:` transitions; lucide icons with accessible text)
- [X] T024 [P] [US1] Create `src/features/home/HomePage.tsx` (hero placeholder + status line)
- [X] T025 [P] [US1] Create empty-state pages `src/features/discover/DiscoverPage.tsx`, `src/features/countries/CountriesPage.tsx`, `src/features/languages/LanguagesPage.tsx`, `src/features/genres/GenresPage.tsx`, `src/features/playlists/PlaylistsPage.tsx`, `src/features/recent/RecentPage.tsx`, and a placeholder `src/features/settings/SettingsPage.tsx`
- [X] T026 [US1] Create `src/components/AppShell.tsx` (skip link → `<NavSidebar>` → `<main id="content" tabIndex={-1}>` with `<Outlet>`; focus main on route change; responsive down to 1024×640)
- [X] T027 [US1] Create `src/app/router.tsx` with `createHashRouter`: the eight routes from contracts/ui-routes.md under `AppShell`, `*` → redirect to `/`
- [X] T028 [US1] Create `src/app/App.tsx` rendering the router after `appStatusStore` loads (loading state on dark background), and mount it in `src/main.tsx`; make T020–T021 pass

**Checkpoint**: User Story 1 is fully functional — quickstart.md V1–V5, V12, V13 pass

---

## Phase 4: User Story 2 - Change settings and have them remembered (Priority: P2)

**Goal**: Validated, auto-saving, persistent settings with restore defaults

**Independent Test**: Change all five settings, restart, verify retained; enter out-of-range values and see rejection (quickstart.md V6–V9)

### Tests for User Story 2 ⚠️

> **NOTE: Write these tests FIRST, ensure they FAIL before implementation**

- [X] T029 [P] [US2] Write unit tests in `src-tauri/src/models/settings.rs` (`#[cfg(test)]`): defaults match data-model.md; lower/upper bounds accepted and bound±1 rejected for `Settings.cacheTtlHours`, `Settings.maxConcurrentChecks`, `Settings.networkTimeoutSecs`; patch merge; validation error carries `field` and a message naming the allowed range
- [X] T030 [P] [US2] Write integration tests in `src-tauri/tests/settings_repo.rs`: empty DB returns defaults; update round-trips across close/reopen; a missing key and a hand-written invalid value each fall back to that key's default while other keys keep stored values; an update that fails validation writes nothing; an update touching several keys is applied in one transaction; reset writes all defaults
- [X] T031 [P] [US2] Write `src/features/settings/SettingsPage.test.tsx` (mock IPC with `mockIPC`): defaults rendered; toggling a switch calls `update_settings` and announces "Saved"; out-of-range number shows inline range message linked by `aria-describedby` and does not call `update_settings`; backend `validation` error is shown inline; "Restore defaults" opens a confirmation dialog and only calls `reset_settings` after confirm; each setting shows "Takes effect in a future update"

### Implementation for User Story 2

- [X] T032 [US2] Implement `Settings`, `SettingsPatch`, `Settings::default()`, `merge()`, and `validate()` (serde camelCase, derive `ts_rs::TS`) in `src-tauri/src/models/settings.rs` per data-model.md `Settings.scanOnStartup`, `Settings.cacheTtlHours`, `Settings.maxConcurrentChecks`, `Settings.networkTimeoutSecs`, `Settings.keepPlaybackHistory`; make T029 pass
- [X] T033 [US2] Implement the settings repository (`load`, `update`, `reset`) in `src-tauri/src/db/settings.rs` using data-model.md `settings.key`, `settings.value` (JSON), `settings.updated_at`, with per-key fallback and single-transaction writes (FR-023); make T030 pass
- [X] T034 [US2] Implement `get_settings`, `update_settings { patch }`, `reset_settings` in `src-tauri/src/commands/settings.rs` (return `data_store_unavailable` when the store is in error) and register them in `src-tauri/src/lib.rs` per contracts/commands.md
- [X] T035 [US2] Regenerate bindings in `src/lib/bindings/` and add typed `getSettings()`, `updateSettings(patch)`, `resetSettings()` wrappers to `src/lib/tauri.ts`
- [X] T036 [P] [US2] Create `src/features/settings/settingsRules.ts` mirroring labels, units, and ranges of data-model.md `Settings.cacheTtlHours`, `Settings.maxConcurrentChecks`, `Settings.networkTimeoutSecs` for inline validation (backend remains authoritative)
- [X] T037 [US2] Create `src/stores/settingsStore.ts` (load, update with optimistic "saving/saved/error" status per field, reset)
- [X] T038 [US2] Create `src/features/settings/SettingField.tsx` (Radix Switch for booleans; number input with unit label committing on blur/Enter; inline error via `aria-describedby`; "Takes effect in a future update" hint)
- [X] T039 [US2] Replace placeholder `src/features/settings/SettingsPage.tsx` with the full form, a polite live region for "Saved"/errors, and a Radix AlertDialog for "Restore defaults"; make T031 pass

**Checkpoint**: User Stories 1 and 2 both work independently — quickstart.md V6–V9 pass

---

## Phase 5: User Story 3 - See app status and data health (Priority: P3)

**Goal**: About & diagnostics plus a safe error screen for damaged/too-new/unwritable data stores

**Independent Test**: Open About & diagnostics; corrupt the DB file and relaunch to see the error screen with the file unchanged (quickstart.md V10, V11)

### Tests for User Story 3 ⚠️

> **NOTE: Write these tests FIRST, ensure they FAIL before implementation**

- [X] T040 [P] [US3] Write unit tests in `src-tauri/src/models/app_status.rs` (`#[cfg(test)]`; mapping lives on `DataStoreErrorCode`) asserting each data-model.md `AppStatus.dataStore` error code (`data_store_corrupt`, `data_store_too_new`, `data_dir_unwritable`, `migration_failed`) maps to a plain-language message containing no internal error text
- [X] T041 [P] [US3] Write `src/app/App.test.tsx` (mock `get_app_status`): `state: "error"` renders ErrorScreen with message and data folder path and no navigation; `state: "ready"` renders the shell; "Copy path" copies `dataDir`
- [X] T042 [P] [US3] Write `src/features/settings/AboutDiagnostics.test.tsx`: shows app version, "Ready", `schemaVersion` / `supportedSchemaVersion`, and data folder path

### Implementation for User Story 3

- [X] T043 [US3] Implement the error-code → user message mapping (`DataStoreErrorCode::user_message` in `src-tauri/src/models/app_status.rs`) and ensure `src-tauri/src/lib.rs` logs internal details only to the log; make T040 pass
- [X] T044 [P] [US3] Create `src/components/ErrorScreen.tsx` (full-window, heading, message, data folder path, "Copy path" button with accessible label)
- [X] T045 [P] [US3] Create `src/features/settings/AboutDiagnostics.tsx` and render it at the bottom of `src/features/settings/SettingsPage.tsx`; make T042 pass
- [X] T046 [US3] Update `src/app/App.tsx` to render `ErrorScreen` instead of the router when `dataStore.state === "error"`; make T041 pass

**Checkpoint**: All user stories independently functional — quickstart.md V10–V11 pass

---

## Phase 6: Polish & Cross-Cutting Concerns

**Purpose**: Quality gates, documentation, accessibility verification

- [X] T047 [P] Verify theme token contrast ≥ 4.5:1 for text on background/surface (FR-008) and record the ratios as comments next to the tokens in `src/styles/index.css`
- [X] T048 [P] Add a `check` script to `package.json` that runs lint, typecheck, and tests, and document the full Rust + frontend gate in `README.md` (data folder location, how to reset local data, troubleshooting)
- [X] T049 Run the full quality gate from quickstart.md (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run lint`, `npm run typecheck`, `npm test`) and fix all findings; confirm `git status` shows no binding drift in `src/lib/bindings/`
- [X] T050 Execute quickstart.md manual scenarios V1–V13 on Windows and record pass/fail with notes in `specs/001-desktop-foundation/validation.md`

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: T001 first; T002–T003 depend on T001; T004–T008 [P] after T001
- **Foundational (Phase 2)**: Depends on Setup — BLOCKS all user stories.
  T009, T010, T011 [P] → T012 → T013 → T014 → T015 → T016 → T017; T018 [P] anytime in Phase 2; T019 after T017
- **User Stories (Phase 3–5)**: All depend on Foundational completion
- **Polish (Phase 6)**: After all desired stories

### User Story Dependencies

- **US1 (P1)**: After Foundational. No dependency on other stories.
- **US2 (P2)**: After Foundational. Backend tasks (T029–T035) are independent of US1; the UI (T039) needs the `/settings` route from T027, otherwise mountable standalone in tests.
- **US3 (P3)**: After Foundational. T045 renders inside the US2 SettingsPage (or the US1 placeholder if US2 is not yet done); T046 edits `App.tsx` from T028.

### Within Each User Story

- Tests MUST be written and FAIL before implementation
- Rust models → repository → commands → bindings → frontend wrappers → store → UI
- Story complete before moving to next priority (single developer)

### Parallel Opportunities

- Setup: T004, T005, T006, T007, T008
- Foundational: T009, T010, T011, T018
- US1: tests T020, T021; then T022, T023, T024, T025
- US2: tests T029, T030, T031; T036 alongside backend work
- US3: tests T040, T041, T042; then T044, T045
- With two developers after Phase 2: one takes US1 UI, the other takes US2 backend (T029–T035)

---

## Parallel Example: User Story 1

```text
# Tests together:
Task: "T020 NavSidebar tests in src/components/NavSidebar.test.tsx"
Task: "T021 AppShell tests in src/components/AppShell.test.tsx"

# Then independent components together:
Task: "T022 EmptyState in src/components/EmptyState.tsx"
Task: "T023 NavSidebar in src/components/NavSidebar.tsx"
Task: "T024 HomePage in src/features/home/HomePage.tsx"
Task: "T025 Empty-state pages in src/features/*/"
```

## Parallel Example: User Story 2

```text
Task: "T029 Settings unit tests in src-tauri/src/models/settings.rs"
Task: "T030 Settings repository tests in src-tauri/tests/settings_repo.rs"
Task: "T031 SettingsPage UI tests in src/features/settings/SettingsPage.test.tsx"
```

## Parallel Example: User Story 3

```text
Task: "T040 Error message mapping tests in src-tauri/src/db/mod.rs"
Task: "T041 App error-gate tests in src/app/App.test.tsx"
Task: "T042 AboutDiagnostics tests in src/features/settings/AboutDiagnostics.test.tsx"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Complete Phase 1: Setup
2. Complete Phase 2: Foundational (CRITICAL - blocks all stories)
3. Complete Phase 3: User Story 1
4. **STOP and VALIDATE**: quickstart.md V1–V5, V12, V13
5. Commit

### Incremental Delivery

1. Setup + Foundational → verified data store, typed bridge
2. US1 → navigable shell (MVP) → validate → commit
3. US2 → persistent settings → validate → commit
4. US3 → diagnostics + error screen → validate → commit
5. Polish → full quality gate + manual validation → phase review (constitution: do not start
   product Phase 2 until reviewed)

---

## Notes

- [P] tasks = different files, no dependencies
- [Story] label maps task to specific user story for traceability
- Verify tests fail before implementing
- Commit after each task or logical group
- Never write to a data store that failed verification (research.md R4)
- Avoid: vague tasks, same file conflicts, cross-story dependencies that break independence

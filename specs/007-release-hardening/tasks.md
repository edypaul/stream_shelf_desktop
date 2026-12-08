# Tasks: Release Hardening

**Input**: Design documents from `/specs/007-release-hardening/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ (commands.md, diagnostics-report.md, release.md, ui.md), quickstart.md

**Tests**: Required. Constitution Principle IV makes tests mandatory for repositories, migrations and the UI behaviour that acceptance depends on. Test tasks come before the implementation they cover and should fail first. Automated tests use only temp folders, temp databases and local test servers; none contacts the internet. The installer, SmartScreen, sleep, high contrast and text size are manual only (quickstart.md M1–M10).

**Organization**: Tasks are grouped by user story, so each story can be implemented and tested on its own. US1 and US2 are P1 and together form the MVP (an installable app that can't lose data). US3–US6 depend only on the Foundational phase.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Which user story this task belongs to (US1–US6)

## Path Conventions

- Backend: `src-tauri/src/`, tests in `src-tauri/tests/`
- Frontend: `src/`, tests beside components (`*.test.tsx`)
- Generated bindings: `src/lib/bindings/` (written by `cargo test`)

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependencies, module skeletons, test helpers.

- [X] T001 Add `tauri-plugin-opener` and, as a `[target.'cfg(windows)'.dependencies]` entry, `windows-registry` to `src-tauri/Cargo.toml` (research.md R7–R9). Register the opener plugin in `src-tauri/src/lib.rs` with a comment that it is used from Rust only. Confirm `src-tauri/capabilities/` is unchanged.
- [X] T002 Create empty module skeletons with doc comments (Tauri-free where plan.md says so) and declare them:
  - `src-tauri/src/db/backup.rs` and `src-tauri/src/db/recovery.rs` (in `db/mod.rs`)
  - `src-tauri/src/diagnostics/mod.rs` with `report.rs` and `redact.rs`, and `src-tauri/src/display.rs` (in `lib.rs`)
  - `src/lib/shortcuts.ts`, `src/components/RecoveryScreen.tsx`, `src/components/ShortcutsDialog.tsx`, `src/features/help/HelpPage.tsx`
- [X] T003 [P] Extend `src-tauri/tests/common/mod.rs` with data-folder helpers:
  - a temp data folder holding a store at a chosen schema version (built through `db::open_verified_with` and an extra no-op migration);
  - `write_damaged_db(dir)` (a SQLite header followed by garbage);
  - `set_user_version(path, v)`;
  - a temp log folder with numbered log files.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Shared pieces that several stories use: opening folders and URLs from Rust, and the Help route.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

- [X] T004 Add `src-tauri/src/commands/shell.rs` (declared in `commands/mod.rs`) with helpers that:
  - open a folder through `tauri-plugin-opener`'s Rust API;
  - open an http(s) URL, refusing any other scheme.

  Errors are "The folder couldn't be opened." and "The page couldn't be opened." (contracts/commands.md). Logs carry no path, and for a URL only the host. Add a unit test for the scheme check.
- [X] T005 [P] Add the `#/help` route in `src/app/router.tsx` with a placeholder `HelpPage` (heading "Help", focusable `h1`). Add the **Help** item (question-mark icon) as the last entry in `src/components/NavSidebar.tsx`. Update `NAV_LABELS` in `src/test/renderRoute.tsx` and the sidebar tests in `src/components/NavSidebar.test.tsx`.

**Checkpoint**: Foundation ready; user stories can start.

---

## Phase 3: User Story 1 - Install, upgrade and uninstall safely (Priority: P1) 🎯 MVP

**Goal**: A per-user installer that upgrades in place, warns before a downgrade and keeps data on uninstall unless asked.

**Independent Test**: quickstart.md M1–M3 on a standard Windows account.

### Tests for User Story 1

- [X] T006 [P] [US1] Add a Rust unit test in `src-tauri/src/lib.rs` (or a new `src-tauri/tests/release_config.rs`) that reads `tauri.conf.json` and checks the values in contracts/release.md "Installer configuration": targets `["nsis"]`, `installMode` `"currentUser"`, `allowDowngrades` `false`. It also checks that the version equals `Cargo.toml`'s and `package.json`'s.

### Implementation for User Story 1

- [X] T007 [US1] Set the bundle configuration in `src-tauri/tauri.conf.json` as in contracts/release.md (research.md R1). Keep the identifier `dev.streamshelf.desktop`.
- [X] T008 [P] [US1] Write `docs/RELEASE.md`:
  - build with `npm run tauri build`;
  - where the installer is written;
  - make the checksum with `Get-FileHash -Algorithm SHA256`, in the `.sha256` format from contracts/release.md;
  - test M1–M3 before publishing;
  - signing later through `bundle.windows.signCommand` (research.md R2).
- [X] T009 [P] [US1] Create `RELEASE_NOTES.md` with an "Unreleased" section, a signing-status paragraph and SmartScreen instructions (More info → Run anyway; compare the checksum), and a note that the app has no update check and where new installers will be published (research.md R2, R3). The 1.0.0 contents are finished in T050.
- [X] T010 [US1] Build the installer once (`npm run tauri build`) and confirm it is produced with the expected name. Record the size and the build time in `specs/007-release-hardening/validation.md` (created here, completed in T053).

**Checkpoint**: an installer exists; M1–M3 can be run.

---

## Phase 4: User Story 2 - Keep data safe across upgrades and recover from problems (Priority: P1)

**Goal**: A checked backup before every data upgrade, a recovery screen for damaged or newer data, and scans that survive sleep and network loss.

**Independent Test**: quickstart.md M4–M6, plus the integration tests below.

### Tests for User Story 2

- [X] T011 [P] [US2] Unit tests in `src-tauri/src/db/backup.rs`, following data-model.md "Backup":
  - the file name is `streamshelf-v<from>-<yyyyMMdd-HHmmss>.db`;
  - names sort newest first;
  - pruning keeps 3;
  - a failed write removes the partial file.
- [X] T012 [P] [US2] Integration tests in `src-tauri/tests/migrations.rs`, using T003's helpers and an extra migration:
  - `upgrade_makes_a_checked_backup_first`: the backup holds the old version and passes `quick_check`;
  - `failed_backup_leaves_data_unchanged`: `backups` is a file, so the store is in error with data-model.md `DataStoreErrorCode.backup_failed` and the version is unchanged;
  - `only_three_backups_are_kept`;
  - `no_backup_for_a_new_or_current_store`.
- [X] T013 [P] [US2] Integration tests in new `src-tauri/tests/recovery.rs`, following data-model.md "Recovery actions":
  - `restore_latest_moves_damaged_aside`: the kept file is named as in data-model.md "Files in the data folder", and the restored store opens;
  - `skips_a_damaged_backup`;
  - `no_readable_backup_changes_nothing`;
  - `start_empty_keeps_the_damaged_file`;
  - `too_new_is_not_changed`;
  - the recovery flags for each code: data-model.md `Recovery.canRestore`, `Recovery.latestBackupAt`, `Recovery.canStartEmpty`, `Recovery.canOpenFolder`.
- [X] T014 [P] [US2] Integration tests in `src-tauri/tests/scan_lifecycle.rs`, following data-model.md "Scan results across gaps" and using the local test servers:
  - `network_loss_mid_scan_ends_offline_without_failures`: the servers stop answering mid-scan, so no new failures are stored and the outcome is `offline`;
  - `brief_failures_mid_scan_are_kept`: fewer than 20 in a row, or one host;
  - `a_suspended_check_is_dropped`: the wall clock is advanced through `ScanTuning`;
  - `no_channel_left_checking`.
- [X] T015 [P] [US2] Vitest `src/components/RecoveryScreen.test.tsx` (contracts/ui.md "Recovery screen"):
  - the buttons shown for each error code;
  - the heading is focused;
  - Start with empty data asks for confirmation;
  - Restore shows "Restoring…" and disables the buttons;
  - errors appear in an alert;
  - Quit and Open folder call their commands.
- [X] T016 [P] [US2] Vitest in `src/features/settings/SettingsPage.test.tsx`: each number setting shows "Allowed: <min>–<max> <unit>", linked through `aria-describedby` (FR-012, research.md R17).

### Implementation for User Story 2

- [X] T017 [US2] In `src-tauri/src/models/app_status.rs`, add data-model.md `DataStoreErrorCode.backup_failed` with its message from the data-model table. Add the `Recovery` struct (data-model.md `Recovery.canRestore`, `Recovery.latestBackupAt`, `Recovery.canStartEmpty`, `Recovery.canOpenFolder`) and the `recovery` field on `DataStoreState::Error`. Update the `data_store_corrupt` message to the data-model text.
- [X] T018 [US2] Implement `src-tauri/src/db/backup.rs` (research.md R4). The file name carries data-model.md `Backup.schemaVersion` and `Backup.createdAt`, and at most 3 backups are kept (data-model.md "Backup"):
  - `backup_before_upgrade(conn, data_dir, from_version)`: `VACUUM INTO` the dated file, reopen it read-only and run `quick_check`, and delete it on failure;
  - `list_backups(data_dir)`, newest first;
  - `prune(data_dir, keep = 3)`.
- [X] T019 [US2] In `src-tauri/src/db/mod.rs`, call the backup in `open_verified_with` after the integrity check when the store's version is ≥ 1 and below the target. On failure, return `backup_failed` without migrating. Prune after a successful upgrade. `open_verified_with` needs the data folder: derive it from `path.parent()`.
- [X] T020 [US2] Implement `src-tauri/src/db/recovery.rs` (research.md R5):
  - `move_aside(data_dir, now)`, which renames the db and its `-wal` and `-shm` files to the data-model.md "Kept damaged file" names;
  - `restore_latest(data_dir, now)`, which picks the newest backup that passes `quick_check`, moves the damaged file aside and copies the backup in, or fails with "No backup could be read." without moving anything;
  - `start_empty(data_dir, now)`;
  - `recovery_for(code, data_dir)`, which builds `Recovery`. data-model.md `Recovery.canRestore` is true only when a backup passes `quick_check` at this point; with at most 3 backups this is cheap. Restore still re-checks when chosen.
- [X] T021 [US2] In `src-tauri/src/state.rs`, fill `recovery` in every failed state through `recovery::recovery_for`.
- [X] T022 [US2] In `src-tauri/src/commands/app.rs`, add `recover_data_store(action)`, `open_data_folder` and `quit_app`, as in contracts/commands.md. Recovery runs in `spawn_blocking`, then `app.restart()`. Log the action and the backup version only. Register them in `src-tauri/src/lib.rs`.
- [X] T023 [US2] Scan guard (research.md R6):
  - in `src-tauri/src/scan/mod.rs`, add a wall-clock source to `ScanTuning` (system time by default; tests can advance it);
  - in `src-tauri/src/scan/writer.rs`, hold results once 20 network failures in a row have been seen on 3 or more hosts;
  - in `src-tauri/src/scan/run.rs`, probe when the hold fills or when a check overran its timeout by more than 30 s by the wall clock. If offline, drop the held results and end `offline`; otherwise commit them and continue.

  Reuse the existing probe and "checking" restore paths. Add writer unit tests for the streak.
- [X] T024 [US2] Add wrappers `recoverDataStore`, `openDataFolder` and `quitApp` in `src/lib/tauri.ts`.
- [X] T025 [US2] Implement `src/components/RecoveryScreen.tsx` as in contracts/ui.md "Recovery screen". Leave room for the Save diagnostics report… button, which T031 adds. Use it in `src/app/App.tsx` in place of `ErrorScreen`, delete `src/components/ErrorScreen.tsx`, and update `src/app/App.test.tsx`.
- [X] T026 [US2] Show the allowed range in `src/features/settings/SettingField.tsx` (`Hints`), from each field's `min` and `max`, with units.

**Checkpoint**: US1 + US2 = MVP. Data survives upgrades, damage and sleep.

---

## Phase 5: User Story 3 - Save a diagnostics report and find the logs (Priority: P2)

**Goal**: A redacted, readable diagnostics report saved through the system dialog; Open log folder; logs capped at about 5 MB.

**Independent Test**: quickstart.md M7; `tests/diagnostics.rs`.

### Tests for User Story 3

- [X] T027 [P] [US3] Unit tests in `src-tauri/src/diagnostics/redact.rs`, one per row of contracts/diagnostics-report.md "Redaction rules":
  - addresses with queries and credentials become the host;
  - drive and UNC paths become the last component;
  - `file=` values become `*.<ext>`;
  - every quote style becomes `"…"`;
  - lines longer than 500 characters are cut;
  - clean lines are unchanged.
- [X] T028 [P] [US3] Integration tests in new `src-tauri/tests/diagnostics.rs`:
  - `report_has_no_names_addresses_or_folders`: a library seeded with known names, addresses and folders, plus log lines that contain them;
  - `counts_match`;
  - `sections_in_order`;
  - `report_in_error_state`: the Library and Scans sections say "Not available";
  - `last_200_lines_across_files`: newest file last;
  - `save_to_a_read_only_folder_leaves_nothing`;
  - `report_is_fast`: 50,000 channels and full logs, < 2 s in release and < 6 s in debug (plan.md Performance Goals).

  Follow contracts/diagnostics-report.md.
- [X] T029 [P] [US3] Vitest in `src/features/settings/SettingsPage.test.tsx` (or a new `AboutDiagnostics.test.tsx`):
  - Save diagnostics report… calls the command and shows the toast from contracts/ui.md;
  - a cancelled save shows nothing;
  - Open log folder calls its command.

### Implementation for User Story 3

- [X] T030 [US3] Implement `src-tauri/src/diagnostics/redact.rs`, then `report.rs` and `mod.rs` (research.md R7, contracts/diagnostics-report.md):
  - an input struct (versions, counts, scans, settings, log lines) gathered from the database and the log folder;
  - Windows version from the registry through `windows-registry` (cfg(windows), falling back to "Windows (version unknown)");
  - `render(input) -> String`;
  - `last_lines(log_dir, 200)`.
- [X] T031 [US3] In `src-tauri/src/commands/app.rs`, add `save_diagnostics_report` and `open_log_folder` as in contracts/commands.md:
  - the save dialog opens from Rust, sharing the file-dialog lock;
  - the report is built in `spawn_blocking`;
  - it is written with `portability::write::write_atomic`;
  - the log line is `diagnostics report saved lines=<n>`.

  Register both in `src-tauri/src/lib.rs`. Change `LOG_FILES_KEPT` to 4 there (research.md R8).
- [X] T032 [US3] Add wrappers in `src/lib/tauri.ts`. Add **Save diagnostics report…** and **Open log folder** to `src/features/settings/AboutDiagnostics.tsx`, with the toast. Add **Save diagnostics report…** to `src/components/RecoveryScreen.tsx` (needs T025).

**Checkpoint**: users can send a safe report.

---

## Phase 6: User Story 4 - Use StreamShelf with the keyboard, high contrast and large text (Priority: P2)

**Goal**: A shortcut set with a help dialog, visible focus everywhere, forced-colours support, and the Windows Text size up to 200% with a layout that reflows.

**Independent Test**: quickstart.md M8–M9; Vitest below.

### Tests for User Story 4

- [ ] T033 [P] [US4] Vitest `src/lib/shortcuts.test.ts`, following data-model.md "Shortcut" (`Shortcut.keys`, `Shortcut.area`, `Shortcut.action`, `Shortcut.inTextFields`):
  - every key the global handler acts on is in the registry;
  - single-key entries have `inTextFields: false`;
  - no two entries share keys in the same area.
- [ ] T034 [P] [US4] Vitest `src/components/ShortcutsDialog.test.tsx`:
  - opens with F1, and with ? outside text fields;
  - ? in a search box types a "?";
  - one table per area, with keys shown as `kbd`;
  - Esc closes it and returns focus.
- [ ] T035 [P] [US4] Vitest in `src/components/AppShell.test.tsx`:
  - Ctrl+1…Ctrl+9 open the sidebar pages in order and focus each `h1`;
  - Ctrl+F from another page opens Discover with the search focused.

### Implementation for User Story 4

- [ ] T036 [US4] Write the registry in `src/lib/shortcuts.ts` as in research.md R11, with entries shaped as data-model.md `Shortcut.keys`, `Shortcut.area`, `Shortcut.action` and `Shortcut.inTextFields`. Include the existing player, playlist and list keys exactly as their components handle them. Read `PlayerView.tsx`, `PlaylistPage.tsx` and the list components to list them correctly.
- [ ] T037 [US4] Add the global handler to `src/components/AppShell.tsx`: Ctrl+1…9, F1 and ?, Ctrl+F. Ignore single keys in text fields (input, textarea, contenteditable, `role="combobox"`). Remove the page-local Ctrl+F handler from `src/features/discover/DiscoverPage.tsx`, or make it defer to the global one, so focus behaviour stays as tested. Move focus to the page `h1` after navigation.
- [ ] T038 [US4] Implement `src/components/ShortcutsDialog.tsx` (Radix Dialog) from the registry, as in contracts/ui.md "Keyboard shortcuts dialog".
- [ ] T039 [P] [US4] Forced-colours styling (research.md R10, contracts/ui.md "High contrast"):
  - rules in `src/styles/index.css`;
  - `forced-colors:` classes where components need borders or markers: the selected nav item in `src/components/NavSidebar.tsx`, pills and chips (`src/components/HealthChip.tsx` and the shared pill styles), the drop line in `src/features/playlists/PlaylistPage.tsx`, toasts, dialogs, and the progress bar in `src/components/ScanStatusIndicator.tsx`.
- [ ] T040 [US4] Text size (research.md R9): in `src-tauri/src/display.rs`, read `TextScaleFactor` (cfg(windows), default 100, clamped to 100–225). In `src-tauri/src/lib.rs`, apply `set_zoom(factor / 100)` to the main webview at setup and on `WindowEvent::Focused(true)`. Add a unit test for clamping and parsing.
- [ ] T041 [US4] Narrow-width layout (contracts/ui.md "Text size and narrow widths"):
  - below 900 CSS px, the icon rail with tooltips in `src/components/NavSidebar.tsx`;
  - fewer Discover grid columns in `src/features/discover/`;
  - the details panel as an overlay in `src/components/ChannelDetailPanel.tsx`;
  - dialog size caps (≤ 90% of the window, scrolling inside) in shared dialog classes.

  Check at 512 CSS px in a browser window during development.

**Checkpoint**: keyboard, high contrast and large text work across the app.

---

## Phase 7: User Story 5 - Clearer messages and fewer details leaving the backend (Priority: P3)

**Goal**: A "couldn't be reached" message, opaque Recently Played IDs and stable Discover timing tests.

**Independent Test**: quickstart.md M10 (first step); the tests below.

### Tests for User Story 5

- [ ] T042 [P] [US5] Unit tests in `src-tauri/src/playback/detect.rs`: `Dns` and `Connect` map to data-model.md `PlaybackFailure.unreachable`; `Timeout` stays `no_answer`. Integration test `unknown_host_is_unreachable` in `src-tauri/tests/playback.rs`. Vitest in `src/features/player/` for the message and hint in contracts/ui.md "Player failure".
- [ ] T043 [P] [US5] Unit test in `src-tauri/src/db/history.rs`: data-model.md `RecentEntry.id` is `re_` followed by 32 hex characters and stable for a stream. Integration test `recent_entries_carry_no_stream_keys` in `src-tauri/tests/playback.rs` (the serialized page contains no stream key or address). Update `src/features/recent/RecentPage.test.tsx` fixtures to use `id`.

### Implementation for User Story 5

- [ ] T044 [US5] Add data-model.md `PlaybackFailure.unreachable` in `src-tauri/src/models/playback.rs` (log code `unreachable`). Map `Dns`/`Connect` in `src-tauri/src/playback/detect.rs` (research.md R12), keeping the `offline` rule unchanged. Add the message and hint in `src/features/player/failures.ts`.
- [ ] T045 [US5] Replace data-model.md `RecentEntry.streamKey` with `RecentEntry.id` in `src-tauri/src/models/playback.rs` and `src-tauri/src/db/history.rs`, using the playlist entry-ID hashing (research.md R13). Use `entry.id` as the list key in `src/features/recent/RecentPage.tsx`.
- [ ] T046 [US5] In `src-tauri/tests/discover.rs`, time 5 runs after the warm-up and assert on the median. The budget is 150 ms in release and 300 ms in debug, and the message names the budget (research.md R14). Run the `discover` test binary once here; T053 runs the 10 repetitions. Apply the same median to the page and move timings in `src-tauri/tests/playlists.rs` (`page_of_5000_entry_playlist_is_fast`), which also missed its 100 ms debug budget by a few ms on a slow run during US3.

**Checkpoint**: follow-ups from 006 closed.

---

## Phase 8: User Story 6 - Read the guide, attribution and boundaries (Priority: P3)

**Goal**: An offline Help section and source attribution with a Terms button.

**Independent Test**: quickstart.md M10; Vitest below.

### Tests for User Story 6

- [ ] T047 [P] [US6] Rust tests for `SourceSummary`:
  - in `src-tauri/src/db/sources.rs`: data-model.md `SourceSummary.attribution` (trimmed, null when empty), `SourceSummary.hasTerms` (http(s) only) and `SourceSummary.termsHost`;
  - in `src-tauri/tests/sources_repo.rs`: `open_source_terms` refuses a source without a terms page.

  Vitest in `src/features/settings/sources/SourceRow.test.tsx` (or the existing sources tests): the attribution line, "Added by you", and the Terms button's name and command.
- [ ] T048 [P] [US6] Vitest `src/features/help/HelpPage.test.tsx`:
  - the contents list links to every section in research.md R15;
  - every section has an `h2` and an anchor;
  - the shortcuts section renders the registry;
  - no live outside links;
  - the Keyboard shortcuts section has a "Show as a dialog" button that opens the dialog (contracts/ui.md).

### Implementation for User Story 6

- [ ] T049 [US6] Source attribution and the Terms button:
  - add data-model.md `SourceSummary.attribution`, `SourceSummary.hasTerms` and `SourceSummary.termsHost` in `src-tauri/src/models/source.rs` and `src-tauri/src/db/sources.rs`;
  - add `open_source_terms(sourceId)` in `src-tauri/src/commands/sources.rs` through T004's URL helper, and register it in `lib.rs`;
  - add the wrapper in `src/lib/tauri.ts`;
  - show the attribution line and the Terms button in `src/features/settings/sources/SourceRow.tsx` (contracts/ui.md "Settings → Sources").
- [ ] T050 [US6] Write the Help content in `src/features/help/`. Use one component per section from research.md R15, and replace T005's placeholder `HelpPage.tsx`.
  - Legal and usage follows product spec §3, and Privacy follows the constitution's local-first rules.
  - Troubleshooting covers: a stream won't play (each failure message), a source won't load, the recovery screen, SmartScreen, and sending a diagnostics report.
  - About this version covers the version, the signing status and the checksum.
  - The Keyboard shortcuts section has the "Show as a dialog" button (FR-018).

  Also finish `RELEASE_NOTES.md` for 1.0.0 with the user-visible changes of Phases 1–7.

**Checkpoint**: all stories done.

---

## Phase 9: Polish & Cross-Cutting Concerns

- [ ] T051 [P] Update `README.md`: install, upgrade and uninstall; signing status and checksum; no update check; diagnostics; the Help section; the privacy note; §15 item 1 (no default catalog). Update `docs/StreamShelf_Product_Specification.md` with Phase 7 notes under §13 in the italic style of earlier phases. Mark §15 item 1 decided, and mark the Recently Played follow-up as done.
- [ ] T052 Set the version to **1.0.0** in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json` (contracts/release.md). T006's test checks they match. Regenerate `package-lock.json` and `Cargo.lock`.
- [ ] T053 Write `specs/007-release-hardening/validation.md` with three sections:
  - **(a)** Accessibility audit (FR-022): contrast of new elements, names, focus order, announcements and reduced motion across every screen and dialog, and the forced-colours walk-through results.
  - **(b)** The full quality gate from quickstart.md, including the SC-008 repetitions (full `cargo test` 3 times, `discover` 10 times), bindings clean and capabilities unchanged. Also record the backup time for the largest database used in M4 (plan.md target: < 5 s for 100 MB).
  - **(c)** The manual scenario table M1–M10, ready for the run with the user. After the run, check that the log folder holds at most about 5 MB (SC-010).

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: no dependencies.
- **Foundational (Phase 2)**: depends on Setup; blocks all stories.
- **US1 (Phase 3)** and **US2 (Phase 4)**: depend on Foundational; independent of each other. Together they are the MVP.
- **US3 (Phase 5)**: depends on Foundational. T032 also adds a button to US2's recovery screen (T025).
- **US4 (Phase 6)**: depends on Foundational (the Help route for Ctrl+9). Its registry lists the keys that exist when it is written.
- **US5 (Phase 7)**: depends on Foundational only.
- **US6 (Phase 8)**: depends on Foundational (T004 URL helper, T005 route). Its shortcuts section reuses US4's registry (T036); if US4 isn't done yet, the section shows a link to the dialog instead.
- **Polish (Phase 9)**: after all stories.

### Within Each Story

- Tests first; they must fail before the implementation.
- Models before repository code; repository code before commands; commands before wrappers; wrappers before UI.
- Shared files are edited in sequence: `lib.rs`, `commands/app.rs`, `tauri.ts`, `RecoveryScreen.tsx`, `NavSidebar.tsx`, `models/playback.rs`.

### Parallel Opportunities

- Phase 1: T003 alongside T001–T002.
- Phase 2: T004 and T005 together.
- US1: T008 and T009 together, alongside T006.
- US2: tests T011–T016 together; T018 and T020 together after T017.
- US3: tests T027–T029 together.
- US4: tests T033–T035 together; T039 alongside T036–T038.
- US5: T042 and T043 together.
- US6: T047 and T048 together.
- After Foundational, US1–US6 can proceed in parallel by different people, merging carefully in `lib.rs` and `tauri.ts`.

---

## Parallel Example: User Story 2

```text
Task: "T011 [US2] backup unit tests in src-tauri/src/db/backup.rs"
Task: "T012 [US2] backup integration tests in src-tauri/tests/migrations.rs"
Task: "T013 [US2] recovery tests in src-tauri/tests/recovery.rs"
Task: "T014 [US2] scan-gap tests in src-tauri/tests/scan_lifecycle.rs"
Task: "T015 [US2] RecoveryScreen.test.tsx"
Task: "T016 [US2] setting ranges in SettingsPage.test.tsx"
```

## Parallel Example: User Story 4

```text
Task: "T033 [US4] shortcuts.test.ts"
Task: "T034 [US4] ShortcutsDialog.test.tsx"
Task: "T035 [US4] AppShell.test.tsx navigation keys"
```

---

## Implementation Strategy

### MVP First (User Stories 1 and 2)

1. Phase 1 Setup, then Phase 2 Foundational.
2. US1 (installer) and US2 (backups, recovery, scan guard).
3. **Stop and validate**: M1–M6 and the gate. This is a releasable app that can't lose data.

### Incremental Delivery

1. MVP (US1 + US2).
2. US3 diagnostics: support becomes possible.
3. US4 accessibility: keyboard, high contrast, text size.
4. US5 follow-ups: messages, IDs, stable tests.
5. US6 Help and attribution, then Polish (version 1.0.0, docs, validation).

Each story is reviewed and committed on its own, as in earlier features.

---

## Notes

- [P] tasks touch different files and have no dependency on unfinished tasks.
- Never log or return paths, addresses, stream keys or names; the report redacts every log line.
- Capabilities stay `core:default` and `log:default`; folders, URLs and dialogs open from Rust.
- Source files use LF line endings without a BOM.
- Run `cargo test` on its own; watch disk space (drive C: is nearly full).

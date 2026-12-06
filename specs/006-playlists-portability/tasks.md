# Tasks: Playlists and Portability

**Input**: Design documents from `/specs/006-playlists-portability/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ (commands.md, playlist-file.md, ui.md), quickstart.md

**Tests**: Required. Constitution Principle IV makes tests mandatory for parsers, normalizers, repositories and migrations, and for UI behaviour that acceptance depends on. Test tasks come before the implementation they cover and should fail first. Automated tests use only fixture files, temp folders and in-memory or temp databases; none contacts the internet.

**Organization**: Tasks are grouped by user story, so each story can be implemented and tested on its own. US1 is the MVP. US2–US5 are all P2 and depend only on US1; US5 (import) reuses US4's file types.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Which user story this task belongs to (US1–US5)

## Path Conventions

- Backend: `src-tauri/src/`, tests in `src-tauri/tests/`
- Frontend: `src/`, tests beside components (`*.test.tsx`)
- Generated bindings: `src/lib/bindings/` (written by `cargo test`)

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependency, module skeletons, test helpers.

- [X] T001 Add `@radix-ui/react-dropdown-menu` to `package.json` dependencies (research.md R7) and run `npm install`. Confirm `src-tauri/capabilities/` is unchanged.
- [X] T002 Create empty module skeletons with doc comments (Tauri-free where stated in plan.md) and declare them:
  - `src-tauri/src/db/playlists.rs` (in `db/mod.rs`)
  - `src-tauri/src/portability/mod.rs` with `file.rs`, `import.rs`, `export.rs`, `m3u_export.rs` and `write.rs` (in `lib.rs`)
  - `src-tauri/src/models/playlist.rs` (in `models/mod.rs`)
  - `src-tauri/src/commands/playlists.rs` and `src-tauri/src/commands/portability.rs` (in `commands/mod.rs`)
  - `src/features/playlists/` files `PlaylistPage.tsx`, `PlaylistDialogs.tsx`, `ImportPreviewDialog.tsx`, `usePointerReorder.ts`; `src/components/AddToPlaylistMenu.tsx`, `Toaster.tsx`, `toastStore.ts`
- [X] T003 [P] Extend `src-tauri/tests/common/mod.rs` with playlist helpers: a temp-file database with two turned-on sources sharing one stream and one source with its own streams (built through the Phase 2 importer from inline M3U text), and `playlist_with(&state, name, &[channel ids])`. Create `src-tauri/tests/fixtures/playlists/` with a `README.md` listing the fixture files T053 adds. (Done: `Env::playlist_library()` with three sources and `streams::*` addresses; `playlist_with` is added with T019, once the state methods exist.)

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Schema v6, shared types and helpers, the toast region. Every story depends on them.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

### Tests for Foundation

- [X] T004 [P] Add `phase5_database_upgrades_to_v6` to `src-tauri/tests/migrations.rs`. Build a v5 database with sources, channels, history, settings, a hand-made `playlists` row and two `playlist_channels` rows (one naming a channel, one naming none). Upgrading must:
  - keep every source, channel, history and settings row;
  - give the playlist data-model.md `Playlist.nameKey` with the unique index;
  - create `playlist_entries` with data-model.md `PlaylistEntry.streamKey` (from the channel), `PlaylistEntry.entryId` (correct hash), `PlaylistEntry.position` (dense), and the snapshot fields;
  - drop the unmatched old row and `playlist_channels`.

  Update the supported version to 6 and fix other version assertions.
- [X] T005 [P] Write unit tests in `src-tauri/src/portability/mod.rs` for the shared helpers:
  - `entry_id(stream_key)` gives data-model.md `PlaylistEntry.entryId`;
  - `clean_line` removes control characters and trims, and `clean_text` also keeps line breaks;
  - `cut(text, n)` cuts by characters, not bytes, and reports if it cut;
  - `name_key` gives data-model.md `Playlist.nameKey` with Unicode lower-casing ("ÉCOLE" = "école").
- [X] T006 [P] Write `src/components/Toaster.test.tsx` (research.md R13):
  - a toast shows its message in a polite status region and an error in an alert region;
  - at most 3 toasts are shown;
  - a toast disappears after 8 s (fake timers), but not while it is hovered or focused;
  - the action button runs its callback and closes the toast;
  - Close works with the keyboard.

### Implementation for Foundation

- [X] T007 Write `src-tauri/src/db/migrations/0006_playlists.sql` following data-model.md "Migration `0006_playlists`" (steps 1–4). Register it in `src-tauri/src/db/mod.rs` with an `M::up_with_hook` that fills data-model.md `PlaylistEntry.entryId` for every row (step 5), as 0004 runs `refresh_discovery_columns`. T004 passes.
- [X] T008 [P] Implement the helpers in `src-tauri/src/portability/mod.rs`:
  - limits as constants: 500 playlists, 5,000 entries, name 100, description 500, channel name 200, source name 100, file 10 MB;
  - `entry_id`, `clean_line`, `clean_text`, `cut` and `name_key`.

  T005 passes.
- [X] T009 [P] Define the types in `src-tauri/src/models/playlist.rs` with ts-rs exports, exactly as in contracts/commands.md "Types":
  - `PlaylistSummary`, `PlaylistEntry`, `PlaylistEntryPage`, `PlaylistMembership`, `AddToPlaylistResult`;
  - `ExportOutcome`;
  - `ImportSkipReason`, `ImportPreviewPlaylist`, `ImportPreview`, `ImportChoice`, `ImportResult`.

  Add `not_in_sources: bool` (default false) to `PlayerChannel` in `src-tauri/src/models/playback.rs`, set false on every Phase 5 path. Run `cargo test` to regenerate `src/lib/bindings/`.
- [X] T010 [P] Implement `src/components/toastStore.ts` (Zustand `show({ message, tone, action? })`, `dismiss(id)`, at most 3) and `src/components/Toaster.tsx` (research.md R13, contracts/ui.md). Render it once in `src/components/AppShell.tsx`. T006 passes. (Done: the regions are live regions by `aria-live`, not `role="alert"`/`"status"`, so pages' own alerts stay unique for tests and screen readers; Undo uses the text colour, since accent text on `surface-2` is about 4.05:1.)

**Checkpoint**: v6 schema, types and helpers ready; user stories can begin.

---

## Phase 3: User Story 1 - Make playlists and play from them (Priority: P1) 🎯 MVP

**Goal**: Create, rename, describe and delete playlists; add channels from details and the player; list, play and remove entries.

**Independent Test**: spec.md User Story 1 "Independent Test": two playlists, one channel in both, play from a playlist, remove, rename, describe, delete one, channels still in Discover.

### Tests for User Story 1

- [X] T011 [P] [US1] Write unit tests in `src-tauri/src/db/playlists.rs` for playlists:
  - create stores data-model.md `Playlist.id` (`pl_` + 32 hex), `Playlist.name`, `Playlist.description`, `Playlist.createdAt` and `Playlist.updatedAt`;
  - names are cleaned and checked: empty, 101 characters, or a duplicate differing only in case (via `Playlist.nameKey`) each give the contracts/commands.md message;
  - a 501-character description is refused;
  - rename and describe change `updatedAt`;
  - `list` returns name A–Z ignoring case, with entry counts;
  - delete removes the playlist and its entries only;
  - the 501st playlist is refused.
- [X] T012 [P] [US1] Write unit tests in `src-tauri/src/db/playlists.rs` for entries:
  - add appends with data-model.md `PlaylistEntry.position` = count, and fills the snapshot from the primary channel: `PlaylistEntry.name`, `PlaylistEntry.streamUrl`, `PlaylistEntry.logoUrl`, `PlaylistEntry.countryCode`, `PlaylistEntry.languages`, `PlaylistEntry.genres`, `PlaylistEntry.sourceName`, `PlaylistEntry.channelId` and `PlaylistEntry.addedAt`;
  - adding the same stream again returns `already_there`, and a channel of another source with the same stream also counts as there;
  - remove closes the gap; the 5,001st add is refused;
  - `entries_page` returns position order with connection fields, limit clamped to 1–200;
  - `membership(channel)` marks containing and full playlists;
  - `create_with_channel` is all-or-nothing;
  - undo of a remove restores the row at its old position.
- [X] T013 [P] [US1] Write `src-tauri/tests/playlists.rs::delete_keeps_channels_history_and_other_playlists`, `same_stream_once_per_playlist` and `two_sources_same_stream_is_one_entry`, using the T003 helpers.
- [X] T014 [P] [US1] Write `src/features/playlists/PlaylistsPage.test.tsx` (contracts/ui.md "My Playlists"), with `mockIPC`:
  - the empty state;
  - New playlist creates and lists the playlist, and the duplicate-name error is announced under the field;
  - rows show "N channels" and "Updated … ago", sorted A–Z;
  - the More actions menu has Rename and Delete; Delete is an `alertdialog` with Cancel focused first and Delete removing the playlist;
  - Enter on a row opens `#/playlists/:id`.
- [X] T015 [P] [US1] Write `src/features/playlists/PlaylistPage.test.tsx` (US1 part):
  - entries in order with name, country and health chip;
  - Play calls `play_playlist_entry`, and closing the player returns focus to the row;
  - Remove shows the toast; Undo calls `undo_remove_from_playlist` and the row is back; focus moves to the next row after a remove;
  - the empty state with Go to Discover;
  - the "no longer exists" state;
  - Rename and description edits update the header.
- [X] T016 [P] [US1] Write `src/components/AddToPlaylistMenu.test.tsx`:
  - the menu lists playlists A–Z with checked state from `playlists_for_channel`; a full playlist is disabled with "(full)";
  - checking calls `add_to_playlist` and unchecking calls `remove_channel_from_playlist`, each with the announcement and toast;
  - New playlist… opens the dialog, and "Create and add" calls `create_playlist_with_channel`;
  - with no playlists only New playlist… shows.

  Extend `src/components/ChannelDetailPanel.test.tsx` and `src/features/player/PlayerView.test.tsx`: the button is present, and opening the menu in the player keeps playback and the focus trap.

### Implementation for User Story 1

- [X] T017 [US1] Implement playlists in `src-tauri/src/db/playlists.rs`: `create`, `update`, `delete`, `get`, `list`. Use data-model.md `Playlist.id`, `Playlist.name`, `Playlist.nameKey`, `Playlist.description`, `Playlist.createdAt` and `Playlist.updatedAt`, the 500 limit, and contracts/commands.md errors. T011 passes.
- [X] T018 [US1] Implement entries in `src-tauri/src/db/playlists.rs`:
  - `add_channel`, `create_with_channel`, `remove`, `remove_channel`, `membership`;
  - `entries_page`: LEFT JOIN on the primary channel (research.md R3), with the snapshot refresh of returned connected rows (R4);
  - `restore_removed`.

  Rows carry data-model.md `PlaylistEntry.playlistId` (cascade delete), `PlaylistEntry.streamKey`, `PlaylistEntry.entryId` and `PlaylistEntry.addedAt`. Snapshots are written from the primary channel into `PlaylistEntry.name`, `PlaylistEntry.streamUrl`, `PlaylistEntry.logoUrl`, `PlaylistEntry.countryCode`, `PlaylistEntry.languages`, `PlaylistEntry.genres`, `PlaylistEntry.sourceName` and `PlaylistEntry.channelId`. Every mutation sets `Playlist.updatedAt` and keeps data-model.md `PlaylistEntry.position` dense (R5). T012 passes.
- [X] T019 [US1] Add playlist methods to `src-tauri/src/state.rs`, wrapping `db::playlists` through `with_db`. Add a bounded "recent removals" store for Undo (20 rows, 10 minutes; contracts/commands.md `undo_remove_from_playlist`). Add `play_playlist_entry` for **connected** entries, delegating to `start_playback(channelId)`; the unconnected path is T037.
- [X] T020 [US1] Implement the commands in `src-tauri/src/commands/playlists.rs` and register them in `src-tauri/src/lib.rs`: `list_playlists`, `create_playlist`, `update_playlist`, `delete_playlist`, `get_playlist`, `list_playlist_entries`, `playlists_for_channel`, `add_to_playlist`, `create_playlist_with_channel`, `remove_from_playlist`, `remove_channel_from_playlist`, `undo_remove_from_playlist`, `play_playlist_entry`. Log lines as in contracts/commands.md "Logs" (no names). T013 passes.
- [X] T021 [P] [US1] Add typed wrappers for the T020 commands to `src/lib/tauri.ts` and re-export the new types.
- [X] T022 [US1] Implement `src/features/playlists/PlaylistDialogs.tsx`: the name and description dialog (create, rename, "Create and add" variant; counter at 80+; errors linked with `aria-describedby`) and the delete `alertdialog` (contracts/ui.md).
- [X] T023 [US1] Replace `src/features/playlists/PlaylistsPage.tsx` per contracts/ui.md "My Playlists": the list, the empty state, New playlist, and the More actions menu. Leave Import, Export and Export all as disabled placeholders until US4/US5. T014 passes.
- [X] T024 [US1] Implement `src/features/playlists/PlaylistPage.tsx` and add the route `playlists/:id` in `src/app/router.tsx`:
  - a virtualized list paged at 200 by `list_playlist_entries`;
  - the row layout from contracts/ui.md (no drag handle yet);
  - Play, the More actions menu with Remove, the toast with Undo, and focus after a remove;
  - opening the Phase 4 detail panel for connected rows;
  - the empty and not-found states;
  - a re-read on window focus.

  T015 passes.
- [X] T025 [US1] Implement `src/components/AddToPlaylistMenu.tsx` (Radix DropdownMenu with checkbox items, research.md R7). Add it to `src/components/ChannelDetailPanel.tsx` next to Play, and to the top bar of `src/features/player/PlayerView.tsx`. T016 passes.

**Checkpoint**: Story 1 works end to end: the MVP.

---

## Phase 4: User Story 2 - Reorder a playlist (Priority: P2)

**Goal**: Drag and keyboard reordering, saved at once, announced, stable after restarts and scans.

**Independent Test**: spec.md User Story 2 "Independent Test".

### Tests for User Story 2

- [X] T026 [P] [US2] Write unit tests in `src-tauri/src/db/playlists.rs` for `move_entry`:
  - moves up, down, to the top and to the bottom; out-of-range targets are clamped;
  - it returns the final position and total, and sets `Playlist.updatedAt`;
  - `positions_stay_dense`: after a pseudo-random sequence of add, remove, move and restore (fixed seed, 1,000 steps), data-model.md `PlaylistEntry.position` is exactly `0..n`.
- [X] T027 [P] [US2] Extend `src/features/playlists/PlaylistPage.test.tsx` with reordering:
  - Alt+Up, Alt+Down, Alt+Home and Alt+End call `move_playlist_entry` with the right targets, keep focus on the moved row, and announce "Moved to N of M";
  - the edges announce "Already at the top" / "Already at the bottom";
  - the menu has Move up, Move down, Move to top and Move to bottom;
  - a pointer drag on the handle (pointerdown, pointermove past two rows, pointerup) calls the move once, and Escape cancels the drag;
  - with reduced motion, rows move without animation.

### Implementation for User Story 2

- [X] T028 [US2] Implement `move_entry` in `src-tauri/src/db/playlists.rs` (research.md R5) and the `move_playlist_entry` command in `src-tauri/src/commands/playlists.rs` with its wrapper in `src/lib/tauri.ts`. T026 passes.
- [X] T029 [US2] Implement `src/features/playlists/usePointerReorder.ts` (research.md R6): pointer capture on the handle, the drop index from row geometry, a drop line, auto-scroll within 48 px of the edges of the virtual list's scroll element, Escape to cancel, and one move on drop.
- [X] T030 [US2] Wire reordering into `src/features/playlists/PlaylistPage.tsx`:
  - the drag handle ("Reorder <name>") and the Alt-key handlers;
  - the move items in the More actions menu;
  - the polite live region messages;
  - an optimistic reorder rolled back on error.

  T027 passes.
- [X] T031 [US2] Add `order_survives_restart` to `src-tauri/tests/playlists.rs`: reorder, reopen the database file, and the same order comes back.

**Checkpoint**: Stories 1 and 2 work independently.

---

## Phase 5: User Story 3 - Entries survive source changes (Priority: P2)

**Goal**: Not working warnings, Not in your sources entries, automatic reconnection, playing unconnected entries on request.

**Independent Test**: spec.md User Story 3 "Independent Test".

### Tests for User Story 3

- [X] T032 [P] [US3] Write `src-tauri/tests/playlists.rs::order_survives_source_changes_and_scans` (SC-004). This and T033 confirm the US1 connection logic (T018) under source changes, so they may pass as soon as they are written; a failure means T018 needs fixing. With entries from two sources:
  - a full scan (`ScanService` with local `wiremock` streams), a re-import of a source, turning a source off and on, and removing a source change no data-model.md `PlaylistEntry.position` and no membership;
  - entries of the turned-off or removed source read as not connected, with snapshot names.
- [X] T033 [P] [US3] Write `src-tauri/tests/playlists.rs::entries_reconnect_when_a_source_lists_the_stream_again`:
  - re-adding the removed source's file reconnects its entries, with current names and health;
  - a stream listed by two sources stays connected when one source is turned off.

  Also write `snapshot_follows_the_channel`: renaming the channel through a re-import updates data-model.md `PlaylistEntry.name` on the next page read, without changing `Playlist.updatedAt`.
- [X] T034 [P] [US3] Add to `src-tauri/tests/playback.rs`:
  - `unconnected_entry_plays_from_saved_address`: a local `wiremock` HLS stream whose source was removed plays through `play_playlist_entry`, with `PlayerChannel.notInSources` true and history recorded under the stream key;
  - `unconnected_private_address_is_blocked`: a saved address on a private IP gives `blocked_address` with no connection.
- [X] T035 [P] [US3] Extend `src/features/playlists/PlaylistPage.test.tsx` with the entry states:
  - an unavailable entry shows the health chip and the "Not working — …" warning, still has Play, and keeps its place;
  - a not-connected entry shows "Not in your sources", initials and no health chip, and Enter opens the saved-details panel (contracts/ui.md "Open details") with Play and Remove;
  - a `channel-health-updated` event updates a row's chip.
- [X] T036 [P] [US3] Extend `src/features/player/PlayerView.test.tsx`: with `notInSources`, the player shows the "Not in your sources" chip instead of health, and failure panels don't offer Check again, and the Add to playlist button is not shown.

### Implementation for User Story 3

- [X] T037 [US3] Implement the unconnected path of `play_playlist_entry` in `src-tauri/src/state.rs` (research.md R12). Read data-model.md `PlaylistEntry.streamUrl` and `PlaylistEntry.streamKey` from the entry and start a Phase 5 session through `PlaybackService::start`. Adjust `src-tauri/src/playback/mod.rs` `StartRequest` so it needs no channel row: the channel ID becomes the entry ID, and history records the stream key. The `PlayerChannel` gets the snapshot name, `healthStatus: unknown`, `hasLogo: false` and `notInSources: true`. T034 passes.
- [X] T038 [US3] Show the entry states in `src/features/playlists/PlaylistPage.tsx`:
  - the warning line for unavailable entries;
  - the Not in your sources chip with "Saved from <source>";
  - initials only for unconnected rows (no logo request);
  - the saved-details panel;
  - live health updates from the scan store.

  T035 passes.
- [X] T039 [US3] Show the Not in your sources chip and hide Check again and Add to playlist for `notInSources` in `src/features/player/PlayerView.tsx` and `src/features/player/failures.ts`. T036 passes.
- [X] T040 [US3] Change the removal wording in `src/features/settings/sources/SourceRow.tsx` to "Playlist entries that refer to them stay, marked Not in your sources." and update `SourceRow.test.tsx`.

**Checkpoint**: Stories 1–3 work independently.

---

## Phase 6: User Story 4 - Export playlists (Priority: P2)

**Goal**: One or all playlists to a version 1 file; one playlist as M3U; atomic writes through the save dialog.

**Independent Test**: spec.md User Story 4 "Independent Test".

### Tests for User Story 4

- [X] T041 [P] [US4] Write unit tests in `src-tauri/src/portability/file.rs`: the version 1 types serialize to the exact shape in contracts/playlist-file.md, with camelCase names, `null` for absent values, empty arrays present, two-space indentation and a trailing newline; and they deserialize while ignoring unknown fields.
- [X] T042 [P] [US4] Write unit tests in `src-tauri/src/portability/export.rs`:
  - the document is built from playlists and entries in position order, with data-model.md `PlaylistEntry.name`, `PlaylistEntry.streamUrl`, `PlaylistEntry.logoUrl`, `PlaylistEntry.countryCode`, `PlaylistEntry.languages`, `PlaylistEntry.genres`, `PlaylistEntry.sourceName` and `PlaylistEntry.channelId`, and `Playlist.name`, `Playlist.description`, `Playlist.createdAt` and `Playlist.updatedAt`;
  - there is no `Playlist.id`, health or settings (FR-019);
  - suggested file names replace `<>:"/\|?*` and control characters and are trimmed to 120 characters.
- [X] T043 [P] [US4] Write unit tests in `src-tauri/src/portability/m3u_export.rs` (contracts/playlist-file.md "M3U export"):
  - the header and per-entry lines are correct; empty attributes are omitted;
  - quotes, commas and line breaks are stripped;
  - genres use display names joined by `;`;
  - entries with invalid addresses are left out and counted.
- [X] T044 [P] [US4] Write unit tests in `src-tauri/src/portability/write.rs` with a temp folder:
  - the whole content is written and replaces an existing file;
  - a write into a read-only or missing folder returns an error and leaves no file or temp file (FR-021).
- [X] T045 [P] [US4] Write in `src-tauri/tests/portability.rs`:
  - `export_has_no_settings_or_health`;
  - `export_refreshes_snapshots_first`;
  - `m3u_export_reimports_as_a_source_with_the_same_keys`: write the M3U, add it as a source with the Phase 2 importer, and every entry reads as connected.

  These call the Tauri-free export functions with temp paths.
- [X] T046 [P] [US4] Extend `src/features/playlists/PlaylistsPage.test.tsx` and `PlaylistPage.test.tsx`:
  - Export…, Export all… and Export as M3U… call the commands;
  - `saved` shows the toast with counts plus the stream-address note, once;
  - `leftOut` shows its line; `cancelled` shows nothing;
  - an error shows the alert toast;
  - Export all is disabled with no playlists.

### Implementation for User Story 4

- [X] T047 [P] [US4] Implement the version 1 types in `src-tauri/src/portability/file.rs` (research.md R8, contracts/playlist-file.md). T041 passes.
- [X] T048 [P] [US4] Implement `src-tauri/src/portability/write.rs` (atomic temp file and rename; temp file removed on failure, research.md R11). T044 passes.
- [X] T049 [US4] Implement `src-tauri/src/portability/export.rs`, the document builder and file-name suggestion, and `export_rows(conn, ids)` in `src-tauri/src/db/playlists.rs`. `export_rows` refreshes snapshots of the whole playlist first (R4) and returns playlists in list order. T042 passes.
- [X] T050 [P] [US4] Implement `src-tauri/src/portability/m3u_export.rs`. T043 passes.
- [X] T051 [US4] Implement `export_playlists` and `export_playlist_m3u` in `src-tauri/src/commands/portability.rs`:
  - open the save dialog in Rust with the filter and suggested name (contracts/commands.md);
  - do the work in `spawn_blocking` under a dialog-busy guard;
  - log the file name only;
  - register both in `src-tauri/src/lib.rs`.

  T045 passes.
- [X] T052 [US4] Add the wrappers to `src/lib/tauri.ts`, and enable Export…, Export all… and Export as M3U… in `src/features/playlists/PlaylistsPage.tsx` and `PlaylistPage.tsx`, with the toasts and the note (contracts/ui.md "Export"). T046 passes.

**Checkpoint**: Stories 1–4 work independently.

---

## Phase 7: User Story 5 - Import playlists with a preview (Priority: P2)

**Goal**: Check, preview, choose Merge or Import as new, apply all-or-nothing; no network.

**Independent Test**: spec.md User Story 5 "Independent Test", plus the round trip (SC-001).

### Tests for User Story 5

- [X] T053 [P] [US5] Add fixture files to `src-tauri/tests/fixtures/playlists/` and list them in its `README.md`:
  - `valid_two.streamshelf.json`;
  - `empty.streamshelf.json`;
  - `bom.streamshelf.json`;
  - `wrong_format.json`;
  - `version2.streamshelf.json`;
  - `bad_json.streamshelf.json`;
  - `wrong_types.streamshelf.json`;
  - `missing_fields.streamshelf.json`;
  - `bad_urls.streamshelf.json`: non-http, user name and password, too long, missing;
  - `duplicates.streamshelf.json`;
  - `long_text.streamshelf.json`: names over 100 and 200 characters, a description over 500, control characters;
  - `unknown_values.streamshelf.json`: unknown country, languages and genres, plus extra fields;
  - `too_many.streamshelf.json`: 501 playlists, generated by a test helper instead of committed if it is large.
- [X] T054 [P] [US5] Write unit tests in `src-tauri/src/portability/import.rs` over the T053 fixtures (contracts/playlist-file.md "Fields"):
  - each refused file gives its exact message and log reason, and a file over 10 MB is refused before it is read (a sparse temp file);
  - a BOM is accepted;
  - names, descriptions and texts are cleaned and cut, and counted as `trimmed`;
  - skip reasons are counted per playlist;
  - duplicates are counted, keeping the first;
  - unknown genres become `other`; unknown languages and countries are dropped; invalid logos are dropped;
  - times are kept when valid.
- [X] T055 [P] [US5] Write unit tests in `src-tauri/src/portability/import.rs` for matching:
  - `inSources` counts by data-model.md `PlaylistEntry.streamKey` against primary channels, with the file's `channelId` as the fallback;
  - a playlist matches by `Playlist.nameKey` ignoring case and surrounding spaces, and `alreadyThere` counts entries the matched playlist holds;
  - `limitProblem` is set when 500 playlists or 5,000 entries would be exceeded.
- [X] T056 [P] [US5] Write unit tests in `src-tauri/src/db/playlists.rs` for `apply_import`:
  - merge appends only missing streams, in file order, keeping existing positions;
  - new creates with "Name (2)", "Name (3)", … using `Playlist.nameKey`, cutting the base so it stays ≤ 100 characters;
  - file times become `Playlist.createdAt` and `Playlist.updatedAt` for new playlists;
  - imported entries fill every snapshot field;
  - an error midway (a forced failure) leaves the database unchanged (FR-030).
- [X] T057 [P] [US5] Write in `src-tauri/tests/portability.rs`:
  - `export_then_import_restores_name_order_and_details`: 500 channels, about half connected, with the playlist deleted before import (SC-001, phase acceptance);
  - `merge_appends_missing_in_file_order`;
  - `import_as_new_picks_a_free_name`;
  - `failed_apply_changes_nothing`;
  - `expired_or_unknown_token_is_refused`;
  - `import_makes_no_requests`: a `Net` whose policy fails the test on any request, and a check that the scan queue is untouched (SC-005);
  - `imported_entries_are_not_in_discover_or_scans`;
  - `preview_of_10_mb_file_is_fast` (< 3 s, SC-007);
  - `logs_have_no_names_addresses_or_folders` (FR-032);
  - `import_and_export_during_a_scan`: both complete while a scan is in progress, and neither waits for it (spec Edge Cases).
- [X] T058 [P] [US5] Write `src/features/playlists/ImportPreviewDialog.test.tsx` (contracts/ui.md "Import"):
  - the notice text;
  - per-playlist counts, and skipped reasons in a disclosure;
  - a matching playlist shows a radio group defaulting to Merge with the "Adds N" and "Creates “… (2)”" hints;
  - Import sends the choices;
  - Cancel calls `cancel_playlist_import`;
  - a limit problem replaces the Import button;
  - a refused file shows the `alertdialog` with OK;
  - after the result, the toast appears and a single imported playlist opens.

### Implementation for User Story 5

- [X] T059 [US5] Implement `src-tauri/src/portability/import.rs` (research.md R9):
  - `read_file(path)`: size check, BOM, `serde_json` into the T047 types with short error reasons;
  - `clean(doc)`: data-model.md `Playlist.name`, `Playlist.description`, `Playlist.createdAt`, `Playlist.updatedAt`, `PlaylistEntry.name`, `PlaylistEntry.streamUrl` (Phase 2 `validate_stream_url`, giving `PlaylistEntry.streamKey`), `PlaylistEntry.logoUrl`, `PlaylistEntry.countryCode`, `PlaylistEntry.languages`, `PlaylistEntry.genres`, `PlaylistEntry.sourceName` and `PlaylistEntry.channelId`;
  - `preview(conn, cleaned)`: counts, matches and limit problem.

  T054 and T055 pass.
- [X] T060 [US5] Implement `apply_import(conn, cleaned, choices)` in `src-tauri/src/db/playlists.rs`, in one transaction (research.md R9, R10). T056 passes.
- [X] T061 [US5] Add the preview slot to `src-tauri/src/state.rs`: one preview, a random 32-hex token, expiry after 30 minutes, replaced by a new preview, and dropped on apply or cancel. Implement `preview_playlist_import`, `apply_playlist_import` and `cancel_playlist_import` in `src-tauri/src/commands/portability.rs`:
  - the open dialog in Rust with the filter, under the dialog-busy guard;
  - the work in `spawn_blocking`;
  - the log lines from contracts/commands.md.

  Register them in `src-tauri/src/lib.rs`. T057 passes.
- [X] T062 [US5] Add the wrappers to `src/lib/tauri.ts`. Implement `src/features/playlists/ImportPreviewDialog.tsx` and enable Import playlists… in `src/features/playlists/PlaylistsPage.tsx`, with the refused-file `alertdialog`, the result toast, and opening a single imported playlist. T058 passes.

**Checkpoint**: All five stories work independently; phase acceptance (round trip) passes.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [ ] T063 [P] Add the **Playlists** section to `src/features/settings/SettingsPage.tsx` (contracts/ui.md "Settings": Import playlists… and Export all… reusing the US4/US5 flows) with a test in `SettingsPage.test.tsx`.
- [ ] T064 [P] Add `page_of_5000_entry_playlist_is_fast` (each 200-row page < 100 ms, and a move < 100 ms, release-like settings as in Phase 4's timing tests) to `src-tauri/tests/playlists.rs` (SC-003), and `export_of_20000_entries_is_fast` (< 3 s, plan.md Performance Goals) to `src-tauri/tests/portability.rs`.
- [ ] T065 [P] Accessibility and wording review (FR-031, SC-008). Check contrast of the new chips, warning line, drop line, toasts and preview notice against `src/styles/index.css` tokens. Confirm every icon has text and reduced motion is respected. Confirm no new text says "guaranteed", "broken" or "dead". Record the results in `specs/006-playlists-portability/validation.md`.
- [ ] T066 [P] Update `README.md` with a "Playlists" section covering making, reordering, export (JSON and M3U), import and preview, Not in your sources, and the privacy note about addresses in files. Add the schema v6 note.
- [ ] T067 [P] Update `docs/StreamShelf_Product_Specification.md` with Phase 6 notes under §13. Mark §15 items 4 (M3U export: included, export only), 5 (kept with a warning) and 6 (local) as decided, and add the Phase 7 follow-up "Recently Played sends stream keys to the webview" (research.md R2).
- [ ] T068 Run the full quality gate from `specs/006-playlists-portability/quickstart.md`: fmt, clippy, cargo test, prettier, `npm run check`, build, bindings clean, capabilities unchanged. Record the results in `specs/006-playlists-portability/validation.md`.
- [ ] T069 Create the manual scenario table M1–M9 in `specs/006-playlists-portability/validation.md` from quickstart.md, ready to be run with the user (results recorded during the run).

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: no dependencies.
- **Foundational (Phase 2)**: depends on Setup; blocks all stories.
- **US1 (Phase 3)**: depends on Foundational. This is the MVP.
- **US2, US3, US4 (Phases 4–6)**: each depends on US1 (playlists and entries exist); they don't depend on each other.
- **US5 (Phase 7)**: depends on US1 and on US4's file types (T047). It uses US3's states to show imported unconnected entries, but works without them.
- **Polish (Phase 8)**: after the stories it touches (T063 needs US4 and US5).

### Within Each Story

- Tests first; they must fail before the implementation.
- Repository code before state and commands; commands before wrappers; wrappers before UI.
- Shared files are edited in sequence: `db/playlists.rs`, `state.rs`, `commands/*.rs`, `lib.rs`, `tauri.ts`, `PlaylistPage.tsx`.

### Parallel Opportunities

- Phase 2: T004, T005 and T006 together; then T008, T009 and T010 together after T007.
- US1: tests T011–T016 together; T021 alongside T022.
- US4: tests T041–T046 together; T047, T048 and T050 together.
- US5: tests T053–T058 together.
- Once US1 is done, US2, US3 and US4 can proceed in parallel (they touch different parts of `PlaylistPage.tsx`, so merge carefully).
- Polish: T063–T067 together.

---

## Parallel Example: User Story 1

```text
Task: "T011 [US1] playlist unit tests in src-tauri/src/db/playlists.rs"
Task: "T013 [US1] integration tests in src-tauri/tests/playlists.rs"
Task: "T014 [US1] PlaylistsPage.test.tsx"
Task: "T015 [US1] PlaylistPage.test.tsx"
Task: "T016 [US1] AddToPlaylistMenu.test.tsx"
```

## Parallel Example: User Story 4

```text
Task: "T047 [US4] version 1 types in src-tauri/src/portability/file.rs"
Task: "T048 [US4] atomic write in src-tauri/src/portability/write.rs"
Task: "T050 [US4] M3U writer in src-tauri/src/portability/m3u_export.rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 1 Setup, then Phase 2 Foundational.
2. Phase 3 (US1): make playlists, add, play, remove, delete.
3. **Stop and validate**: the US1 independent test, and manual M1–M3.

### Incremental Delivery

1. US1 → review.
2. US2 (reorder) → review (M4).
3. US3 (source changes, unconnected entries) → review (M5, M8).
4. US4 (export) → review (M6).
5. US5 (import, round trip) → review (M7).
6. Polish, the gate, then the manual run (M1–M9) with the user.

One phase at a time, with a review after each (project workflow).

## Notes

- [P] tasks = different files, no dependencies on incomplete tasks.
- Commit only when asked; never commit `docs/samples/*.m3u` test playlists.
- Source files use LF line endings, no BOM.
- Never log stream addresses, file folders, playlist names or channel names.

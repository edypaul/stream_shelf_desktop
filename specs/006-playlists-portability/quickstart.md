# Quickstart & Validation: Playlists and Portability (006)

## Automated quality gate

Run these from the repo root. All must pass before the phase is reviewed:

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npx prettier --check src
npm run check          # lint + typecheck + vitest
npm run build
git status --short src/lib/bindings     # must be empty after cargo test
```

- **No internet**: automated tests use fixture files and in-memory databases only; none contacts
  the internet (constitution Principle IV).
- **Capabilities**: Tauri capabilities stay `core:default` and `log:default`; dialogs open from
  Rust (research.md R11).

| Requirement | Covered by |
|---|---|
| FR-001, FR-002, FR-003 (create, rename, describe, delete; names unique ignoring case) | `db/playlists.rs` unit tests; `tests/playlists.rs::delete_keeps_channels_history_and_other_playlists` |
| FR-005, FR-006 (add, no duplicates, several playlists) | `tests/playlists.rs::same_stream_once_per_playlist`, `two_sources_same_stream_is_one_entry`; Vitest `AddToPlaylistMenu.test.tsx` |
| FR-010 limits | `db/playlists.rs::the_501st_playlist_is_refused`, `the_5001st_entry_is_refused` |
| FR-011 reorder; announcements | `db/playlists.rs::positions_stay_dense` (property-style); Vitest `PlaylistPage.test.tsx` keys, menu moves, drag with pointer events, live region |
| FR-012, SC-004 (order survives scans, re-import, toggles, removal) | `tests/playlists.rs::order_survives_source_changes_and_scans` |
| FR-013–FR-017 (connection, Not in your sources, reconnection, warnings, snapshot refresh) | `tests/playlists.rs::entries_reconnect_when_a_source_lists_the_stream_again`, `snapshot_follows_the_channel` |
| FR-018, FR-019, FR-021, SC-009 (export contents, atomic write) | `portability/export.rs` unit tests; `portability/write.rs` tests (a missing folder, a read-only file or folder leaves nothing); `tests/portability.rs::export_has_no_settings_or_health`, `a_missing_playlist_or_folder_is_an_error` |
| FR-020 M3U | `portability/m3u_export.rs` tests; `tests/portability.rs::m3u_export_reimports_as_a_source_with_the_same_keys` |
| FR-022–FR-030, SC-006 (checks, preview, merge, new, skips, all-or-nothing) | `portability/import.rs` unit tests over `tests/fixtures/playlists/*.json` (valid, empty, huge, wrong format, version 2, bad JSON, wrong types, missing fields, bad URLs, credentials, duplicates, long text, control characters); `tests/portability.rs::merge_appends_missing_in_file_order`, `import_as_new_picks_a_free_name`, `failed_apply_changes_nothing` |
| SC-001 round trip (500 channels) | `tests/portability.rs::export_then_import_restores_name_order_and_details` |
| SC-005 no network | `tests/portability.rs::import_makes_no_requests` (a `Net` and scan probe that fail the test on any use) |
| R12 play an unconnected entry | `tests/playback.rs::unconnected_entry_plays_from_saved_address`, `unconnected_private_address_is_blocked` |
| FR-031, SC-008 (keyboard, names) | Vitest `PlaylistsPage.test.tsx`, `PlaylistPage.test.tsx`, `ImportPreviewDialog.test.tsx` |
| FR-032 logs | `tests/portability.rs::logs_have_no_names_addresses_or_folders` |
| v5 → v6 upgrade | `tests/migrations.rs::phase5_database_upgrades_to_v6` |
| SC-003, SC-007 timing | `tests/playlists.rs::page_of_5000_entry_playlist_is_fast` (< 100 ms per 200-row page in release-like settings), `tests/portability.rs::preview_of_10_mb_file_is_fast` (< 3 s), `export_of_20000_entries_is_fast` (< 3 s) |

Drag feel, screen-reader announcements and the system dialogs are manual only (M1–M9 below).

## Test material

- A source with known channels: the Phase 2 fixtures or any M3U file with 20+ channels.
- A second M3U file that lists some of the same streams (for the "listed by two sources" case).
- For M7: the playlist file exported in M5, and a copy of it edited in a text editor (change
  `"version": 1` to `2`; another copy with a broken bracket).

## Manual scenarios

Run with `npm run tauri dev` on Windows 10 or 11. Record results in `validation.md`.

| # | Scenario | Steps | Expected | Covers |
|---|---|---|---|---|
| M1 | Upgrade | Start on the Phase 5 database (back up `%APPDATA%\dev.streamshelf.desktop` first) | Opens normally; About shows "6 (supports up to 6)"; sources, channels, history and settings kept | Migration |
| M2 | Create and add | Create "Morning News"; from Discover add 5 channels through details, 1 of them also to a second playlist; add one channel from the player | Each add confirmed; menu checks shown; both playlists list the right channels in order; counts and "Updated" times change | Story 1, SC-002 |
| M3 | Play and remove | In a playlist, play an entry, close; remove an entry, Undo, remove again | Player opens and closing returns focus to the entry; Undo restores the place; focus moves to the next row | FR-007, FR-008 |
| M4 | Reorder | Drag the last entry to the top; move another with Alt+Down twice; restart the app; run a full check (Check now, or the scan that starts with the app) | Order as left after restart and after the scan; Narrator says "Moved to N of M" | Story 2, SC-004, SC-008 |
| M5 | Sources change | Turn off the source of 2 entries; turn it on; remove the source; re-add the same file | Off: "Not in your sources" in place; on: reconnected with health; removed: still listed with saved names; re-added: reconnected | Story 3 |
| M6 | Export | Export one playlist; Export all; Export as M3U; open the files in a text editor; add the M3U file as a source | Files as in contracts/playlist-file.md; no health or settings; the M3U source lists the same channels and the playlist's entries stay connected | Story 4 |
| M7 | Import | Delete the playlist exported in M6; import its file; import it again (Merge, then Import as new); try the version-2 and broken copies | Restored with the same name, description, order and details; merge adds nothing; new is "(2)"; refused files explain why and change nothing; no network activity in the log | Story 5, SC-001, SC-005, SC-006 |
| M8 | Unconnected entry | Import a file with a channel no source lists; open its panel; play it | "Not in your sources" with saved details and initials; plays on request (or fails with the Phase 5 message); no Check again | R12 |
| M9 | Keyboard and Narrator | Do M2–M4 and M7 with the keyboard only and Narrator on; read the log | Every control named; menus and dialogs announced; moves announced; log has no names, addresses or folders | FR-031, FR-032 |

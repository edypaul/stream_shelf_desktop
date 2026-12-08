# Quickstart: Release Hardening (007)

How to check this feature end to end. Details are in [contracts/](contracts/) and
[data-model.md](data-model.md).

## Automated quality gate

Run from the repository root. Run `cargo test` on its own, not in parallel with another build.

```powershell
cd src-tauri; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test; cd ..
npx prettier --check src
npm run lint; npm run typecheck; npm test; npm run build
git status --short src/lib/bindings   # regenerated bindings committed
```

Capabilities must still be only `core:default` and `log:default`.

SC-008 (stable gate) is checked by running the full `cargo test` 3 times and the `discover`
test binary 10 times with no failure.

| Requirement | Covered by |
|---|---|
| FR-007, FR-008 backup before upgrade, keep 3, failure stops the upgrade | `db/backup.rs` unit tests; `tests/migrations.rs::upgrade_makes_a_checked_backup_first`, `failed_backup_leaves_data_unchanged`, `only_three_backups_are_kept` |
| FR-009, FR-010 recovery | `tests/recovery.rs::restore_latest_moves_damaged_aside`, `skips_a_damaged_backup`, `start_empty_keeps_the_damaged_file`, `too_new_is_not_changed`; Vitest `RecoveryScreen.test.tsx` |
| FR-011, SC-007 network loss and sleep mid-scan | `tests/scan_lifecycle.rs::network_loss_mid_scan_ends_offline_without_failures`, `brief_failures_mid_scan_are_kept`, `a_suspended_check_is_dropped`, `no_channel_left_checking` |
| FR-013, FR-014, SC-004 report contents and redaction | `diagnostics/redact.rs` and `diagnostics/report.rs` unit tests; `tests/diagnostics.rs::report_has_no_names_addresses_or_folders`, `counts_match`, `report_in_error_state` |
| FR-016 log size | `lib.rs` constants (4 kept × 1 MB + active) |
| FR-017, FR-018 shortcuts | Vitest `shortcuts.test.ts` (every handled key is listed; single keys ignored in text fields), `ShortcutsDialog.test.tsx`, `AppShell.test.tsx` Ctrl+1…9 |
| FR-023 unreachable | `playback/detect.rs` unit tests; `tests/playback.rs::unknown_host_is_unreachable`; Vitest player failure message |
| FR-024 opaque Recently Played IDs | `db/history.rs` unit tests; `tests/playback.rs::recent_entries_carry_no_stream_keys`; Vitest `RecentPage.test.tsx` |
| FR-025, SC-008 timing tests | `tests/discover.rs` median-of-5 tests (R14) |
| FR-026–FR-028 Help and attribution | Vitest `HelpPage.test.tsx` (sections and anchors), `SourceRow` attribution and Terms button |
| FR-012 ranges shown | Vitest `SettingsPage.test.tsx` |

High contrast, text size, the installer, sleep and SmartScreen are manual only (below).

## Manual scenarios

Build the installer with `npm run tauri build`. Back up `%APPDATA%\dev.streamshelf.desktop`
first.

| ID | Scenario | Steps | Expected | Covers |
|---|---|---|---|---|
| M1 | Fresh install | On a standard (non-admin) Windows account with no StreamShelf data, run the installer; then run it again while the app is open; start the app a second time from the Start menu | No elevation prompt; Start menu entry; the app opens empty; the second run asks to close StreamShelf; a second start brings the open window to the front; SmartScreen behaviour and checksum as in the release notes; log shows no network before the first-run notice | FR-001, FR-004, FR-006, SC-001, P5, P6 |
| M2 | Upgrade and downgrade | With data (sources, playlists, history), install a build with a higher version over it; then try the older installer | Everything kept, order included; the older installer says a newer version is installed and offers only "Uninstall before installing"; if continued, data is kept | FR-002, SC-002 |
| M3 | Uninstall | Uninstall leaving the option unticked, reinstall, check data; uninstall with "Delete the application data" ticked | Data kept, then gone (data, backups, logs, logo cache) | FR-003 |
| M4 | Backup before upgrade | Put a v5 database (the Phase 6 backup) in the data folder and start | A `backups\streamshelf-v5-….db` appears before the upgrade; the app opens on v6 | FR-007 |
| M5 | Damaged and newer data | (a) Replace `streamshelf.db` with a damaged copy and start: try Restore, then repeat and try Start with empty data. (b) Set a copy's user version to 99 and start | (a) Recovery screen; restore brings back the data; start empty opens empty; the damaged file is kept under a dated name each time. (b) "needs a newer version", Open folder and Quit only, file unchanged | FR-009, FR-010, SC-003 |
| M6 | Sleep during a scan and playback | Start Check now, put the PC to sleep for 10 minutes, wake it; then play a channel, sleep for 2 minutes, wake it | No channel marked not working because of the sleep; none stuck in "checking"; the scan ends offline or continues; the player reconnects or shows its usual error, never a frozen picture with no message | FR-011, SC-007 |
| M7 | Diagnostics | Save a diagnostics report; open it; Open log folder | All sections present; no names, addresses or folders; the log folder opens | FR-013–FR-015, SC-004 |
| M8 | Keyboard | Press F1, use Ctrl+1…9, Ctrl+F, ? in and out of a text field; do a main task without the mouse | Shortcuts listed and working; focus visible everywhere; ? types in text fields | FR-017–FR-019, SC-005 |
| M9 | High contrast and text size | Turn on a contrast theme (Windows 11: Night sky, then Desert; Windows 10: Ease of Access → High contrast, High Contrast Black, then High Contrast White) and walk every screen; set Text size (Windows 11: Accessibility → Text size; Windows 10: Ease of Access → Display → Make text bigger) to 150% and 200% and walk every screen at 1280×800 and at the 1024×640 minimum | Everything visible and readable, with no cut-off text or sideways scrolling | FR-020–FR-022, SC-006 |
| M10 | Messages, Help, attribution | Play a stream on an unknown host; open Help with the network off; open a source's Terms | "couldn't be reached"; every Help section readable offline; terms open in the browser; legal text and attribution reachable in 2 actions | FR-023, FR-026–FR-028, SC-009 |

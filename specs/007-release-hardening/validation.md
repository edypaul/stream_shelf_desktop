# Validation: Release Hardening (007)

Results of the checks in [quickstart.md](quickstart.md). Completed in T053.

## Installer build (T010)

| Item | Result |
|---|---|
| Command | `npm run tauri build` (clean `target`) |
| Output | `src-tauri\target\release\bundle\nsis\StreamShelf_0.1.0_x64-setup.exe` |
| Size | 4.04 MiB (4,235,657 bytes) |
| Build time | 13 min 54 s in total (Rust release build 13 min 21 s) |
| Checksum file | `StreamShelf_0.1.0_x64-setup.exe.sha256`, made with the steps in `docs/RELEASE.md` |
| Network during the build | Tauri downloaded NSIS 3.13 and `nsis_tauri_utils` 0.6.1 once (hash-checked); cached afterwards |

## Release installer 1.0.0 (2026-12-08)

| Item | Result |
|---|---|
| Built from | Commit 18ebfa1, after the gate in (b); `npm run tauri build` (incremental, 6 min 13 s) |
| Output | `StreamShelf_1.0.0_x64-setup.exe`, 4.11 MiB (4,314,210 bytes) |
| SHA-256 | `3e3fea3779a41361d9474e0539009c46fed17b67fb4ac66be26173e1368beb8f`, in `StreamShelf_1.0.0_x64-setup.exe.sha256` (docs/RELEASE.md step 4), checked again after writing |
| M2 upgrade, first try | 1.0.0 installed over the previous version opened with no data. Which version was installed before, and whether its data folder was already empty, couldn't be found out afterwards: the logs were removed with the data in M3. Not counted as a result |
| M2 upgrade, controlled | A 0.9.0 installer built from the same code (version changed only for the build, not committed). 0.9.0 installed, the user's data copied in and shown, then 1.0.0 installed over it: About showed 1.0.0 and all the data was kept. **Pass** |
| M3 on 1.0.0 | Uninstall keeping data: data kept and shown after reinstalling. Uninstall with "Delete the application data" ticked: the data was removed, and a new install opened empty. **Pass** |

## (a) Accessibility audit (FR-022)

Done on 2026-12-08 by reading every screen and dialog against the checks below, with the
results of the automated tests (Testing Library queries by role and name, `eslint-plugin-jsx-a11y`
on all components) and of manual runs M8 (keyboard) and M9 (contrast themes, text size). No
automated contrast scanner (axe) is part of the project.

| Check | Result |
|---|---|
| Contrast of new elements | Theme tokens on the page background / surface / raised surface (from `src/styles/index.css`): text 17.58 / 16.13 / 14.30, muted text 7.66 on surface (source attribution, Help advice text), danger 8.61, focus ring 19.66. **Fixed in the audit**: Help's in-page links used the accent red (4.98:1 on the page, but the theme keeps that colour for large text and icons); they now use the app's link style, text colour with an underline. Filled buttons keep white on `accent-button` (5.09:1) |
| Names | Every new control has a name that contains its visible text: "Terms for <source> (<host>)", "Show as a dialog", the Help contents links (one per section), "Save diagnostics report…", "Open log folder", the recovery actions, the shortcuts dialog ("Keyboard shortcuts"). Checked by the Vitest role/name queries for each |
| Headings and landmarks | Each page has one `h1`; Help has an `h2` per section (Vitest checks all ten, in order) and a "Contents" navigation landmark; the shortcuts dialog has one table per area with column headers Keys and Action |
| Focus order and visibility | Follows reading order on every screen (M8). `:focus-visible` draws a 2 px white ring (19.66:1); in contrast themes it uses `Highlight` (M9). Ctrl+1…9 move focus to the page's `h1`; Help's contents links move focus to the section heading without leaving the page (Vitest); dialogs return focus where it was on Esc (Vitest, M8) |
| Announcements | Navigation by shortcut announces the page title like a click (M8); toasts use the existing live regions: polite for information (diagnostics saved, undo) and assertive for errors (the terms page or a folder couldn't be opened); the recovery screen reports progress in a status line and errors as an alert; reorder announcements unchanged from 006 |
| Reduced motion | Every animation or transition is behind `motion-safe:` or the player's reduced-motion check, and `prefers-reduced-motion: reduce` turns the rest off globally. Help scrolls to a section without smooth scrolling. The new elements add no animation |
| Text size up to 200% | M9: at 200% the icon rail and the scan strip appear, with no cut-off text or sideways scrolling at 1280×800 or 1024×640. **Fixed in the audit**: the checksum command in Help → About this version was in a block that scrolled sideways, which a keyboard couldn't reach; it now wraps |
| Forced colours walk-through | M9, High Contrast Black and High Contrast White on Windows 10: every screen, a dialog, a menu and the player were readable, with borders on controls, the health labels keeping their text, and the focus ring in `Highlight`. The Help page and the source rows' Terms button and attribution were added after M9; they use only text, borders and standard buttons, which the system colours, and were seen in M10 in the normal theme |

## (b) Quality gate (2026-12-08, version 1.0.0)

| Check | Result |
|---|---|
| `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` | Clean |
| Full `cargo test`, 3 runs (SC-008) | 619 passed each time, no failures (659 s with a fresh build, then 122 s and 110 s) |
| `cargo test --test discover`, 10 runs (SC-008) | 30 passed each time; the timings use the median of 5 runs after a warm-up, 150 ms release / 300 ms debug (research.md R14) |
| Leftover temp folders after the runs | 0 |
| `npx prettier --check src`, `npm run lint`, `npm run typecheck` | Clean |
| `npm test` (Vitest) | 32 files, 295 tests passed |
| `npm run build` | Built |
| Bindings | `git status --short src/lib/bindings` clean after the runs |
| Capabilities | Unchanged: `core:default` and `log:default` only |
| Line endings | LF only in every changed file |
| Backup time (plan.md target < 5 s for 100 MB) | The M4 database (v5, 49.6 MB, 10,088 channels): `VACUUM INTO` plus the read-only `quick_check`, the steps `db/backup.rs` takes, took 0.27–0.28 s in 3 runs, giving a 16.4 MB backup. In the app, the log line came about 1 s after the time in the backup's name (both in whole seconds) |
| Log folder size (SC-010) | 680 KB after the manual runs, within the about 5 MB cap (1 MB active file plus 4 older ones) |

## (c) Manual scenarios

| ID | Result | Notes |
|---|---|---|
| M1 | Pass | No elevation prompt; Start menu entry; the app opened empty with the first-run notice; a second installer run asked to close StreamShelf; a second start brought the open window to the front. The checksum comparison was redone with a full path (see below) |
| M2 | Pass (after a decision) | 0.1.1 installed over 0.1.0 with no prompt; About showed 0.1.1; sources, channels, playlists (order included), Recently Played, favorites and settings kept. The 0.1.0 installer did not refuse: it uninstalled 0.1.1 and installed 0.1.0, keeping the data. Tauri's `allowDowngrades: false` only warns in the graphical installer ("A newer version … is already installed", with "Do not uninstall" disabled) and stops only silent, passive and update installs. Decision (2026-12-07): accept the warning; P3, quickstart M2, research R1 and docs/RELEASE.md updated. FR-002 already allows "refused or warned about" |
| M3 | Pass | Uninstall with the option unticked kept `%APPDATA%\dev.streamshelf.desktop`; reinstalling showed all data. Uninstall with "Delete the application data" ticked removed `%APPDATA%\dev.streamshelf.desktop` and `%LOCALAPPDATA%\dev.streamshelf.desktop`; data restored from a copy afterwards |
| M4 | Pass | The Phase 6 backup (v5, 9 sources, 10,088 channels) opened in the dev build: the log shows `backup written before upgrade: streamshelf-v5-20261207-144618.db` before `data store ready (schema v6)`. The backup is v5, passes `quick_check`, holds the same sources and channels (16 MB after `VACUUM INTO` against 49 MB), and its read-only check left no `-wal`/`-shm`. The app showed the data on v6 |
| M5 | Pass (after a fix) | (a) Damaged store (SQLite header + junk): recovery screen with Restore ("From …"), Start with empty data, Open the data folder, Quit. **Found**: Open the data folder ran `ShellExecuteW` on the main thread (a sync command) and logged nothing; fixed by running it on a blocking worker (`open_folder_off_main`), after which the folder opened, the window stayed normal and the log said `data folder opened`. Restore: `restore_latest backup=v5`, restart, the v5 copy was backed up again and upgraded to v6, sources and channels back. Start with empty data: restart with an empty store and the first-run notice. Each damaged file was kept under `streamshelf.damaged-<time>.db` with an unchanged SHA-256 (3 kept). The Cancel step of the confirmation was not reported. In `tauri dev` the restarted window is black because the dev runner exits and stops Vite; the check was redone with Vite running on its own (the installed app embeds its page). (b) user_version 99: "newer version" message with only Open the data folder and Quit; Quit closed the app; the file kept its SHA-256, no `-wal`/`-shm`, no backup |
| M6 | Pass (after fixes) | Run on the release build (`npm run tauri build -- --no-bundle`); a first run in `tauri dev` was not valid for playback because Vite's reload client reloaded the page after the wake. (a) Check now over 10,073 channels, sleep for 10 minutes, wake: no channel was marked not working because of the sleep and none stayed in "checking"; the scan continued. **Found** in the first run: one wake started 8 probes (one per check that spanned the sleep), and with many dead hosts a probe ran after every 20 network failures. Fixed: a suspended check starts a probe only if none ran in the last 30 s or one is already queued, and after a probe that finds the connection working the streak window doubles (up to 16×) and resets on a success. Retest log: one `a check spanned a suspend` line, `3 of 3 recently working channel(s) answered`, then probes after 20, 40, 80 and 160 dead hosts. (b) Playing Apple HLS example, sleep 2 minutes, wake: the player was still open and playing again by itself. **Found** in the first run: quitting during a scan logged ERRORs (`storing check results failed`, `recording the scan failed`) and recorded the scan as failed. Fixed: closing waits up to 5 s for the stopped scan before closing the store, and a write refused because the store has closed logs at info. Retest: `playback stopped secs=246`, `scan ended (outcome=stopped)`, `data store closed`, no ERROR or WARN lines. A Recently Played entry played only in the M5 test data showed "No longer available", as FR-021 of 005 requires |
| M7 | Pass | Dev build with the real data (10 sources, about 10,000 channels). Save diagnostics report… offered `StreamShelf diagnostics <date>.txt` in Documents; the toast appeared; the file had all five sections and no channel, playlist or source names, stream addresses or folders. A cancelled save showed nothing. Open log folder opened the folder holding `StreamShelf.log`. The log shows `diagnostics report saved lines=200` (no file name) and `log folder opened`. Decided while building T030: Windows paths keep only `*.<ext>` (or `[folder]`), not the last component, since that is often a source or playlist name. Found while testing: two test `Env` structs dropped their temp folder before the store closed, so Windows kept about 4,900 folders (12 GB) in %TEMP%; the field order is fixed and the leftovers were deleted |
| M8 | Pass | Dev build, real data. F1 opened Keyboard shortcuts and Esc returned focus; Ctrl+1…9 opened each page with its heading focused; Ctrl+F from Settings opened Discover with the search focused, and ? there typed a "?"; a main task was done without the mouse with focus visible throughout |
| M9 | Pass | Windows 10 (19045): Ease of Access → High contrast, High Contrast Black and High Contrast White, every screen plus a dialog, a menu and the player: everything visible. Ease of Access → Display → Make text bigger at 150% and 200%: the app followed each change on focus (log `text size 150%`, `text size 200%`, `text size 100%` after resetting); at 200% the icon rail and the checks strip showed, with no cut-off text or sideways scrolling at 1280×800 or 1024×640. The Windows 11 names in quickstart (Night sky, Desert, Accessibility → Text size) were joined by the Windows 10 ones. Found while testing: two more tests left temp folders (a deliberately leaked connection in `migrations`, a scan outliving its test in `scan_lifecycle`); both fixed, and a full run now leaves none |
| M10 (step 1, US5) | Pass | A one-channel source on `no-such-host.invalid`: playing it showed "The stream couldn't be reached." with the hint "Check the address in the source, or your internet connection." and Try again, Check again, Close. It is not added to Recently Played, as intended: a play is recorded at the first frame (005 research). The `re_` IDs in Recently Played are covered by `recent_entries_carry_no_stream_keys` and the history unit tests. Help and Terms steps follow in US6 |
| M10 (US6) | Pass | Help opened with Ctrl+9 with the network off: every section readable, and each contents link moved to its section without leaving the page. Legal and usage reached in 2 actions (Ctrl+9, then its contents link). Terms: one source given a test credit and an `https://example.org/terms` page directly in the database (the app has no way to set one, as no catalog ships): its row showed the credit and a Terms button named "Terms for catalog_reference (example.org)", which opened the page in the browser; every other source showed "Added by you" and no Terms button |

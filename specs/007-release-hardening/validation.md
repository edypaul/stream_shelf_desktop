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

## Manual scenarios

| ID | Result | Notes |
|---|---|---|
| M1 | Pass | No elevation prompt; Start menu entry; the app opened empty with the first-run notice; a second installer run asked to close StreamShelf; a second start brought the open window to the front. The checksum comparison was redone with a full path (see below) |
| M2 | Pass (after a decision) | 0.1.1 installed over 0.1.0 with no prompt; About showed 0.1.1; sources, channels, playlists (order included), Recently Played, favorites and settings kept. The 0.1.0 installer did not refuse: it uninstalled 0.1.1 and installed 0.1.0, keeping the data. Tauri's `allowDowngrades: false` only warns in the graphical installer ("A newer version … is already installed", with "Do not uninstall" disabled) and stops only silent, passive and update installs. Decision (2026-12-07): accept the warning; P3, quickstart M2, research R1 and docs/RELEASE.md updated. FR-002 already allows "refused or warned about" |
| M3 | Pass | Uninstall with the option unticked kept `%APPDATA%\dev.streamshelf.desktop`; reinstalling showed all data. Uninstall with "Delete the application data" ticked removed `%APPDATA%\dev.streamshelf.desktop` and `%LOCALAPPDATA%\dev.streamshelf.desktop`; data restored from a copy afterwards |
| M4 | Pass | The Phase 6 backup (v5, 9 sources, 10,088 channels) opened in the dev build: the log shows `backup written before upgrade: streamshelf-v5-20261207-144618.db` before `data store ready (schema v6)`. The backup is v5, passes `quick_check`, holds the same sources and channels (16 MB after `VACUUM INTO` against 49 MB), and its read-only check left no `-wal`/`-shm`. The app showed the data on v6 |
| M5 | Pass (after a fix) | (a) Damaged store (SQLite header + junk): recovery screen with Restore ("From …"), Start with empty data, Open the data folder, Quit. **Found**: Open the data folder ran `ShellExecuteW` on the main thread (a sync command) and logged nothing; fixed by running it on a blocking worker (`open_folder_off_main`), after which the folder opened, the window stayed normal and the log said `data folder opened`. Restore: `restore_latest backup=v5`, restart, the v5 copy was backed up again and upgraded to v6, sources and channels back. Start with empty data: restart with an empty store and the first-run notice. Each damaged file was kept under `streamshelf.damaged-<time>.db` with an unchanged SHA-256 (3 kept). The Cancel step of the confirmation was not reported. In `tauri dev` the restarted window is black because the dev runner exits and stops Vite; the check was redone with Vite running on its own (the installed app embeds its page). (b) user_version 99: "newer version" message with only Open the data folder and Quit; Quit closed the app; the file kept its SHA-256, no `-wal`/`-shm`, no backup |
| M6 | Pass (after fixes) | Run on the release build (`npm run tauri build -- --no-bundle`); a first run in `tauri dev` was not valid for playback because Vite's reload client reloaded the page after the wake. (a) Check now over 10,073 channels, sleep for 10 minutes, wake: no channel was marked not working because of the sleep and none stayed in "checking"; the scan continued. **Found** in the first run: one wake started 8 probes (one per check that spanned the sleep), and with many dead hosts a probe ran after every 20 network failures. Fixed: a suspended check starts a probe only if none ran in the last 30 s or one is already queued, and after a probe that finds the connection working the streak window doubles (up to 16×) and resets on a success. Retest log: one `a check spanned a suspend` line, `3 of 3 recently working channel(s) answered`, then probes after 20, 40, 80 and 160 dead hosts. (b) Playing Apple HLS example, sleep 2 minutes, wake: the player was still open and playing again by itself. **Found** in the first run: quitting during a scan logged ERRORs (`storing check results failed`, `recording the scan failed`) and recorded the scan as failed. Fixed: closing waits up to 5 s for the stopped scan before closing the store, and a write refused because the store has closed logs at info. Retest: `playback stopped secs=246`, `scan ended (outcome=stopped)`, `data store closed`, no ERROR or WARN lines. A Recently Played entry played only in the M5 test data showed "No longer available", as FR-021 of 005 requires |

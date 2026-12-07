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

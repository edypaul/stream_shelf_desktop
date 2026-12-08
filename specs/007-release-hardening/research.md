# Research: Release Hardening (007)

Decisions for [plan.md](plan.md). Each one names the spec requirement it serves.

## What already exists

Several Phase 7 items were delivered by earlier phases. This feature keeps them and builds on them:

| Item | Where | Status |
|---|---|---|
| One running copy; a second launch focuses the window (FR-006) | `lib.rs`, `tauri-plugin-single-instance` | Done in Phase 1; kept |
| Log rotation | `lib.rs`: 1 MB files, 5 kept beside the active one (about 6 MB) | Tightened to 4 kept (R8) |
| Scan-setting bounds (FR-012) | `models/settings.rs`: concurrent checks 1–32, timeout 2–60 s, freshness 1–168 h | Kept; ranges shown in the UI (R17) |
| Newer or damaged data refused without writing | `db/mod.rs` open order: header, version, `quick_check`, then writes | Kept; recovery added (R5) |
| Network errors in checks are temporary failures | `validation/classify.rs`: DNS, connect, timeout → `Temporary` | Kept; mid-scan guard added (R6) |
| Offline guard for the first 20 results of a scan | `scan/writer.rs`, `scan/run.rs` (`ScanOutcome::Offline`) | Extended to the whole scan (R6) |
| Visible focus outline, reduced motion | `src/styles/index.css` | Kept; audited (R10) |
| Channel logo cache (Phase 7 "Logo caching") | Phase 4, opt-in, 100 MB | Done; nothing to add |

## R1 — Installer

- **Decision**: build only the Tauri **NSIS** installer (`bundle.targets: ["nsis"]`) in its
  default **current-user** mode (`installMode: "currentUser"`), with `allowDowngrades: false`.
  WebView2 uses the default download bootstrapper. The identifier stays
  `dev.streamshelf.desktop`.
- **Rationale**:
  - Current-user installs go under `%LOCALAPPDATA%\Programs` and the `HKCU` registry, with no
    elevation (FR-001, SC-001). Installing over an older version replaces the program files and
    never touches `%APPDATA%\dev.streamshelf.desktop`, so data survives (FR-002).
  - Tauri's NSIS uninstaller has a **"Delete the application data"** checkbox, unticked by
    default, that removes `%APPDATA%\<identifier>` (data and backups) and
    `%LOCALAPPDATA%\<identifier>` (logs and the logo cache). That is FR-003 without a custom
    script. The spec's wording "Also remove my StreamShelf data" describes the option; the label
    is the installer's own.
  - Tauri's NSIS template detects a running copy and asks the user to close it (edge case).
  - `allowDowngrades: false` makes the graphical installer warn that a newer version is
    installed and offer only "Uninstall before installing"; "Do not uninstall" is disabled.
    Silent, passive and update installs stop outright. Checked in M2 (2026-12-07): a strict
    refusal in the graphical installer would need a forked NSIS template, and it is not needed
    to protect data. The uninstall keeps the data folder, and an older app refuses data that is
    too new for it without changing it. FR-002 allows "refused or warned about".
    (FR-002).
  - Changing the identifier would orphan existing data folders; keeping it costs nothing.
- **Alternatives considered**: MSI (WiX) installs per machine and needs administrator rights;
  MSIX needs a trusted signature to install at all.

## R2 — Signing

- **Decision**: the first release is **unsigned**. Each release publishes the installer with a
  SHA-256 checksum file. The release notes and the Help explain the SmartScreen "Windows protected
  your PC" screen (More info → Run anyway) and how to compare the checksum with
  `Get-FileHash`. Signing later goes through `bundle.windows.signCommand` (for example a cloud
  signing service) with no code change (FR-004).
- **Rationale**: no certificate exists yet. A checksum gives users a way to check the download.
- **Alternatives considered**: a self-signed certificate (warns just the same and teaches users to
  trust unknown publishers); waiting for a certificate before any release.

## R3 — Updates

- **Decision**: no in-app update check in the first release (spec Clarification, FR-005). About
  shows the version; the README and Help say where new installers are published.
- **Rationale**: there is no published release location yet, and the constitution allows no
  network traffic without the user's action.
- **Later**: a "Check for updates" button that reads a release feed only when pressed.

## R4 — Backup before a data upgrade

- **Decision**: in `db::open_verified`, after the version and integrity checks pass and only when
  migrations are pending on an existing store (version ≥ 1), write a backup with SQLite
  `VACUUM INTO` to `<data dir>/backups/streamshelf-v<from>-<yyyyMMdd-HHmmss>.db`. Then open the
  backup read-only and run `quick_check` on it. If either step fails, the upgrade does not run and
  the store reports a new error code, **`backup_failed`**, whose message asks for free disk space.
  After a successful upgrade, only the 3 newest backups are kept (FR-007, FR-008).
- **Rationale**: `VACUUM INTO` writes a consistent, compact copy even in WAL mode, with no extra
  rusqlite feature. A plain file copy can miss pages that are still in the `-wal` file. The code
  lives in a new Tauri-free `db/backup.rs`, tested with `open_verified_with` and an extra
  migration, as the existing upgrade tests do.
- **Alternatives considered**: the SQLite online backup API (needs the rusqlite `backup` feature,
  no benefit here); backing up on every start (wasteful, and it would push out the useful
  pre-upgrade copies).

## R5 — Recovery from damaged or newer data

- **Decision**: when the store fails to open, `AppStatus.dataStore` carries a `recovery` block:
  which actions apply and the newest backup's time. Three commands work without a database:
  - `recover_data_store("restore_latest" | "start_empty")`. It moves `streamshelf.db` and its
    `-wal` and `-shm` files aside as `streamshelf.damaged-<yyyyMMdd-HHmmss>.db*`. For restore, it
    copies the newest backup that passes `quick_check` (older ones are tried if the newest is
    damaged). Then it **restarts the app**.
  - `open_data_folder`.
  - `quit_app`.

  Actions by error code:

  | Code | Actions |
  |---|---|
  | `data_store_corrupt` | Restore (when a readable backup exists), Start empty, Open folder |
  | `data_store_too_new` | Open folder, Quit; nothing is changed (FR-010) |
  | `migration_failed`, `backup_failed` | Open folder, Quit (the data is unchanged; the message explains) |
  | `data_dir_unwritable` | Quit |
- **Rationale**:
  - Restarting after a file move is far simpler and safer than rebuilding `AppState` in place.
  - Moving aside instead of deleting keeps the damaged file for help (FR-009).
  - The file work is Tauri-free (`db/recovery.rs`) and integration-tested with temp folders;
    the commands only call it and then `restart()`.
- **Alternatives considered**: repairing with `.recover` (not in the bundled library and can
  bring back damaged rows silently); deleting the damaged file (loses evidence and the user's
  last chance).

## R6 — Scans across sleep and network loss

- **Decision**: extend the existing offline guard from "the first 20 results" to the **whole
  scan**.
  - **Streak**: when 20 results in a row are network failures (`dns_failed`,
    `connection_failed`, `timeout`) on 3 or more hosts, the writer holds them instead of
    committing, and runs the existing online probe (recently working channels).
    - Offline: the held results are dropped, their channels keep their stored health, and the scan
      ends with outcome `offline` and the existing notice.
    - Online: the held results are committed and the scan goes on. The window then doubles
      (up to 16×, so 320 results) and goes back to 20 after a success, so a catalog full of
      dead hosts doesn't probe every 20 results (found in M6).
  - **Sleep**: each check records its wall-clock start. If a check took more than its timeout
    plus 30 s by the wall clock, the machine was suspended. That result is dropped (the channel
    stays due) and the online probe runs, as above. One wake suspends every running check, so
    a probe starts only if none ran in the last 30 s and none is already queued (found in M6).
  - **Closing**: closing the app waits up to 5 s for a stopped scan to record itself before the
    data store closes, so the scan ends as `stopped` and not as a failed write (found in M6).
  - "Checking" markers are already replaced by stored health whenever a scan stops; the same path
    runs on every new end (FR-011, SC-007).
- **Rationale**:
  - The classification already makes network failures temporary; the gap is that a sleep or
    a network drop mid-scan still writes a long run of them.
  - Holding and probing reuses tested code paths and needs no new outcome.
  - The wall clock (system time) advances during sleep, so it detects suspension whatever the
    monotonic clock does.
- **Alternatives considered**: listening for Windows power events (needs a window-message hook,
  and misses network drops); pausing instead of ending (more states for the UI to explain; a new
  scan is one click away).

## R7 — Diagnostics report

- **Decision**: a Tauri-free `diagnostics/` module builds a plain UTF-8 text report
  ([contracts/diagnostics-report.md](contracts/diagnostics-report.md)) from:
  - **Versions**: app, data and supported data versions.
  - **Windows**: product name, display version and build. These are read from
    `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion` with the `windows-registry` crate, or
    "Windows (version unknown)" when the read fails.
  - **Counts**: from SQL.
  - **Scans**: the last 5 scan rows.
  - **Settings**: the scan and playback settings.
  - **Log**: the last 200 log lines across the log files, newest file last.

  The save dialog opens from Rust, as for exports. The default name is
  `StreamShelf diagnostics <yyyy-MM-dd>.txt`. The file is written atomically with
  `portability::write`. The log records only `diagnostics report saved`, without the file name,
  which the user may have typed.
- **Redaction** (`diagnostics/redact.rs`), applied to every log line included (FR-014):
  - `scheme://…` up to whitespace becomes the host only;
  - Windows paths (`X:\…`, `\\server\…`) become `*.<ext>`, or `[folder]` with no extension
    (decided while building T030: the last component is often a source or playlist name);
  - `file=<name>.<ext>` becomes `file=*.<ext>`, because export names default to playlist names;
  - quoted text (`"…"`, `'…'`, `“…”`) becomes `"…"`;
  - lines over 500 characters are cut.

  A unit test builds a report from a library seeded with known names, addresses and folders, and
  asserts none appear (SC-004).
- **Rationale**: plain text that the user can read before sending, and nothing leaves the
  computer (FR-031). Logs already avoid names and addresses; the redaction also cleans lines from
  older versions and anything missed.
- **Alternatives considered**: a ZIP of the raw logs (hard to read, and risks old lines); the
  `os_info` crate (also fine; `windows-registry` is Microsoft's own small crate and is also used
  for R9).

## R8 — Logs and the log folder

- **Decision**: rotation keeps **4** full files beside the 1 MB active one, so about 5 MB in
  total (FR-016, SC-010). **Open log folder** opens the app log folder from Rust with the
  `tauri-plugin-opener` Rust API (`open_path`). No opener permission is granted to the webview.
  The same API opens a source's terms page (R16) and the data folder (R5).
- **Rationale**: the plugin is Tauri's own way to hand a path or URL to the shell. Called from
  Rust, it adds no capability (constitution II).
- **Alternatives considered**: running `explorer.exe` with `std::process::Command` (works, but
  is Windows-specific code to keep, and gives no help with URLs).

## R9 — Text size up to 200%

- **Decision**:
  - At start, and whenever the main window gains focus, Rust reads Windows' **Text size** setting
    (`HKCU\Software\Microsoft\Accessibility\TextScaleFactor`, 100–225).
  - It sets the webview zoom to that percentage (`set_zoom`).
  - The layout reflows down to **512 CSS px wide**: the minimum 1024 px window at 200%.
    - Below 900 CSS px, the sidebar becomes an icon rail with tooltips and the same accessible
      names.
    - Grids drop to fewer columns, dialogs scroll inside, and wide tables scroll on their own.
- **Rationale**: WebView2 follows display scaling (DPI) but not the separate accessibility Text
  size, so without this the app ignores the setting (FR-021). Zoom scales everything evenly,
  which is what reflow testing expects.
- **Risk**: if a WebView2 update starts applying Text size by itself, the app would scale twice.
  The manual scenario checks the result at 150% and 200%. If that happens, the zoom step is
  removed.
- **Alternatives considered**: scaling the root font size only (icons and fixed-size controls
  would not grow); a zoom setting inside the app (users expect the Windows setting to work, and it
  can be added later).

## R10 — High contrast

- **Decision**: add `@media (forced-colors: active)` rules, using Tailwind's `forced-colors:`
  variant where needed:
  - focus outline in `Highlight`;
  - borders on chips, pills, cards and the selected nav item, so no state relies on a
    background;
  - icons and the drop line in `CanvasText` or `Highlight`;
  - disabled controls in `GrayText`.

  Health states already carry text labels. The audit (FR-022) walks every screen in Windows
  "Night sky" and "Desert" contrast themes (Windows 11), or High Contrast Black and
  White (Windows 10).
- **Rationale**: WebView2 applies Windows contrast themes as CSS forced colours, which removes
  backgrounds and box shadows. Borders and system colours keep things visible (FR-020).
- **Alternatives considered**: a separate high-contrast theme in the app (duplicates what
  Windows already provides).

## R11 — Keyboard shortcuts

- **Decision**: one registry, `src/lib/shortcuts.ts`, lists every shortcut (keys, area,
  description, whether it works in text fields). It drives both the global handler in `AppShell`
  and the **Keyboard shortcuts** dialog, so the two can't drift apart. A test checks that every
  handled key is listed. The set:

  | Area | Keys | Action |
  |---|---|---|
  | Anywhere | Ctrl+1 … Ctrl+8 | Home, Discover, Countries, Languages, Genres, My Playlists, Recently Played, Settings (focus moves to the page heading) |
  | Anywhere | Ctrl+9 | Help |
  | Anywhere | F1, or ? outside text fields | Keyboard shortcuts |
  | Anywhere | Ctrl+F | Search (opens Discover if needed) |
  | Anywhere | Esc | Close the open dialog, menu, panel or player |
  | Player | Space or K, M, ↑/↓, F | Play/pause, mute, volume, full screen (existing) |
  | Playlist | Alt+↑/↓, Alt+Home/End | Move the focused entry (existing keys, listed as they are) |
  | Lists | ↑/↓, Home/End, Enter | Move and open (existing) |

  Single-key shortcuts (`?`, `K`, `M`, `F`) are ignored while typing in a text field; Ctrl and F
  keys still work (FR-017, FR-018).
- **Rationale**: Ctrl+number matches the sidebar order and isn't used by WebView2. F1 is the
  Windows help key.
- **Alternatives considered**: letter shortcuts like G then D (unusual on Windows and hard to
  announce).

## R12 — "Couldn't be reached"

- **Decision**: add `PlaybackFailure::Unreachable` for a request that fails with `Dns` or
  `Connect`. `Timeout` stays `NoAnswer`. The Phase 5 `offline` rule (unreachable requests in a
  row) is unchanged and still wins when it applies. Message: "The stream couldn't be reached." Hint:
  "Check the address in the source, or your internet connection." (FR-023).
- **Rationale**: name-lookup and refused connections mean nothing answered at that address, which
  is different from a slow server. Separating them makes the message honest (006 O3).

## R13 — Opaque Recently Played IDs

- **Decision**: `RecentEntry.streamKey` becomes `RecentEntry.id` = `re_` + the first 32 hex
  characters of SHA-256(stream key), computed on read. Nothing is stored, so no migration is
  needed. The only use of the key in the webview is the list key in `RecentPage.tsx`. Clear-all
  takes no key. (FR-024; the spec's "removes" maps to Clear, since there is no per-entry remove.)
- **Rationale**: the same scheme as playlist entry IDs (006 R2).

## R14 — Stable Discover timing tests

- **Decision**: the two 50,000-channel tests warm up once, then time **5 runs and use the
  median**. The budget is 150 ms in release builds (SC-002 of 004) and 300 ms in debug builds.
  This follows the precedent set by `catalog_import.rs` and the 006 export test (FR-025, SC-008).
  The 5,000-entry playlist test (`playlists.rs`) uses the same median: SC-003's 100 ms for
  each page and for a move in release builds, 200 ms in debug builds (a move takes about 90 ms
  in a debug build on the development PC, too close to 100 ms to stay reliable).
- **Rationale**: single runs pick up scheduler noise when the test binary runs its tests in
  parallel; a median of 5 doesn't, while still catching real regressions.

## R15 — Help in the app

- **Decision**: a **Help** page (`#/help`, last item in the sidebar, Ctrl+9) with sections as
  React components in `src/features/help/`:
  - Getting started
  - Sources
  - Health labels
  - Playing
  - Playlists and files
  - Keyboard shortcuts
  - Privacy
  - Legal and usage
  - Troubleshooting
  - About this version (with the SmartScreen and checksum note)

  There is no Markdown library and no network. Each section has an anchor and appears in a
  contents list. The legal text follows product spec §3 (FR-026, FR-027).
- **Rationale**: content in components is type-checked, themed and testable, and adds no
  dependency. The README carries the same topics in short for people reading the repository.

## R16 — Source attribution in Settings

- **Decision**: `SourceSummary` gains `attribution: string | null`, `termsHost: string | null`
  and `hasTerms: boolean`, from the existing `sources.attribution` and `sources.terms_url`
  columns. Each source row shows the attribution and a **Terms** button, which calls
  `open_source_terms(sourceId)`. That command opens the stored address in the browser from Rust
  (http and https only). User-added sources are labelled "Added by you" (FR-028).
  Every source today is user-added, and the app stores its own wording in `attribution` for them
  ("User-provided" for a web catalog, "Imported from <file>" for a file). That wording credits
  no provider, so `SourceSummary.attribution` is null for it and the row shows "Added by you";
  a provider's credit, if a catalog ever ships with one, is shown as stored.
- **Rationale**: the terms address is a web page, not a stream, but keeping it in Rust matches the
  rule that addresses stay out of the webview.

## R17 — Setting ranges shown

- **Decision**: number settings show "Allowed: 1–32" (and so on) under their description, from
  the field's existing `min` and `max` values (FR-012). This is frontend only.

## R18 — Open decision §15 item 1

- **Decision**: decided. No catalog is enabled by default and no new built-in source types are
  added. Users add their own sources by file or web address (FR-030). The product spec is updated
  in the final phase.

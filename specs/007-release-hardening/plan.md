# Implementation Plan: Release Hardening

**Branch**: `007-release-hardening` | **Date**: 2026-12-07 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/007-release-hardening/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow.

## Summary

Make StreamShelf ready for a first Windows release, without changing the schema.

- **Installer** ([research.md](research.md) R1–R3): a current-user NSIS installer.
  - Upgrades keep data; downgrades are warned about and need an uninstall first; uninstall keeps data unless the user ticks
    the remove option.
  - The first release is unsigned, with a published SHA-256 and the SmartScreen behaviour
    explained.
  - No in-app updates.
- **Data safety** (R4, R5): a checked `VACUUM INTO` backup before every data upgrade, 3 kept.
  - A failed backup stops the upgrade.
  - A recovery screen replaces the Phase 1 error screen: restore the latest readable backup,
    start empty, open the folder, save a report, quit. Damaged files are moved aside, never
    deleted, and the app restarts after a recovery action.
- **Scans** (R6): the offline guard covers the whole scan, so network loss or a suspend
  mid-scan never records a run of failures.
- **Diagnostics** (R7, R8): a redacted plain-text report saved through the system dialog, Open log
  folder, and logs capped at about 5 MB.
- **Accessibility** (R9–R11):
  - one shortcut list driving both the keys and a help dialog (F1);
  - Ctrl+1…9 navigation;
  - forced-colours styling for high contrast;
  - webview zoom that follows the Windows Text size, with a layout that reflows to 512 CSS px.
- **Follow-ups** (R12–R14): an `unreachable` playback failure, opaque `re_` IDs for Recently
  Played, and median-of-5 Discover timing tests.
- **Docs and sources** (R15–R18):
  - an offline Help page with a user guide, privacy, legal and troubleshooting sections;
  - source attribution and a Terms button in Settings → Sources;
  - setting ranges shown;
  - §15 item 1 decided (no default catalog).

## Technical Context

**Language/Version**: Rust stable 1.100 (MSVC, edition 2024) and TypeScript 6 (strict)

**Primary Dependencies**:
- **Existing**: Tauri 2 with the single-instance, log and dialog plugins (from Rust only),
  rusqlite 0.43, rusqlite_migration 2.9, ts-rs, `sha2`, `chrono`, `regex`; React 19,
  react-router, Zustand, Radix Dialog/AlertDialog/DropdownMenu, Tailwind 4, `lucide-react`.
- **New Rust**:
  - `tauri-plugin-opener` (Tauri's own; Rust API only, no capability; R8);
  - `windows-registry` (Microsoft; reads Text size and the Windows version; Windows-only target
    dependency; R7, R9).
- **New frontend**: none.

**Storage**: SQLite stays at version 6. New files sit beside it: `backups/*.db` and
`streamshelf.damaged-*.db` ([data-model.md](data-model.md)).

**Testing**:
- **Rust unit tests**:
  - `db/backup.rs`: names, pruning, failure handling;
  - `db/recovery.rs`: choosing a backup, moving files;
  - `diagnostics/redact.rs` and `report.rs`;
  - `playback/detect.rs`: unreachable;
  - `db/history.rs`: `re_` IDs;
  - `scan/writer.rs`: the streak and gap guard.
- **Rust integration tests**:
  - `tests/migrations.rs`: backup before upgrade, failed backup, keep 3;
  - `tests/recovery.rs` (new);
  - `tests/diagnostics.rs` (new);
  - `tests/scan_lifecycle.rs`: network loss and a suspend mid-scan, using the existing local test
    servers and a wall clock passed in through `ScanTuning`, so a suspend can be simulated;
  - `tests/playback.rs`: unknown host;
  - `tests/discover.rs`: median timing.
- **Vitest** covers:
  - the recovery screen;
  - About buttons;
  - the shortcut registry, dialog and navigation keys;
  - the Help page;
  - Sources attribution and Terms;
  - setting ranges;
  - Recently Played keys;
  - the new player message.
- **Manual only**: the installer, SmartScreen, sleep, high contrast and text size
  ([quickstart.md](quickstart.md) M1–M10).

**Target Platform**: Windows 10 1809+ / 11 x64, WebView2

**Project Type**: desktop-app (Tauri: Rust backend + React frontend)

**Performance Goals**:
- The backup before an upgrade adds < 5 s for a 100 MB database.
- The diagnostics report builds in < 2 s with 50,000 channels and full logs.
- Shortcuts respond within one frame.
- Discover keeps its 150 ms release budget (median of 5).

**Constraints**:
- Capabilities stay `core:default` and `log:default`. Folders, URLs and dialogs open from Rust.
- No new network traffic, no telemetry, no update check (FR-005, FR-031).
- No stream address, stream key or file path in new bridge types, logs or the report.
- Recovery never deletes user files.
- No schema migration.

**Scale/Scope**:
- 6 new commands, 4 changed types, 1 new error code.
- **Rust**: `db/backup.rs`, `db/recovery.rs`, `diagnostics/` (3 files), `commands/app.rs`
  additions, changes in `scan/`, `playback/detect.rs`, `db/history.rs`, `models/`, `lib.rs`.
- **UI**: a recovery screen, Help page, shortcuts dialog and registry, About and Sources
  changes, forced-colours and narrow-width styles.
- **Docs**: README, `docs/RELEASE.md`, `RELEASE_NOTES.md`, product spec.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

Checked against constitution v1.1.0.

| Principle | Gate | Status |
|---|---|---|
| I. Lawful Sources | No new catalogs or adapters; §15 item 1 decided as "none enabled" (R18). The Help states the legal and usage boundaries of §3, and attribution becomes visible per source (R16). Nothing re-hosts or bypasses access controls | ✅ Pass |
| II. Untrusted Input & Least Privilege | No new capability: the opener, dialog and single-instance plugins are called from Rust only. The terms URL is opened only if http(s), from Rust, on a click. The report redacts every log line (R7). The bridge gains no addresses: Recently Played loses its stream key (R13). Backup and recovery touch only files inside the data folder. Logs stay free of paths and addresses | ✅ Pass |
| III. Honest Health | Network loss and suspends no longer write runs of failures (R6). Failures stay temporary vs confirmed. The new `unreachable` message is more accurate than "didn't answer in time" (R12). No wording implies a guarantee | ✅ Pass |
| IV. Tests Alongside (NON-NEGOTIABLE) | Backup, recovery, redaction, the report, the scan guard, failure mapping and the ID change all ship with unit and integration tests, using temp folders and local test servers, never the internet. The upgrade-with-backup path is exercised by migration tests (`open_verified_with` and an extra migration). UI that the stories rely on has Vitest tests. Manual-only items are listed with reasons | ✅ Pass |
| V. Layered Architecture & Typed Contracts | `db/backup.rs`, `db/recovery.rs` and `diagnostics/` are Tauri-free; commands only open dialogs or folders, call them, and restart or quit. Types are generated by ts-rs. Errors map to the plain messages in [contracts/commands.md](contracts/commands.md) | ✅ Pass |
| VI. Local-First & Migrations | No schema change. Backups strengthen the migration path: every future migration is preceded by a checked copy. No telemetry; the report is saved locally and never sent by the app | ✅ Pass |
| VII. Responsive, Incremental | The report and the backup run off the main thread (`spawn_blocking`); the backup happens at start before the UI loads data, as migrations do today. Scans stay cancellable; the guard only holds up to 20 results | ✅ Pass |
| Tech constraints | Same stack. Two small Rust crates with stated reasons (R7–R9), both from the platform vendors. No frontend dependency | ✅ Pass |
| Workflow gates | [quickstart.md](quickstart.md) lists the full gate and manual scenarios M1–M10. README, release docs and the product spec (Phase 7 notes, §15 item 1 decided) are updated in the final phase | ✅ Pass |

**Post-design re-check (after Phase 1 artifacts)**: ✅ All gates still pass.
- `AppStatus.dataDir` (a folder path shown in About since Phase 1) remains the one path on the
  bridge. It is the user's own folder, shown on purpose, and is not added to the report.
- The opener plugin brings JavaScript commands, but they stay unreachable without a capability.
  The capability files are unchanged, and the gate checks that.
- No Complexity Tracking entries.

## Project Structure

### Documentation (this feature)

```text
specs/007-release-hardening/
├── plan.md                   # This file
├── research.md               # Phase 0 output (R1–R18)
├── data-model.md             # Phase 1 output (files, changed types, recovery states)
├── quickstart.md             # Phase 1 output (gate + manual scenarios M1–M10)
├── contracts/
│   ├── commands.md           # 6 new commands, 4 changed types
│   ├── diagnostics-report.md # report format and redaction
│   ├── release.md            # installer config, artifacts, promises P1–P6
│   └── ui.md                 # recovery screen, About, Help, shortcuts, high contrast, text size
├── checklists/
│   └── requirements.md       # Spec quality checklist
└── tasks.md                  # /speckit-tasks output (not created here)
```

### Source Code (repository root)

New (+) and changed (~) files only.

```text
README.md                                    # ~ install/upgrade/uninstall, signing, privacy, Help
RELEASE_NOTES.md                             # + 1.0.0 notes, checksum, SmartScreen
docs/RELEASE.md                              # + build, checksum, signing later
docs/StreamShelf_Product_Specification.md    # ~ Phase 7 notes; §15 item 1 decided
package.json                                 # ~ version 1.0.0 (final phase)

src-tauri/
├── Cargo.toml                               # ~ tauri-plugin-opener, windows-registry; version
├── tauri.conf.json                          # ~ nsis only, currentUser, allowDowngrades false; version
├── src/
│   ├── lib.rs                               # ~ opener plugin; log files kept 4; zoom on focus; commands
│   ├── state.rs                             # ~ recovery info in failed state
│   ├── db/
│   │   ├── mod.rs                           # ~ backup before pending migrations
│   │   ├── backup.rs                        # + VACUUM INTO, check, prune (R4)
│   │   ├── recovery.rs                      # + move aside, pick readable backup (R5)
│   │   ├── history.rs                       # ~ re_ IDs (R13)
│   │   └── sources.rs                       # ~ attribution, terms host
│   ├── diagnostics/                         # + Tauri-free (R7)
│   │   ├── mod.rs
│   │   ├── report.rs
│   │   └── redact.rs
│   ├── models/
│   │   ├── app_status.rs                    # ~ backup_failed, Recovery
│   │   ├── playback.rs                      # ~ RecentEntry.id, PlaybackFailure::Unreachable
│   │   └── source.rs                        # ~ attribution, hasTerms, termsHost
│   ├── playback/detect.rs                   # ~ Dns/Connect → Unreachable (R12)
│   ├── scan/
│   │   ├── run.rs                           # ~ mid-scan probe, suspend detection (R6)
│   │   └── writer.rs                        # ~ streak hold
│   ├── display.rs                           # + Windows Text size → zoom (R9)
│   └── commands/
│       ├── app.rs                           # ~ recover, open folders, quit, report
│       └── sources.rs                       # ~ open_source_terms
└── tests/
    ├── migrations.rs                        # ~ backup cases
    ├── recovery.rs                          # +
    ├── diagnostics.rs                       # +
    ├── scan_lifecycle.rs                    # ~ network loss, suspend
    ├── playback.rs                          # ~ unreachable, recent IDs
    └── discover.rs                          # ~ median timing

src/
├── lib/
│   ├── tauri.ts                             # ~ new wrappers
│   ├── shortcuts.ts                         # + registry (R11)
│   └── bindings/                            # ~ regenerated
├── styles/index.css                         # ~ forced-colors rules, narrow-width tokens
├── app/
│   ├── App.tsx                              # ~ RecoveryScreen instead of ErrorScreen
│   └── router.tsx                           # ~ #/help
├── components/
│   ├── AppShell.tsx                         # ~ global shortcut handler, dialog
│   ├── NavSidebar.tsx                       # ~ Help item, icon rail below 900 px
│   ├── RecoveryScreen.tsx                   # +
│   └── ShortcutsDialog.tsx                  # +
└── features/
    ├── help/HelpPage.tsx (+ sections)       # +
    ├── recent/RecentPage.tsx                # ~ key by id
    ├── player/failures.ts                   # ~ unreachable message
    └── settings/
        ├── AboutDiagnostics.tsx             # ~ report, log folder
        ├── SettingField.tsx                 # ~ allowed ranges
        └── sources/SourceRow.tsx            # ~ attribution, Terms
```

**Structure Decision**: Same two-layer desktop layout as Phases 1–6. The new backend logic is
Tauri-free and sits where it belongs: data-file safety in `db/`, the report in a new
`diagnostics/` module. Commands stay thin: they open dialogs, folders and URLs, and restart or
quit the app. Release configuration and docs are in `tauri.conf.json`, `docs/` and the root
notes.

## Complexity Tracking

No constitution violations; nothing to justify.

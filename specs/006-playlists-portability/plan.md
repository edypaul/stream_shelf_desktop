# Implementation Plan: Playlists and Portability

**Branch**: `006-playlists-portability` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/006-playlists-portability/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow.

## Summary

Let users keep named playlists of channels, reorder them, and move them between devices.

- **Identity**: an entry is keyed by the channel's stream key, not its channel ID, so it survives
  sources being removed, re-added or imported on another device. Each entry keeps a saved copy of
  its details. The webview sees entries only by a hashed entry ID ([research.md](research.md) R1,
  R2).
- **Connection**: an entry is connected when a turned-on source lists its stream (the Phase 4
  primary channel). This is computed on read, so reconnection is automatic and order never
  changes behind the user's back (R3). Saved details are refreshed from the channel when read or
  exported (R4).
- **Storage**: migration `0006_playlists` (v6) reshapes the unused Phase 1 tables into
  `playlists` (+ unique `name_key`) and `playlist_entries` with dense positions (R5, R10,
  [data-model.md](data-model.md)).
- **UI**: My Playlists, a playlist page with a virtualized list, pointer-drag and keyboard
  reordering with announcements, an Add to playlist menu in the details panel and the player,
  and small toasts with Undo (R6, R7, R13, [contracts/ui.md](contracts/ui.md)).
- **Portability**: a versioned JSON file (`streamshelf-playlists`, version 1) for one or all
  playlists, plus M3U export of one playlist. Native dialogs open from Rust; writes are atomic
  (R8, R11, [contracts/playlist-file.md](contracts/playlist-file.md)).
- **Import**: check, clean and match in Rust; preview with counts and Merge / Import as new; apply
  in one transaction. No network, no checks, no logos fetched (R9).
- **Playing**: connected entries play as in Phase 5; unconnected entries play from the saved
  address on request through the same session and safety rules (R12).

## Technical Context

**Language/Version**: Rust stable 1.100 (MSVC, edition 2024) and TypeScript 6 (strict)

**Primary Dependencies**:
- **Existing**: Tauri 2, `tauri-plugin-dialog` (opened from Rust only), rusqlite 0.43,
  rusqlite_migration 2.9, ts-rs, `serde_json`, `sha2`, `uuid`, `url`, the Phase 2
  `discovery::stream_url` and `normalize` modules, the Phase 4 `discovery::primary` rules, the
  Phase 5 `PlaybackService`; React 19, react-router, Zustand, Radix Dialog/AlertDialog,
  `@tanstack/react-virtual`, `lucide-react`.
- **New**: `@radix-ui/react-dropdown-menu` (frontend, MIT; R7). No new Rust crates.

**Storage**: SQLite v5 → v6 through migration `0006_playlists`, with a Rust hook that fills entry
IDs. The import preview is held in memory only.

**Testing**:
- **Rust unit tests**:
  - `db/playlists.rs`: names, limits, dense positions after any add/remove/move sequence,
    snapshot refresh.
  - `portability/`: file parsing and cleaning over fixture files, preview counts, export JSON and
    M3U writers, file-name sanitizing, atomic write.
- **Rust integration tests**:
  - `tests/playlists.rs`: source changes and scans, reconnection, deletion safety, 5,000-entry
    paging time.
  - `tests/portability.rs`: round trip of 500 channels, merge and new, all-or-nothing apply, no
    network, logs.
  - `tests/playback.rs`: playing unconnected entries, blocked addresses.
  - `tests/migrations.rs`: v5 → v6.
- **Vitest** with `mockIPC` covers:
  - My Playlists and its dialogs;
  - the playlist page (rows, states, keys, menu moves, pointer drag, announcements, Undo);
  - the Add to playlist menu;
  - the import preview;
  - toasts.
- **Excluded**: the system dialogs themselves (tests call the Tauri-free read and write functions
  with temp paths) and the feel of dragging. Both are covered by manual scenarios M1–M9
  ([quickstart.md](quickstart.md)).

**Target Platform**: Windows 10 1809+ / 11 x64, WebView2

**Project Type**: desktop-app (Tauri: Rust backend + React frontend)

**Performance Goals**:
- A 5,000-entry playlist shows its first rows in < 1 s; each 200-row page < 100 ms (SC-003).
- A move in a 5,000-entry playlist saves in < 100 ms.
- The preview of a 10 MB file appears in < 3 s (SC-007).
- Export of 20,000 entries (for example 4 playlists of 5,000) completes in < 3 s.

**Constraints**:
- No stream address, stream key or file path crosses the bridge or reaches logs; entries are named
  by entry IDs, files by file name (R2, FR-032).
- Imported addresses are never fetched, checked or played automatically; unconnected entries
  never fetch logos (FR-029, R12).
- Capabilities stay `core:default` and `log:default`; no `fs` plugin; dialogs open in Rust (R11).
- Limits: 500 playlists, 5,000 entries each, names 100, descriptions 500, files 10 MB.
- Entry lists are paged ≤ 200 (Principle V).

**Scale/Scope**:
- 19 new commands, one changed type (`PlayerChannel.notInSources`), 1 migration, 2 tables
  reshaped.
- **Rust**: `db/playlists.rs`, `portability/` (5 files), `commands/playlists.rs`,
  `commands/portability.rs`, `models/playlist.rs`.
- **UI**: 2 pages, 4 dialogs, 1 menu, the reorder hook, the toaster, and small changes to the
  details panel, player and Settings.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

Checked against constitution v1.1.0.

| Principle | Gate | Status |
|---|---|---|
| I. Lawful Sources | Playlists only reference streams; nothing is re-hosted. Imported channels that no source lists are not turned into a source or a Discover listing (Clarification 1), so playlists don't become a way around source attribution: each entry keeps its saved source name, and the export carries it. No DRM or access-control is touched. Entries are not channel records (the source attribution rule applies to `channels`, which are unchanged); an entry keeps its source name and, when no source lists it, is labelled "Not in your sources" with "Saved from <source>" | ✅ Pass |
| II. Untrusted Input & Least Privilege | Imported files are untrusted: ≤ 10 MB checked before reading, typed parsing, every field cleaned and capped, addresses through the Phase 2 rules, unknown fields ignored, nothing executed or rendered as markup (R9). **Imported URLs are never fetched or played automatically**: no checks, no logos, no scans; playing an unconnected entry is a user action through the Phase 5 gateway and `Net` policy (R12). File import and export use native dialogs opened in Rust; no new capability (R11). Logs carry counts and file names only | ✅ Pass |
| III. Honest Health | Health is shown only for connected entries, from the channel, with its check time. Unconnected entries say "Not in your sources" instead of a health label, and the player does not imply they were checked. Not working entries keep a warning and stay in place, never deleted (FR-016). Nothing labels an imported channel as playable | ✅ Pass |
| IV. Tests Alongside (NON-NEGOTIABLE) | The parser, cleaner, matcher, position logic, writers and repository ship with unit tests. Malformed files (bad JSON, wrong types, newer version, oversized, bad URLs) are fixture-tested. The v5 → v6 migration has an upgrade test. Phase acceptance (round trip) is an integration test. UI behaviour the stories depend on has Vitest tests. No test uses the internet | ✅ Pass |
| V. Layered Architecture & Typed Contracts | `portability/` and `db/playlists.rs` are Tauri-free; commands only open dialogs and call them. All types are generated by ts-rs. Entry lists are paged ≤ 200; playlists are bounded at 500. Errors map to the plain messages in [contracts/commands.md](contracts/commands.md) | ✅ Pass |
| VI. Local-First & Migrations | Playlists live in SQLite. Versioned migration 0006 with an upgrade test. **Order and references are preserved across scans**, and entries of vanished channels remain unresolved ("Not in your sources"); deleting a playlist deletes no channel (R1, R3, FR-003). No telemetry. Originals kept: entries store the original address text beside the normalized key | ✅ Pass |
| VII. Responsive, Incremental | File reading, parsing and writing run off the main thread (`spawn_blocking`, as Phase 2 imports). Lists are virtualized and paged. Scans and playback are unaffected. Scope is Phase 6 only: no Home rows, no M3U import of playlists, no auto-advance | ✅ Pass |
| Tech constraints | Same stack. One frontend package (`@radix-ui/react-dropdown-menu`, MIT, same family) with a stated reason (R7); no new Rust crate | ✅ Pass |
| Workflow gates | [quickstart.md](quickstart.md) lists the full gate and manual scenarios M1–M9. The README gains a "Playlists" section; the product spec gets Phase 6 notes and §15 item 4 (M3U export) marked decided | ✅ Pass |

**Post-design re-check (after Phase 1 artifacts)**: ✅ All gates still pass.
- No new network path: import, export and playlist reads never call `Net`. The only way an
  imported address is contacted is the user pressing Play, through the existing gateway.
- The bridge carries playlist IDs, entry IDs, channel IDs and file names only.
- Phase 5's `RecentEntry.streamKey` crossing the bridge was noticed during design (R2). It is
  outside this phase and recorded as a Phase 7 hardening follow-up, not a Phase 6 violation.
- No Complexity Tracking entries.

## Project Structure

### Documentation (this feature)

```text
specs/006-playlists-portability/
├── plan.md              # This file
├── research.md          # Phase 0 output (R1–R13)
├── data-model.md        # Phase 1 output (migration 0006, playlists, entries, preview)
├── quickstart.md        # Phase 1 output (gate + manual scenarios M1–M9)
├── contracts/
│   ├── commands.md      # 19 commands, types, errors, logs
│   ├── playlist-file.md # streamshelf-playlists v1 and the M3U export
│   └── ui.md            # My Playlists, playlist page, reorder, Add to playlist, export, import
├── checklists/
│   └── requirements.md  # Spec quality checklist
└── tasks.md             # /speckit-tasks output (not created here)
```

### Source Code (repository root)

New (+) and changed (~) files only.

```text
README.md                                    # ~ Playlists section, file format note
docs/StreamShelf_Product_Specification.md    # ~ Phase 6 notes; §15 items 4–6 decided
package.json                                 # ~ @radix-ui/react-dropdown-menu

src-tauri/
├── src/
│   ├── lib.rs                               # ~ register commands
│   ├── state.rs                             # ~ import preview slot, recent removals (Undo); play_playlist_entry
│   ├── db/
│   │   ├── mod.rs                           # ~ register 0006 with its hook
│   │   ├── migrations/0006_playlists.sql    # +
│   │   └── playlists.rs                     # + CRUD, entries page, add/remove/move, snapshots, merge/new apply (R3–R5, R10)
│   ├── portability/                         # + Tauri-free
│   │   ├── mod.rs                           #   shared limits, cleaning helpers
│   │   ├── file.rs                          #   v1 serde types (contracts/playlist-file.md)
│   │   ├── import.rs                        #   read ≤ 10 MB, parse, clean, match, preview (R9)
│   │   ├── export.rs                        #   JSON writer, file-name sanitizing (R8, R11)
│   │   ├── m3u_export.rs                    #   M3U writer (R11)
│   │   └── write.rs                         #   atomic write: temp file + rename
│   ├── models/
│   │   ├── playlist.rs                      # + PlaylistSummary, PlaylistEntry, pages, membership, export/import types
│   │   └── playback.rs                      # ~ PlayerChannel.notInSources
│   ├── playback/mod.rs                      # ~ StartRequest without a channel row (R12)
│   └── commands/
│       ├── playlists.rs                     # + playlist and entry commands, play_playlist_entry
│       └── portability.rs                   # + export/import commands; dialogs opened here
└── tests/
    ├── playlists.rs                         # +
    ├── portability.rs                       # +
    ├── playback.rs                          # ~ unconnected entries
    ├── migrations.rs                        # ~ v5 → v6
    └── fixtures/playlists/                  # + valid and malformed .streamshelf.json files

src/
├── lib/tauri.ts                             # ~ playlist and portability wrappers
├── lib/bindings/                            # ~ regenerated
├── app/router.tsx                           # ~ #/playlists/:id
├── components/
│   ├── AppShell.tsx                         # ~ renders the Toaster
│   ├── Toaster.tsx, toastStore.ts           # + (R13)
│   ├── AddToPlaylistMenu.tsx                # + (R7)
│   └── ChannelDetailPanel.tsx               # ~ Add to playlist button
└── features/
    ├── playlists/
    │   ├── PlaylistsPage.tsx                # ~ replaces the placeholder
    │   ├── PlaylistPage.tsx                 # + entries, states, actions
    │   ├── PlaylistDialogs.tsx              # + name/description and delete dialogs
    │   ├── ImportPreviewDialog.tsx          # +
    │   ├── usePointerReorder.ts             # + (R6)
    │   └── *.test.tsx                       # +
    ├── player/PlayerView.tsx                # ~ Add to playlist; Not in your sources chip
    └── settings/
        ├── SettingsPage.tsx                 # ~ Playlists section
        └── sources/SourceRow.tsx            # ~ removal wording
```

**Structure Decision**: Same two-layer desktop layout as Phases 1–5. The file format and its
reader and writers live in a new Tauri-free `portability/` module, beside `discovery/` (which it
reuses for address and metadata rules). Repository code goes in `db/playlists.rs`. The command
files only open dialogs, run the work off the main thread and map errors, as Phase 2's source
import does.

## Complexity Tracking

No constitution violations; nothing to justify.

# Implementation Plan: Channel Playback

**Branch**: `005-channel-playback` | **Date**: 2026-12-05 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/005-channel-playback/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow.

## Summary

Let users play a channel inside StreamShelf: a Play button in the detail panel opens a full player
view with clear controls, clear error messages, and a Recently Played list.

- **Player engine**: HLS plays through hls.js on Media Source Extensions; progressive MP4 and WebM
  play in the native `<video>` element. DASH, raw MPEG-TS, protected streams and web pages get a
  clear "can't play" message ([research.md](research.md) R1, R4).
- **Stream gateway**: the webview never contacts a stream server. Every request goes to an app URI
  scheme (`stream`), and Rust fetches it through the Phase 3 safe network client. The client allows
  http/https only, blocks local and private addresses (also after redirects) and applies size caps.
  Playlists are rewritten so every address becomes a numbered resource of the session, so the
  gateway can't be used to reach anything else (R2, R3).
- **Sessions**: one at a time, with a random ID and a cancellation token. A new Play, Close, Escape
  or closing the app stops the old session and its requests within 2 s (R5).
- **Independent of scans**: playback doesn't use the scan's host gates or check slots, so scans
  never slow it (R6). Playback never changes health (FR-017).
- **Errors**: eight plain reasons. There is a 15 s start limit, an 8 s stall watchdog and one
  reconnect. Check again uses the Phase 3 check (R8, R9).
- **UI**: a full-window player overlay driven by `playerStore`, with the page underneath kept
  mounted and inert. It has full keyboard support and full screen set from Rust. Volume and mute
  are remembered (R10, R11).
- **History**: migration `0005_playback` (v5) adds `playback_history`. It is written at the first
  frame while Keep playback history is on, capped at 200 rows, and shown on Recently Played (R12,
  [data-model.md](data-model.md)).

## Technical Context

**Language/Version**: Rust stable 1.100 (MSVC, edition 2024) and TypeScript 6 (strict)

**Primary Dependencies**:
- **Existing**: Tauri 2, rusqlite 0.43 (bundled SQLite), rusqlite_migration 2.9, ts-rs,
  `reqwest` + the Phase 3 `net/` module, tokio, `tokio-util` (cancellation), `uuid` (session IDs),
  the Phase 3 `validation::{hls, dash, sniff}` parsers, React 19, react-router, Zustand, Radix,
  `@tanstack/react-virtual`, `lucide-react`.
- **New**: `hls.js` ^1.7 (frontend, Apache-2.0; R1). No new Rust crates.

**Storage**: SQLite v4 → v5 through migration `0005_playback` (additive: one table, one index).
Sessions, resource tables and the last failure are held in memory only.

**Testing**:
- **Rust unit tests**: playlist rewriting (master, media, keys, init maps, byte ranges, relative
  and absolute URIs, oversized and malformed input); format detection; range clamping; resource
  table limits; history upsert and pruning.
- **Rust integration tests**:
  - `tests/playback.rs` drives `PlaybackService` against local `wiremock` servers for the HLS
    chain, progressive ranges, each failure reason, blocked addresses and redirects, unknown
    resources, stop and cancel timing, scan independence, unchanged health, history and logs.
  - `tests/migrations.rs` covers the v4 → v5 upgrade.
- **Vitest** with `mockIPC` covers the Play button, the player states, keys, focus and messages
  (fake timers for the 15 s and 8 s limits), Recently Played and the history setting dialog. hls.js
  is mocked behind a small engine wrapper.
- **Excluded**: the public internet; real decoding (jsdom has no media pipeline). Both are covered
  by manual scenarios M1–M10 ([quickstart.md](quickstart.md)).

**Target Platform**: Windows 10 1809+ / 11 x64, WebView2

**Project Type**: desktop-app (Tauri: Rust backend + React frontend)

**Performance Goals**:
- Picture and sound within 5 s of Play for a working stream on a normal connection (SC-001).
- A failure message within 15 s at most, and at once for blocked addresses (SC-002).
- Stop: all stream traffic ends within 2 s of Close, a new Play or app close (SC-004).
- No playback interruption during a 10,000-channel scan (SC-003).

**Constraints**:
- No stream address reaches the webview, commands, events or logs. The player sees only
  `stream` URLs naming a session and a resource number. Logs show hosts only (FR-015).
- Every upstream request goes through `Net`: http/https, public addresses only, redirects
  re-checked, caps of 2 MB playlists, 32 MB segments, 1 KB keys, and range answers ≤ 4 MB (R3).
- DRM is never worked around (FR-012). Nothing plays without a user action.
- Capabilities stay `core:default` and `log:default`. The CSP gains only the `media-src`,
  `connect-src` and `worker-src` entries in R7.
- Recently Played pages ≤ 200 items (Principle V).

**Scale/Scope**:
- 7 new commands, changed settings commands, 1 URI scheme, 1 migration and 1 table.
- **Rust**: `playback/` (4 files), `db/history.rs`, `commands/playback.rs`.
- **UI**: the player view, its store and engine wrapper, the Play button, the Recently Played
  page and one changed setting.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

Checked against constitution v1.1.0.

| Principle | Gate | Status |
|---|---|---|
| I. Lawful Sources | Plays only what the user's own sources list, at the address given. Nothing is crawled, and links aren't followed beyond the playlist's own URIs. Protected (DRM) streams are refused with a message, never worked around (FR-012). **No re-hosting**: the stream gateway is an in-app URI scheme with no network port; it answers only the app's own webview (app origins only, R7), keeps nothing on disk (`Cache-Control: no-store`, bodies held in memory for one response), and serves only resources of the single current session. Stream content is opened for the user, not redistributed | ✅ Pass |
| II. Untrusted Input & Least Privilege | All player traffic goes through the gateway and the Phase 3 `Net` policy, with no direct webview fetches. Playlists are parsed with size caps and rewritten to session-scoped indexes, so the scheme isn't an open proxy (R2). Unknown sessions or indexes give 404; methods other than GET are refused; CORS answers app origins only (R7). Logs carry hosts only. No new capabilities; full screen is a Rust command (R10). Playback starts only from a user action | ✅ Pass |
| III. Honest Health | **"Shown as playable"**: Play on a Not working or Not checked yet channel (FR-001) is a user-started attempt, not a claim that the channel is playable. The health chip and check time stay visible, a "may not play" line appears under the button, the player repeats the health label, and the default views still list only Working & unstable channels (Phase 3/4). Nothing labels an unvalidated channel as playable or working. Playback never changes health (FR-017). Failures name a reason without "broken" or "dead" wording and offer the Phase 3 Check again. The player shows the current health chip and check time. "Live" only labels a live stream | ✅ Pass |
| IV. Tests Alongside (NON-NEGOTIABLE) | Rewriting, detection, ranges and history are unit-tested first. `tests/playback.rs` uses local `wiremock` only and covers every failure reason, blocked addresses and redirects, cancellation timing and scan independence. The v4 → v5 migration is tested. Player states, keys and messages have Vitest tests (R14) | ✅ Pass |
| V. Layered Architecture & Typed Contracts | `playback/` and `db/history.rs` are Tauri-free. Commands and the scheme handler are thin glue. All types are generated by ts-rs. Recently Played is paged (≤ 200); no event carries lists | ✅ Pass |
| VI. Local-First & Migrations | Additive migration 0005 with an upgrade test. History is local only, written only while the setting is on, and can be cleared. Volume and mute are local settings. No telemetry | ✅ Pass |
| VII. Responsive, Incremental | Upstream fetches run on tokio off the UI thread. Playback and scans are independent (R6). The player overlay keeps the page mounted, so returning restores state at once (FR-006). Scope is Phase 5 only: no external players, playlists of favorites or EPG | ✅ Pass |
| Tech constraints | Same stack. One frontend package (hls.js, Apache-2.0) with a stated reason (R1); no new Rust crate | ✅ Pass |
| Workflow gates | [quickstart.md](quickstart.md) lists the full gate and manual scenarios M1–M10. The README gains a "Playing channels" section; the product spec gets Phase 5 notes | ✅ Pass |

**Post-design re-check (after Phase 1 artifacts)**: ✅ All gates still pass.
- The only new network path is the gateway. It serves only addresses that came from the channel or
  from playlists fetched in the same session, and every request goes through the same `Net` policy
  as scans.
- Channel IDs and session IDs are the only identifiers that cross the bridge; addresses never do
  ([contracts/commands.md](contracts/commands.md)).
- The CSP additions are limited to the app's own scheme plus `blob:` for MSE and the hls.js worker
  (R7).
- No Complexity Tracking entries are needed. The gateway is more work than letting the webview
  fetch streams directly, but direct fetches would bypass the SSRF rules (Principle II), so it is
  required, not optional complexity (research.md R2 lists the rejected alternatives).

## Project Structure

### Documentation (this feature)

```text
specs/005-channel-playback/
├── plan.md              # This file
├── research.md          # Phase 0 output (R1–R14)
├── data-model.md        # Phase 1 output (migration 0005, history, settings, session, enums)
├── quickstart.md        # Phase 1 output (gate + manual scenarios M1–M10)
├── contracts/
│   ├── commands.md      # 7 new commands, changed settings, stream protocol
│   └── ui.md            # Play button, player view, keys, errors, Recently Played, history setting
├── checklists/
│   └── requirements.md  # Spec quality checklist
└── tasks.md             # /speckit-tasks output (not created here)
```

### Source Code (repository root)

New (+) and changed (~) files only.

```text
README.md                                    # ~ playing channels, history, privacy note
docs/StreamShelf_Product_Specification.md    # ~ Phase 5 notes
package.json                                 # ~ hls.js

src-tauri/
├── tauri.conf.json                          # ~ CSP media-src / connect-src / worker-src (R7)
├── src/
│   ├── lib.rs                               # ~ register stream scheme, commands; stop on window close
│   ├── state.rs                             # ~ holds the PlaybackService
│   ├── playback/                            # + Tauri-free
│   │   ├── mod.rs                           #   PlaybackService: start/stop, single session, last failure (R5, R8)
│   │   ├── gateway.rs                       #   serve(session, n, range): fetch via Net, caps, headers (R2, R3, R7)
│   │   ├── rewrite.rs                       #   HLS playlist URI rewriting to resource indexes (R2)
│   │   └── detect.rs                        #   kind or failure from the first response (R4)
│   ├── db/
│   │   ├── mod.rs                           # ~ register 0005
│   │   ├── migrations/0005_playback.sql     # +
│   │   ├── history.rs                       # + upsert, prune to 200, list_recent page, clear (R12)
│   │   └── settings.rs                      # ~ player_volume, player_muted
│   ├── models/
│   │   ├── playback.rs                      # + PlaybackKind, PlaybackFailure, PlaybackStart, PlayerChannel, RecentEntry, RecentPage
│   │   └── settings.rs                      # ~ playerVolume, playerMuted
│   └── commands/
│       ├── playback.rs                      # + start/stop_playback, playback_started, playback_failure, set_player_fullscreen, list_recent, clear_playback_history
│       └── settings.rs                      # ~ new fields
└── tests/
    ├── playback.rs                          # +
    └── migrations.rs                        # ~ v4 → v5

src/
├── lib/tauri.ts                             # ~ playback and recent wrappers
├── lib/bindings/                            # ~ regenerated
├── components/AppShell.tsx                  # ~ renders PlayerView; page inert while open (R11)
├── components/ChannelDetailPanel.tsx        # ~ Play button and hint
└── features/
    ├── player/                              # +
    │   ├── PlayerView.tsx                   #   overlay, controls, keys, errors (contracts/ui.md)
    │   ├── playerStore.ts                   #   status machine, session, failure (data-model.md states)
    │   ├── engine.ts                        #   hls.js / native video wrapper, stall watchdog (R1, R9)
    │   └── *.test.tsx                       #
    ├── recent/RecentPage.tsx                # ~ replaces the placeholder (+ test)
    └── settings/
        ├── settingsRules.ts                 # ~ history hint removed; new keys
        └── SettingsPage.tsx                 # ~ "Delete playback history too?" dialog
```

**Structure Decision**: Same two-layer desktop layout as Phases 1–4. New Rust logic lives in a
Tauri-free `playback/` module beside `validation/` and `logos/`. The URI scheme handler in
`lib.rs` only adapts requests to `PlaybackService::serve`, as the logo scheme does in Phase 4.

## Complexity Tracking

No constitution violations; nothing to justify.

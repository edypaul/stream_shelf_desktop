# Implementation Plan: Home Screen

**Branch**: `008-home-screen` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/008-home-screen/spec.md`

## Summary

Replace the Phase 1 placeholder Home page, whose two sentences are wrong in 1.0.0, with the start
page from product spec §7.2: a hero (Continue watching, or a Featured Working channel), a status
line, and rows for Recently Played, My Playlists, News, Movies, Sports, Music, Kids and Recently
added, each with **See all**. One new read-only command, `get_home()`, builds the whole view
from existing tables under one lock, reusing Discover's card and Reliability order, Recently
Played's resolution and opaque IDs, and the playlists table. The frontend reuses the Discover
card, the detail panel, the player and the scan store. No schema change, no new setting, no new
network use.

## Technical Context

**Language/Version**: Rust stable 2024 edition (MSVC); TypeScript 5 (strict)

**Primary Dependencies**: Tauri 2, rusqlite, ts-rs; React 19, React Router, Zustand, Tailwind 4,
lucide-react. **No new dependencies.**

**Storage**: SQLite, schema v6, unchanged (data-model.md)

**Testing**: `cargo test` (unit tests in `db/home.rs`, integration tests in `tests/home.rs` with
the existing `bulk_library` fixture); Vitest with mockIPC and `renderRoute`

**Target Platform**: Windows 10/11 desktop (WebView2)

**Project Type**: Desktop app (Tauri: Rust backend + React frontend)

**Performance Goals**: `get_home()` under 150 ms release / 300 ms debug with 50,000 channels
(median of 5); Home on screen within 1 s (SC-001)

**Constraints**: no network except logos while that setting is on; no stream keys or addresses in
the view; 007 accessibility rules (keyboard, focus, contrast themes, 200% text, reduced motion)

**Scale/Scope**: up to 50,000 channels, 500 playlists, 200 history entries; 8 rows of at most 12
items

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | How this plan complies | Status |
|---|---|---|
| I. Lawful sources | Home only shows channels from sources the user added; no default catalog; nothing new is fetched | ✅ Pass |
| II. Untrusted input & least privilege | No new input, no new capability; the view carries IDs only, never stream addresses (FR-017) | ✅ Pass |
| III. Honest health | Genre rows and Featured use only Working/Unstable (Featured: Working only); every card shows its health and last check; banned words tested (SC-004); Not working channels stay reachable via "Show all channels" | ✅ Pass |
| IV. Tests alongside every unit | `db/home.rs` unit tests and `tests/home.rs` integration tests (states, each row's rules, no stream keys, speed); Vitest for states, wording, keyboard and no reshuffle | ✅ Pass |
| V. Layered architecture & typed contracts | Queries in `db/home.rs` (no Tauri types); command glue in `commands/home.rs`; `HomeView` exported with ts-rs; one bounded payload (≤ 8 rows × 12 items), no event added | ✅ Pass |
| VI. Local-first data & migrations | Reads local data only; no schema change, so no migration | ✅ Pass |
| VII. Responsive, incremental delivery | Read-only and fast (budgeted); Home never starts a check; mid-check health is patched in place without reloading | ✅ Pass |
| Platform & accessibility | Reuses accessible components; roving focus per row; no sideways scrolling; forced colours | ✅ Pass |
| Workflow gates | quickstart.md lists the gate and manual scenarios H1–H7; README, Help and product spec updated in the final phase | ✅ Pass |

**Post-design re-check (after Phase 1)**: still passing. The design adds one read-only command,
one Rust module pair, one store and a handful of components; nothing in Complexity Tracking.

## Project Structure

### Documentation (this feature)

```text
specs/008-home-screen/
├── plan.md              # This file
├── research.md          # Phase 0: decisions R1–R13
├── data-model.md        # Phase 1: HomeView and its parts (computed, not stored)
├── quickstart.md        # Phase 1: gate and manual scenarios H1–H7
├── contracts/
│   ├── commands.md      # get_home
│   └── ui.md            # states, hero, status line, rows, keyboard
├── checklists/
│   └── requirements.md  # spec quality checklist
└── tasks.md             # Phase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
src-tauri/
├── src/
│   ├── db/
│   │   ├── home.rs              # + HomeView queries: library counts, hero, rows (R1–R7)
│   │   ├── discover.rs          # ~ expose the Reliability order and card columns to home.rs
│   │   ├── playlists.rs         # + recent(conn, limit): newest-changed playlists (R6)
│   │   └── mod.rs               # ~ pub mod home
│   ├── models/
│   │   └── home.rs              # + HomeView, HomeState, LibrarySummary, HomeHero, HomeRow (ts-rs)
│   ├── state/
│   │   └── home.rs              # + AppState::home()
│   ├── commands/
│   │   └── home.rs              # + get_home
│   └── lib.rs                   # ~ register get_home
└── tests/
    └── home.rs                  # + integration tests and the 50,000-channel timing

src/
├── features/home/
│   ├── HomePage.tsx             # ~ replaces the placeholder: states, hero, status, rows
│   ├── HomeHero.tsx             # + Continue watching / Featured / none
│   ├── HomeStatus.tsx           # + status line (scan store for live state)
│   ├── HomeRow.tsx              # + a titled, wrapping list with See all and roving focus
│   ├── homeStore.ts             # + view, load(), live health via patchChannel
│   └── HomePage.test.tsx        # + states, rows, wording, keyboard, no reshuffle
├── stores/discoverStore.ts      # ~ showSorted(sort, health?) for See all (R10)
├── lib/tauri.ts                 # ~ getHome()
├── lib/bindings/                # ~ regenerated (HomeView and parts)
└── features/help/guideSections.tsx  # ~ Getting started mentions Home

README.md                        # ~ Home section
docs/StreamShelf_Product_Specification.md  # ~ §7.2 built; §13 note for 008
```

**Structure Decision**: the existing Tauri layout. Backend logic in `db/home.rs` with no Tauri
types (Principle V), a thin `state` method and command; frontend in `src/features/home/`,
reusing `ChannelCard`, `ChannelDetailPanel`, `HealthChip`, the player store and the scan store.

## Complexity Tracking

No constitution violations to justify.

# Implementation Plan: Desktop Foundation

**Branch**: `001-desktop-foundation` | **Date**: 2026-12-03 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/001-desktop-foundation/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow.

## Summary

Deliver the StreamShelf desktop shell on Windows: a Tauri 2 app with a dark, Netflix-inspired
React UI, eight-section keyboard-accessible navigation with empty states, a local SQLite data
store created and upgraded through embedded versioned migrations (all product tables created,
only `settings` used), a typed command bridge (`get_app_status`, `get_settings`,
`update_settings`, `reset_settings`) with Rust-generated TypeScript types, and a Settings screen
with auto-save, validation, restore-defaults, and About & diagnostics. Damaged or too-new
databases are detected before any write and reported on an error screen
([research.md](research.md) R4).

## Technical Context

**Language/Version**: Rust stable 1.100 (MSVC toolchain, edition 2021); TypeScript 5.x (strict)

**Primary Dependencies**: Backend — `tauri` 2.x, `tauri-plugin-single-instance`,
`tauri-plugin-log`, `rusqlite` (bundled), `rusqlite_migration`, `serde`/`serde_json`,
`thiserror`, `ts-rs`, `chrono`. Frontend — React (stable), Vite, Tailwind CSS v4,
Radix UI primitives, `lucide-react`, React Router (hash router), Zustand, `@tauri-apps/api` 2.x.

**Storage**: SQLite file `%APPDATA%\dev.streamshelf.desktop\streamshelf.db`, schema versioned by
`PRAGMA user_version` ([data-model.md](data-model.md))

**Testing**: `cargo test` (unit + integration in `src-tauri/tests/`); Vitest + jsdom + Testing
Library + user-event with `mockIPC`; ESLint (`typescript-eslint`, `jsx-a11y`, `react-hooks`);
`tsc --noEmit`; `cargo fmt`/`clippy -D warnings`

**Target Platform**: Windows 10 1809+ and Windows 11, x64, WebView2

**Project Type**: desktop-app (Tauri: Rust backend + React frontend in one repo)

**Performance Goals**: Main window with navigation visible ≤ 3 s warm start (SC-001); settings
save feedback perceived as immediate (< 200 ms)

**Constraints**: Offline-capable; no network access in this phase; minimum window 1024×640;
100–200% DPI; no writes to a database that failed verification; least-privilege capabilities

**Scale/Scope**: 8 routes, 4 commands, 8 tables, 1 migration, single local user

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Gate | Status |
|---|---|---|
| I. Lawful Sources | No discovery/crawling in this phase; `sources` table carries attribution + terms columns | ✅ Pass |
| II. Untrusted Input & Least Privilege | Capabilities limited to `core:default` + `log:default` (R14); no fs/shell/dialog/http; settings input validated in Rust; no URLs logged | ✅ Pass |
| III. Honest Health | `health_status` CHECK constraint defaults to `unknown`; nothing seeded as healthy | ✅ Pass |
| IV. Tests Alongside (NON-NEGOTIABLE) | Settings validation, repository, migrations (fresh/upgrade/too-new/corrupt) tested in Rust; shell, navigation, settings UI tested in Vitest; no live network | ✅ Pass |
| V. Layered Architecture & Typed Contracts | Domain/db modules free of Tauri types; commands are thin; ts-rs bindings + `src/lib/tauri.ts` only entry point; safe `AppError` | ✅ Pass |
| VI. Local-First & Migrations | SQLite only; migration `0001_initial` from day one; no telemetry; `original_name` column present; playlist entries have no channel FK | ✅ Pass |
| VII. Responsive, Incremental | Data store verified and migrated synchronously in Tauri `setup` before any command is served (fast at Phase 1 data sizes); frontend shows a loading state until `get_app_status` resolves; revisit startup cost in Phase 3 (research.md R4); Phase 1 scope only; no speculative abstractions | ✅ Pass |
| Tech constraints | Tauri 2, Rust MSVC, React+TS strict+Vite+Tailwind, one component library (Radix), Zustand; Netflix-inspired without its assets | ✅ Pass |
| Workflow gates | fmt, clippy, cargo test, lint, typecheck, vitest, `tauri dev` launch listed in [quickstart.md](quickstart.md); README updated | ✅ Pass |

**Post-design re-check (after Phase 1 artifacts)**: ✅ All gates still pass. New dependencies are
each justified in [research.md](research.md). No Complexity Tracking entries required.

## Project Structure

### Documentation (this feature)

```text
specs/001-desktop-foundation/
├── plan.md              # This file
├── research.md          # Phase 0 output
├── data-model.md        # Phase 1 output
├── quickstart.md        # Phase 1 output
├── contracts/
│   ├── commands.md      # Tauri command contract
│   └── ui-routes.md     # Routes, shell, settings UI contract
├── checklists/
│   └── requirements.md  # Spec quality checklist
└── tasks.md             # Phase 2 output (/speckit-tasks — not created here)
```

### Source Code (repository root)

```text
index.html
package.json
vite.config.ts
tsconfig.json
eslint.config.js
README.md

src/                                # React frontend
├── main.tsx
├── app/
│   ├── App.tsx                     # status gate: ErrorScreen vs AppShell
│   └── router.tsx                  # createHashRouter, 8 routes + redirect
├── components/
│   ├── AppShell.tsx                # layout: skip link, nav, <main>
│   ├── NavSidebar.tsx              # primary nav, arrow-key handling, active indicator
│   ├── EmptyState.tsx
│   ├── ErrorScreen.tsx
│   └── *.test.tsx
├── features/
│   ├── home/HomePage.tsx
│   ├── discover/DiscoverPage.tsx
│   ├── countries/CountriesPage.tsx
│   ├── languages/LanguagesPage.tsx
│   ├── genres/GenresPage.tsx
│   ├── playlists/PlaylistsPage.tsx
│   ├── recent/RecentPage.tsx
│   └── settings/
│       ├── SettingsPage.tsx
│       ├── SettingField.tsx
│       ├── AboutDiagnostics.tsx
│       ├── settingsRules.ts        # mirrored ranges for inline validation
│       └── *.test.tsx
├── lib/
│   ├── tauri.ts                    # typed invoke wrappers (only IPC entry point)
│   └── bindings/                   # generated by ts-rs (committed)
├── stores/
│   ├── appStatusStore.ts
│   └── settingsStore.ts
├── styles/index.css                # Tailwind + theme tokens
└── test/setup.ts                   # Vitest + Testing Library + mockIPC setup

src-tauri/
├── Cargo.toml
├── tauri.conf.json                 # identifier, window 1280×800 min 1024×640, dark bg
├── capabilities/default.json       # core:default, log:default only
├── src/
│   ├── main.rs
│   ├── lib.rs                      # builder, plugins, state, command registration
│   ├── errors.rs                   # AppError (code, message, field)
│   ├── state.rs                    # AppState { db: Mutex<Option<Connection>>, status }
│   ├── commands/
│   │   ├── mod.rs
│   │   ├── app.rs                  # get_app_status
│   │   └── settings.rs             # get/update/reset_settings
│   ├── db/
│   │   ├── mod.rs                  # open_verified(), migrations list
│   │   ├── migrations/0001_initial.sql
│   │   └── settings.rs             # settings repository
│   └── models/
│       ├── mod.rs
│       ├── settings.rs             # Settings, SettingsPatch, defaults, validate()
│       └── app_status.rs           # AppStatus, DataStoreState
└── tests/
    ├── migrations.rs               # fresh, upgrade, too-new untouched, corrupt untouched
    └── settings_repo.rs            # round trip, fallback, atomic update, reset
```

**Structure Decision**: Single Tauri repository following product spec §8: frontend in `src/`,
Rust backend in `src-tauri/`. Phase 1 creates only the modules it needs (`commands/app.rs`,
`commands/settings.rs`, `db/`, `models/`); `discovery/`, `validation/`, `player/`, and the
remaining command/model files are added by the phases that need them. Domain logic in
`models/` and `db/` does not import Tauri types so it is testable from `src-tauri/tests/`.
The Rust crate exposes a library (`streamshelf_lib`) for those integration tests.

## Complexity Tracking

No constitution violations; table intentionally empty.

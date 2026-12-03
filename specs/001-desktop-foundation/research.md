# Research: Desktop Foundation (001)

All Technical Context unknowns are resolved below. Exact package versions are resolved at
scaffold time to the latest stable release compatible with Tauri 2.x and recorded in the
committed lock files (`package-lock.json`, `src-tauri/Cargo.lock`).

## R1. Desktop shell framework

- **Decision**: Tauri 2 (stable 2.x), using the system WebView2 runtime on Windows.
- **Rationale**: Mandated by the product spec and constitution; small binaries, Rust backend,
  WebView2 is preinstalled on Windows 11 and on current Windows 10 builds (verified present on the
  dev machine).
- **Alternatives considered**: Electron (larger footprint, Node backend — rejected by spec).

## R2. Project scaffolding

- **Decision**: Generate with `npm create tauri-app@latest` (template: React + TypeScript, npm)
  into a temporary folder, then move `src/`, `src-tauri/`, `index.html`, `package.json`,
  `vite.config.ts`, `tsconfig*.json` into the repo root. Remove template demo code (`greet`).
- **Rationale**: The repo root already contains `docs/`, `specs/`, `.specify/`, `.claude/`;
  scaffolding into a temp dir avoids the generator refusing or clobbering a non-empty folder,
  while keeping the official, current Tauri/Vite wiring.
- **Alternatives considered**: Hand-writing configuration (error-prone, drifts from upstream).

## R3. SQLite access and migrations

- **Decision**: `rusqlite` with the `bundled` feature, plus `rusqlite_migration` with SQL files
  embedded via `include_str!` from `src-tauri/src/db/migrations/`. The schema version is SQLite's
  `PRAGMA user_version`, managed by `rusqlite_migration`.
- **Rationale**:
  - Bundled SQLite gives an identical engine on every Windows machine.
  - Synchronous API is simple to unit-test with in-memory databases; Phase 1 has no concurrency
    needs that justify an async driver.
  - `user_version` directly provides "schema version" for About & diagnostics (FR-024) and lets
    the app detect a database newer than it supports (FR-016) before writing anything.
  - Each migration runs in a transaction, so a failed upgrade leaves the previous state (FR-015).
- **Alternatives considered**:
  - `sqlx` — async + compile-time query checking requires a dev database / offline metadata;
    more machinery than needed now. Can be revisited if Phase 3 scan concurrency demands it.
  - `tauri-plugin-sql` — exposes SQL to the frontend, violating Principles II and V.

## R4. Protecting a damaged or newer database (FR-016, FR-017, SC-007)

- **Decision**: Startup open sequence, in order, **without any write until all checks pass**:
  1. If the file does not exist → create the data folder and a new database.
  2. Open the file; read `PRAGMA user_version`; if it is greater than the highest embedded
     migration → state `error` / code `data_store_too_new`; close; do not write.
  3. Run `PRAGMA quick_check`; any result other than `ok`, or an open/"not a database" error →
     state `error` / code `data_store_corrupt`; close; do not write.
  4. Only then set `PRAGMA journal_mode = WAL` and `PRAGMA foreign_keys = ON` and run pending
     migrations.
- **Rationale**: Setting WAL mode or running migrations writes to the file header; doing so only
  after verification guarantees the damaged file stays byte-for-byte unchanged.
- **Alternatives considered**: Auto-backup-and-recreate (violates FR-017; may be offered later as
  an explicit user action).

## R5. Typed frontend/backend bridge

- **Decision**: Rust model types derive `serde` (camelCase) and `ts-rs::TS`; `cargo test`
  exports TypeScript definitions to `src/lib/bindings/`. `src/lib/tauri.ts` contains thin, typed
  wrapper functions around `invoke` for each command. A Rust test fails if the committed bindings
  are out of date (export-and-diff check in CI/local quality gate).
- **Rationale**: Single source of truth for payload types (Principle V); `ts-rs` is mature and
  independent of Tauri's release cadence. With only four commands in this phase, hand-written
  wrappers are trivial and readable.
- **Alternatives considered**: `tauri-specta` (also generates command wrappers; acceptable, but
  ties the build to its release cycle — revisit when the command count grows in Phase 4);
  hand-written TS types (drift risk).

## R6. Error model at the command boundary

- **Decision**: `thiserror`-based `AppError` enum in `errors.rs`, serialized to the frontend as
  `{ code: string, message: string, field?: SettingKey }` (see contracts/commands.md). Codes in this phase: `validation`,
  `data_store_unavailable`, `internal`. Messages are plain language; internal details go only to
  the log (FR-026).
- **Rationale**: Stable machine-readable codes let the UI choose behavior; safe messages satisfy
  the constitution.

## R7. Settings storage and validation

- **Decision**: `settings` table as key/value (`key` TEXT PK, `value` TEXT JSON). The Rust
  `Settings` struct is the single source of truth for defaults and ranges. Updates validate the
  full resulting settings object, then write all changed keys in **one transaction** (FR-023).
  On read, a missing or invalid stored value falls back to that key's default (edge case).
  The frontend mirrors ranges for immediate inline feedback, but the backend re-validates.
- **Rationale**: Key/value lets later phases add settings via migrations without reshaping the
  table; per-key fallback isolates hand-edited bad values.
- **Alternatives considered**: Single JSON blob row (one bad field would invalidate all);
  `tauri-plugin-store` JSON file (second persistence mechanism; constitution wants SQLite).

## R8. Data folder location

- **Decision**: Tauri's `app_data_dir()` → `%APPDATA%\<identifier>\streamshelf.db`, with bundle
  identifier `dev.streamshelf.desktop`. Logs go to Tauri's `app_log_dir()`.
- **Rationale**: Per-user, writable, standard Windows location; no admin rights needed (FR-012).

## R9. Single instance (FR-011)

- **Decision**: `tauri-plugin-single-instance`; on second launch, unminimize and focus the
  existing main window.
- **Rationale**: Official plugin; prevents two processes writing the same database.

## R10. Logging

- **Decision**: `tauri-plugin-log` writing to the app log folder and stdout in dev, level
  `info` (release) / `debug` (dev). No URLs are logged in this phase.
- **Rationale**: Official plugin, minimal setup; establishes the diagnostics location for later.

## R11. Frontend stack

- **Decision**:
  - React (current stable) + TypeScript `strict` + Vite.
  - Tailwind CSS v4 via `@tailwindcss/vite`; design tokens (colors, radii, focus ring) as CSS
    theme variables; `motion-safe:` / `motion-reduce:` variants for FR-010.
  - Radix UI primitives for accessible widgets (Switch, AlertDialog for "Restore defaults",
    Tooltip if needed). `lucide-react` icons with `aria-label`/visually hidden text.
  - React Router with a **hash router** (`createHashRouter`) so reloads of deep routes work in
    the packaged app without server-side fallback.
  - Zustand for app status and settings state.
- **Rationale**: Matches product spec §8; Radix gives keyboard/ARIA behavior for free; hash
  routing is the low-risk choice for a file-served desktop app.
- **Alternatives considered**: TanStack Query — not needed for four simple commands (spec says
  "only if it adds value"); shadcn/ui — builds on Radix, acceptable later, but adds generated
  component code now.

## R12. Testing

- **Decision**:
  - Rust: unit tests in-module (`settings` validation, defaults, fallback); integration tests in
    `src-tauri/tests/` for migrations (fresh DB, upgrade path, too-new DB untouched, corrupt file
    untouched byte-for-byte) and settings repository (round trip, atomic update).
  - Frontend: Vitest + jsdom + Testing Library + `@testing-library/user-event`; Tauri IPC mocked
    with `mockIPC` from `@tauri-apps/api/mocks`. Covers navigation (mouse + keyboard), active
    state, empty states, settings validation/persistence calls, restore defaults, error screen.
  - Lint: ESLint flat config + `typescript-eslint` + `eslint-plugin-jsx-a11y` +
    `eslint-plugin-react-hooks`. Formatting: Prettier.
- **Rationale**: Constitution Principle IV; no live network in tests.

## R13. Window and DPI configuration

- **Decision**: `tauri.conf.json` main window: default 1280×800, `minWidth` 1024,
  `minHeight` 640, centered, dark background color set to avoid a white flash on startup.
  Rely on WebView2 per-monitor DPI awareness (default in Tauri on Windows).
- **Rationale**: FR-009 and SC-001/SC-006.

## R14. Tauri capabilities (Principle II)

- **Decision**: `capabilities/default.json` for window `main` grants only `core:default` and
  `log:default`. No `fs`, `shell`, `dialog`, `http`, or `opener` permissions in this phase.
- **Rationale**: Least privilege; later phases add `dialog` (import/export) explicitly.

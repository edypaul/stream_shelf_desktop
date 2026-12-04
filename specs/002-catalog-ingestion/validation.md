# Validation: Catalog Ingestion (002)

Date: 2026-12-03 · Machine: Windows 10 Home 19045, Rust (MSVC), Node 24

## Automated quality gate (T048)

| Check | Result |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --all-targets -- -D warnings` | PASS |
| `cargo test` | PASS — 134 tests (91 unit, 17 catalog import, 14 migrations, 6 settings repository, 6 sources repository) |
| Bindings unchanged after `cargo test`; no `src-tauri/bindings/` | PASS |
| `npm run lint` (ESLint + jsx-a11y) | PASS |
| `npm run typecheck` | PASS |
| `npm test` (Vitest) | PASS — 49 tests in 8 files |
| `npm run build` | PASS |

Performance measured by the automated tests:

| Measure | Target | Release build | Debug build |
|---|---|---|---|
| Import 10,000 entries (SC-002) | < 5 s | 0.83 s | 4.3–4.6 s |
| One 200-row page from 50,000 channels (SC-008) | < 250 ms | 11–22 ms | 23–45 ms |

The 5 s limit is asserted in release builds (`cargo test --release`). Debug builds use a 15 s
limit, because unoptimized code is close to 5 s and failed once when the machine was busy.

## Accessibility and contrast review (T047)

No new theme tokens were needed. All new text uses existing tokens on `bg` / `surface` /
`surface-2`, whose ratios are recorded in `src/styles/index.css`:

- Badges and chips are text plus a border (`text` 14.30:1 or `muted` 6.79:1 at worst), never
  color alone. The health chip is neutral ("Not checked yet").
- Alerts reuse `danger` (≥ 7.01:1). Primary buttons use `accent-button` with white text (5.09:1).
- Accessible names: the switch is named "Use this source <name>", rename is "Rename <name>",
  every dialog has a title and description, the channel list is "Channels in <source>", and
  each source row is named by its heading.
- Keyboard: the channel list uses a roving tabindex (one Tab stop; arrows, Home, End, Enter).
  Closing the detail panel returns focus to the row that opened it.

## Manual scenarios (T049) — quickstart.md C1–C14

Fill in on Windows after trying the running app (`npm run tauri dev`). Automated coverage is
noted where it exists.

| # | Scenario | Result | Notes |
|---|---|---|---|
| C1 | Empty state | | Covered by `SourcesSection.test.tsx` |
| C2 | Import reference file | | Covered by `catalog_import.rs` (`reference_fixture_matches_expected`) |
| C3 | Cancel picker | | Covered by `SourcesSection.test.tsx`; native picker needs a human |
| C4 | Rejected files | | Covered by `catalog_import.rs` rejection tests |
| C5 | Clean names and details | | Covered by `name_cases.tsv`, `SourceChannelsPage.test.tsx` |
| C6 | Update from identical file | | Covered by `catalog_import.rs` |
| C7 | Update from v2 | | Covered by `catalog_import.rs` |
| C8 | Switch off and on | | Covered by `SourceRow.test.tsx`, `sources_repo.rs` |
| C9 | Remove | | Covered by `SourceRow.test.tsx`, `sources_repo.rs` |
| C10 | Performance | | Release build timing needs a human |
| C11 | Logs | | Covered by `logs_contain_no_urls_or_paths` |
| C12 | Upgrade from Phase 1 | | Covered by `phase1_database_upgrades_to_v2_keeping_settings` |
| C13 | Keyboard and screen reader | | Narrator needs a human |
| C14 | Rename | | Covered by `SourceRow.test.tsx` |

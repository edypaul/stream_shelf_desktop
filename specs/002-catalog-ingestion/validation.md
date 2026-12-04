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

Run on Windows on 2026-12-04 with `npm run tauri dev`. All 14 scenarios PASS.

| # | Scenario | Result | Notes |
|---|---|---|---|
| C1 | Empty state | PASS | Empty-state text and only Add shown. Also covered by `SourcesSection.test.tsx` |
| C2 | Import reference file | PASS | Report matched the expected file: 11 added, 1 combined, 10 skipped (2/4/1/1/2), 1 character replaced |
| C3 | Cancel picker | PASS | Closing the native picker left the dialog open with no message |
| C4 | Rejected files | PASS | `.bin` renamed to `.m3u` and an empty `.m3u` both rejected as not a playlist (intended: no `#EXTM3U` header or entries); 50,001 entries rejected as too many |
| C5 | Clean names and details | PASS | Names, badges, notes, country, languages and genres as expected; "Not checked yet" and no Play control. Plain "CNN" (line 45) showed host `https://other.example.com` with the path removed |
| C6 | Update from identical file | PASS | 0 added, 0 updated, 11 unchanged, 0 removed |
| C7 | Update from v2 | PASS | 2 added, 1 updated, 9 unchanged, 1 removed; 12 channels |
| C8 | Switch off and on | PASS | Off showed "Off: channels kept" with View channels disabled; on restored the count without re-importing |
| C9 | Remove | PASS | Focus started on Cancel; Cancel changed nothing; Remove took the row out |
| C10 | Performance | PASS | 10,000 entries imported while navigating; 50,000-channel list opened and scrolled smoothly |
| C11 | Logs | PASS | Import lines hold only extension, counts and reasons; no URLs, query strings or paths. The SQL schema dump at DEBUG level is from the first Phase 1 launch and contains no user data |
| C12 | Upgrade from Phase 1 | PASS | Phase 1 data folder opened normally; About shows "2 (supports up to 2)". Also covered by `phase1_database_upgrades_to_v2_keeping_settings` |
| C13 | Keyboard and screen reader | PASS | All controls reachable and labelled with Narrator; import result announced |
| C14 | Rename | PASS | Empty and 81-character names showed the inline error and were not saved; "My news" saved |

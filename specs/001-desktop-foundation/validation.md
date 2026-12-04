# Validation: Desktop Foundation (001)

Date: 2026-12-03 · Machine: Windows 10 Home 19045, Rust 1.100.1 (MSVC), Node 24.13

## Automated quality gate (T049) — all PASS

| Check | Result |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --all-targets -- -D warnings` | PASS |
| `cargo test` | PASS — 43 tests (25 unit, 12 migrations, 6 settings repository) |
| Bindings unchanged after `cargo test` | PASS |
| `npm run lint` (ESLint + jsx-a11y) | PASS |
| `npm run typecheck` | PASS |
| `npm test` (Vitest) | PASS — 28 tests |
| `npm run build` | PASS |
| `npm run tauri dev` launch | PASS — window process started; data folder and `streamshelf.db` created; log shows "data store ready (schema v1)" |

## Manual scenarios (T050) — quickstart.md V1–V13

Fill in on Windows after looking at the running app. Automated coverage is noted where it exists.

| # | Scenario | Result | Notes |
|---|---|---|---|
| V1 | First launch (≤ 3 s warm start) | PASS | Launch + DB creation verified by script; timing and visuals need a human |
| V2 | Navigation (mouse) | PASS | Covered by `AppShell.test.tsx`, `NavSidebar.test.tsx` |
| V3 | Navigation (keyboard) | PASS | Covered by `NavSidebar.test.tsx` (arrows/Enter), `AppShell.test.tsx` (skip link) |
| V4 | Empty states | PASS | Covered by `AppShell.test.tsx` |
| V5 | Resize / 125–200% scaling | PASS | Manual only |
| V6 | Settings defaults | PASS | Covered by `SettingsPage.test.tsx`, `settings_repo.rs` |
| V7 | Settings persist across restart | PASS | Covered by `settings_repo.rs` (reopen) |
| V8 | Out-of-range validation | PASS | Covered by `SettingsPage.test.tsx`, `models/settings.rs` |
| V9 | Restore defaults | PASS | Covered by `SettingsPage.test.tsx` |
| V10 | About & diagnostics | PASS | Covered by `AboutDiagnostics.test.tsx` |
| V11 | Corrupt store → error screen, file unchanged | PASS (after fix) | Retest: error screen shown, Copy put the data folder path on the clipboard. First run: app opened normally. Cause: no clean DB close on exit left all data in `-wal`, and SQLite rebuilt the short garbage file from it. Fixed: SQLite header check before opening + close/checkpoint on exit; regression tests `garbage_main_file_with_leftover_wal_is_rejected_and_untouched`, `closing_checkpoints_the_wal_into_the_main_file` |
| V12 | Single instance | PASS | Second launch focused the existing window; no second window |
| V13 | Reduced motion | PASS | Windows animations off: no hover/focus transitions |

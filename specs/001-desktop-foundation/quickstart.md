# Quickstart & Validation: Desktop Foundation (001)

## Prerequisites (Windows 10 1809+ / 11)

- Node.js 20+ and npm
- Rust stable, MSVC toolchain (`rustup default stable-msvc`), with `clippy` and `rustfmt`
- Visual Studio 2022 Build Tools with "Desktop development with C++"
- WebView2 runtime (preinstalled on Windows 11)

## Setup & run

```powershell
npm install
npm run tauri dev
```

## Quality gate (must all pass before the phase is done)

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run lint
npm run typecheck
npm test
```

`cargo test` also regenerates `src/lib/bindings/`; `git status` must show no changes afterwards.

## Validation scenarios

Data folder: `%APPDATA%\dev.streamshelf.desktop\` (shown in Settings → About & diagnostics).

| # | Scenario | Steps | Expected | Covers |
|---|---|---|---|---|
| V1 | First launch | Delete the data folder; `npm run tauri dev` | Window opens on Home within ~3 s, dark theme, 8 nav entries; data folder + `streamshelf.db` created | US1-1, FR-013, SC-001 |
| V2 | Navigation (mouse) | Click each nav entry | Section shown; active entry marked with bar + bold | US1-2, FR-004 |
| V3 | Navigation (keyboard) | Tab to nav, use ↑/↓ and Enter through all 8 | Every section reachable; focus ring always visible | US1-3, SC-002 |
| V4 | Empty states | Open Discover … Recently Played | Explanatory empty state, no blank screen | US1-4, FR-005 |
| V5 | Resize / scaling | Shrink to minimum; set Windows scaling 125/150/200% | No clipped or overlapping nav | US1-5, SC-006 |
| V6 | Defaults | Fresh data folder → Settings | Values match [data-model.md](data-model.md) defaults | US2-1 |
| V7 | Persist | Change all five settings; quit; relaunch | All values retained | US2-3, SC-003 |
| V8 | Validation | Enter timeout `0`, TTL `500` | Inline range message; value not saved | US2-4, SC-005 |
| V9 | Restore defaults | Click Restore defaults → confirm | All defaults; persisted after relaunch | US2-5 |
| V10 | Diagnostics | Settings → About & diagnostics | Version, "Ready", schema version, data folder path | US3-1 |
| V11 | Corrupt store | Quit; `Set-Content "$env:APPDATA\dev.streamshelf.desktop\streamshelf.db" "garbage"`; record `Get-FileHash`; relaunch | Error screen with path; hash unchanged after quitting | US3-3, SC-007 |
| V12 | Single instance | With app running, launch again | Existing window focused; no second window | FR-011 |
| V13 | Reduced motion | Windows → Accessibility → Visual effects → Animation off | No hover/focus animations | FR-010 |

Upgrade (US3-2, SC-004) and "too new" (FR-016) scenarios are covered by Rust integration tests
in `src-tauri/tests/migrations.rs`; see [contracts/commands.md](contracts/commands.md).

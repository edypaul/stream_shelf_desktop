# Quickstart & Validation: Channel Playback (005)

## Automated quality gate

Run these from the repo root. All must pass before the phase is reviewed:

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npx prettier --check src
npm run check          # lint + typecheck + vitest
npm run build
git status --short src/lib/bindings     # must be empty after cargo test
```

- **No internet**: automated tests use local `wiremock` servers and fixtures only; none contacts
  the internet (research.md R14).
- **Capabilities**: Tauri capabilities stay `core:default` and `log:default`.
- **CSP**: changes only as in research.md R7.

| Requirement | Covered by |
|---|---|
| FR-003 HLS chain (master → media → segments, AES-128 keys, init maps) | `tests/playback.rs::hls_chain_plays_through_the_gateway`; rewriting unit tests in `playback/rewrite.rs` |
| FR-003 progressive MP4/WebM by range | `playback.rs::progressive_ranges_are_partial_chunks` |
| FR-005, FR-006, SC-004 (one session; stop cuts traffic ≤ 2 s) | `playback.rs::new_start_stops_old_session`, `stop_cancels_in_flight_requests` |
| FR-009 reasons, SC-002 | `playback.rs` one case per reason (unsupported DASH, raw TS, HTML; protected; refused 403; not found 404; no answer; blocked address) + Vitest `PlayerView.test.tsx` messages |
| FR-010 15 s start limit, FR-011 single reconnect | Vitest with fake timers (`PlayerView.test.tsx`) |
| FR-014, SC-005 (no local or private requests, also after redirects) | `playback.rs::private_address_blocked`, `redirect_to_private_blocked`, `unknown_resource_is_404` |
| FR-015, SC-006 (hosts only in logs) | `playback.rs::logs_contain_hosts_only` |
| FR-016 (scans and playback independent) | `playback.rs::scan_does_not_delay_segments`, `playback_does_not_touch_scans` |
| FR-017 (health untouched) | `playback.rs::playback_never_changes_health` |
| FR-018–FR-021, SC-008 (history) | `playback.rs::history_only_with_setting_on`, `history_keeps_unavailable_entries`; Vitest `RecentPage.test.tsx`, Settings dialog test |
| FR-007 volume and mute remembered | `settings_repo.rs` ranges; Vitest player test |
| FR-022, FR-023, SC-007 (keyboard, names, reduced motion) | Vitest `PlayerView.test.tsx` keys, roles and reduced motion; contrast by review (T052) |
| v4 → v5 upgrade | `tests/migrations.rs::phase4_database_upgrades_to_v5` |

Real playback (SC-001), a scan during playback (SC-003) and screen-reader use are manual only
(M1–M10 below). jsdom has no media pipeline, so automated tests cannot play video.

## Manual test material

- **A working test stream**: Apple's public HLS example (in `docs/samples/health_samples.m3u` and
  `discover_samples.m3u`).
- **Failing cases**: a small local playlist file (not committed) with:
  - a DASH manifest address
  - a protected HLS example, if one is available to the tester
  - a `.invalid` host
  - `http://192.168.1.1/live.m3u8`
  - a web page
  - a missing file on a public server
- **Large library**: `docs/samples/scan_load_10k.m3u` (not committed) for a long scan during
  playback.

## Manual scenarios

Run with `npm run tauri dev` on Windows 10 or 11. Record results in `validation.md`.

| # | Scenario | Steps | Expected | Covers |
|---|---|---|---|---|
| M1 | Upgrade | Start on the Phase 4 database | Opens normally; About shows "5 (supports up to 5)"; data kept | migration |
| M2 | Play | Discover → Apple HLS example → Play, 10 times (close in between) | Picture and sound within 5 s every time; name, health chip, LIVE shown | FR-003, FR-004, SC-001 |
| M3 | Controls | Pause/play, volume, mute, full screen on/off, close, with mouse and with keys (Space, M, Up/Down, F, Escape) | All work; volume and mute remembered after closing and after restarting the app | FR-004, FR-007, FR-022 |
| M4 | Return | Search + filters + scroll, open details, Play, Close | Same Discover state; detail panel still open; focus on Play | FR-006 |
| M5 | Switch and window | Play one channel, close, play another; then start a second Play from Recently Played while one plays. While playing, minimize the window for 30 s and restore it. While playing, turn off the channel's source in Settings, then close the player | Never two streams; the log shows stopped then started. Sound continues while minimized and the live picture shows on restore. Playback continues after the source is turned off; after closing, Play is no longer offered for that channel | FR-005, edge cases |
| M6 | Errors | Play each failing case | Each shows its message within 15 s; the private address shows its message at once and the log has no request to it; Check again works | FR-009, FR-010, FR-014, SC-002, SC-005 |
| M7 | Stall | While playing, turn Wi-Fi off for 20 s | "Reconnecting…" once, then "No internet connection" (or the stream resumes if Wi-Fi returns first); health unchanged | FR-011, offline |
| M8 | Scan during playback | Turn on scan_load_10k, play Apple's stream, Check all anyway, watch for 5 minutes | Playback never stops; the scan progresses; Stop works | FR-016, SC-003 |
| M9 | Recently Played | Play 3 channels; open Recently Played; play one again; turn off its source; Clear history; turn the setting off with history present | Newest first, each once; moved to top; "No longer available"; cleared; the delete question appears; nothing recorded while off | FR-018–FR-021, SC-008 |
| M10 | Logs and keyboard with Narrator | Do M2–M6 with the keyboard only and Narrator on; read the log | Every control named and announced; errors announced once; log lines show hosts only, no paths or queries | FR-015, FR-022, SC-006, SC-007 |

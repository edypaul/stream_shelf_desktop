# Validation: Channel Playback (005)

Date: 2026-12-05 · Machine: Windows 10 Home 19045, Rust (MSVC), Node 24

## Automated quality gate (T053)

| Check | Result |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --all-targets -- -D warnings` | PASS |
| `cargo test` | PASS: 451 tests (264 unit, 17 catalog import, 8 channel health queries, 30 discover, 11 logos, 18 migrations, 21 playback, 32 scan lifecycle, 9 settings repository, 6 sources repository, 25 stream checks, 10 web catalogs) |
| Bindings unchanged after `cargo test`; no `src-tauri/bindings/` | PASS (58 files in `src/lib/bindings/`, `git status` clean) |
| Tauri capabilities | PASS: still only `core:default` and `log:default`; full screen is set from Rust (research.md R10) |
| `npx prettier --check src` | PASS |
| `npm run lint` (ESLint + jsx-a11y) | PASS |
| `npm run typecheck` | PASS |
| `npm test` (Vitest) | PASS: 200 tests in 23 files |
| `npm run build` | PASS, with no chunk-size warning: hls.js is loaded on first HLS playback as its own chunk (about 580 kB); the main bundle is about 520 kB. The warning limit is 600 kB (`vite.config.ts`) |

No automated test contacts the internet. The playback tests use local `wiremock` servers and
`NetPolicy::for_tests`, which maps fake `*.test` names to the loopback address and
`private.test` to a private address. The test policy allows loopback because the mock servers
live there; production blocks it too.

Criteria covered by the automated tests:

| Measure | Test | Result |
|---|---|---|
| HLS through the gateway: master, variants, segments, AES-128 key, init map, relative and absolute addresses | `hls_chain_plays_through_the_gateway`, `first_playlist_is_not_fetched_twice` | PASS |
| MP4/WebM as 4 MB ranges | `progressive_ranges_are_partial_chunks` | PASS |
| One playback at a time; stopping ends in-flight requests (FR-005, SC-004) | `new_start_stops_old_session`, `stop_cancels_in_flight_requests` | PASS |
| Only app origins, GET only, unknown resources 404 (R7) | `cors_only_for_app_origins`, `non_get_is_405`, `unknown_resource_is_404` | PASS |
| Each failure reason from the first answer (SC-002) | `each_failure_reason_from_the_first_answer`, `a_server_that_never_answers_ends_within_the_timeout`, `detect.rs` unit tests | PASS |
| No request to private addresses, also after redirects (SC-005) | `private_address_blocked`, `redirect_to_private_blocked` | PASS |
| Failures later in playback (R8) | `drm_key_in_later_playlist_is_403`, `segment_404_is_recorded`, `unreachable_requests_after_the_reconnect_read_as_offline` | PASS |
| Scans neither delay nor are touched by playback (FR-016) | `scan_does_not_delay_segments`, `playback_does_not_touch_scans` | PASS |
| Playback never changes health (FR-017) | `playback_never_changes_health` | PASS |
| Hosts only in logs (SC-006) | `logs_contain_hosts_only` | PASS |
| History only while on; unavailable entries kept (SC-008, FR-021) | `history_only_with_setting_on`, `history_keeps_unavailable_entries`, `db::history` unit tests | PASS |
| 15 s start limit, one reconnect after an 8 s stall, offline (FR-010, FR-011) | `PlayerView.test.tsx` "PlayerView errors" | PASS |
| Player keys, focus trap, focus return, inert page, reduced motion (FR-006, FR-022, FR-023) | `PlayerView.test.tsx` | PASS |

## Accessibility and wording review (T052, FR-013, FR-022, FR-023)

Ratios are WCAG 2.x against the tokens in `src/styles/index.css` (`bg` #0b0b0d, `surface`
#16161a, `surface-2` #212128) and the player's black background.

| Element | Colours | Lowest contrast | Notes |
|---|---|---|---|
| Player name, controls, LIVE badge | white on black | 21:1 | LIVE is text in an outlined badge, not colour alone |
| Player bars over the video | white on a black/80 gradient | depends on the picture | the bars sit on an 80 % black gradient at the edges |
| Health chip in the player | Phase 3 chip colours on black | above their 6.79:1 on `bg` | icon and words |
| Error panel message and actions | white on neutral-900 | 17.9:1 | advice white/80: 11.7:1; `role="alert"`, focus on the first action |
| **Play** in the detail panel | `on-accent` on `accent-button` | 5.09:1 | **fixed**: it was white on `accent` (3.95:1) |
| Recently Played rows | `text` / `muted` on `surface` | 7.66:1 | the health chip and "Played … ago" are text |
| Unavailable Recently Played rows | name in `muted` on `surface`; logo at 60 % | 7.66:1 | **changed**: dimming the whole row to 60 % (contracts/ui.md) put the text near 3.4:1, so only the logo is dimmed and the name is muted; "No longer available" says it in words |
| Clear history and Delete buttons | `danger` on `surface-2` | 7.01:1 | `alertdialog` with Cancel focused first |

- **Colour alone**: player states are spoken and shown as text ("Starting…", "Reconnecting…",
  "Sound only", the error message); health uses the Phase 3 chip with words; LIVE is a word.
- **Reduced motion**: the player's spinner does not spin and its controls show and hide without
  a fade (`PlayerView.test.tsx` "respects reduced motion"); other new animations use `motion-safe:`.
- **Wording**: no new text says "guaranteed", "broken", "dead", "online" or "live and working";
  "LIVE" only labels a live stream. "No internet connection" names the device's state, not the
  channel's.

## Manual scenarios (T054)

Run with `npm run tauri dev` on Windows 10 or 11. Scenarios, steps and test material are in
[quickstart.md](quickstart.md). Record each result as PASS or FAIL with notes; findings get IDs
M1, M2, … as in earlier phases.

| # | Scenario | Steps | Expected | Result | Notes |
|---|---|---|---|---|---|
| M1 | Upgrade | Start on the Phase 4 database (back up `%APPDATA%\dev.streamshelf.desktop` first) | Opens normally; About shows "5 (supports up to 5)"; data kept | | |
| M2 | Play | Discover → Apple HLS example → Play, 10 times (close in between) | Picture and sound within 5 s every time; name, health chip, LIVE shown | | |
| M3 | Controls | Pause/play, volume, mute, full screen on/off, close, with mouse and with keys (Space, M, Up/Down, F, Escape) | All work; volume and mute remembered after closing and after restarting the app | | |
| M4 | Return | Search + filters + scroll, open details, Play, Close | Same Discover state; detail panel still open; focus on Play | | |
| M5a | Switch | Play one channel, close, play another; then start a second Play from Recently Played while one plays | Never two streams; the log shows stopped then started | | |
| M5b | Minimize | While playing, minimize the window for 30 s and restore it | Sound continues while minimized; the live picture shows on restore | | |
| M5c | Source removed | While playing, turn off the channel's source in Settings, then close the player | Playback continues after the source is turned off; after closing, Play is no longer offered for that channel | | |
| M6 | Errors | Play each failing case (DASH, protected HLS if available, `.invalid` host, `http://192.168.1.1/live.m3u8`, a web page, a missing file) | Each shows its message within 15 s; the private address shows its message at once and the log has no request to it; Check again works | | |
| M7 | Stall | While playing, turn Wi-Fi off for 20 s | "Reconnecting…" once, then "No internet connection" (or the stream resumes if Wi-Fi returns first); health unchanged | | |
| M8 | Scan during playback | Turn on scan_load_10k, play Apple's stream, Check all anyway, watch for 5 minutes | Playback never stops; the scan progresses; Stop works | | |
| M9 | Recently Played | Play 3 channels; open Recently Played; play one again; turn off its source; Clear history; turn the setting off with history present | Newest first, each once; moved to top; "No longer available"; cleared; the delete question appears; nothing recorded while off | | |
| M10 | Logs and keyboard with Narrator | Do M2–M6 with the keyboard only and Narrator on; read the log | Every control named and announced; errors announced once; log lines show hosts only, no paths or queries | | |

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
| `npm test` (Vitest) | PASS: 201 tests in 23 files (200 at the gate; one added for F1 after the manual run, and the F1 and O1 checks added to existing tests); lint, typecheck, Prettier and build rerun clean |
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
| M1 | Upgrade | Start on the Phase 4 database (back up `%APPDATA%\dev.streamshelf.desktop` first) | Opens normally; About shows "5 (supports up to 5)"; data kept | PASS | The upgrade had already run during development, the first time a Phase 5 build started: log `Database migrated to version 5` at 01:28:01 (log time), after launches reading `schema v4`. No Phase 4 copy was kept, so it was not repeated. Data kept: the scan just before (v4) and just after (v5) both covered "of 10067 stream(s)", and the interrupted scan resumed where it stopped. Database afterwards: 8 sources (all on), 10,080 channels, 10,067 primary, settings unchanged, `playback_history` empty. Backed up to `%APPDATA%\dev.streamshelf.desktop.phase5-backup` (integrity ok). Restarted on the committed build: About shows "5 (supports up to 5)", Discover normal, no migration on that launch |
| M2 | Play | Discover → Apple HLS example → Play, 10 times (close in between) | Picture and sound within 5 s every time; name, health chip, LIVE shown | PASS | 10 of 10 showed picture and sound within 5 s; name, health chip with check time and LIVE shown each time. A startup scan was running meanwhile. Log: 12 `playback started host=devstreaming-cdn.apple.com kind=hls` / `playback stopped … secs=2–75` pairs, never overlapping; no line with a path or query; no warnings or errors. `playback_history`: one row for the stream, at the last play. The channel's health and check time unchanged (FR-017) |
| M3 | Controls | Pause/play, volume, mute, full screen on/off, close, with mouse and with keys (Space, M, Up/Down, F, Escape) | All work; volume and mute remembered after closing and after restarting the app | PASS | Every control worked with the mouse and with the keys, including Escape leaving full screen first and then closing, and the controls hiding after 3 s. Volume and mute were remembered after closing and after a restart (log `data store ready` at 04:29:05, then Play). Stored afterwards: `player_volume` 20, `player_muted` true; the tester judged the slider at about 30 %, see O1. Log: 7 more play/stop pairs, hosts only, no warnings or errors |
| M4 | Return | Search + filters + scroll, open details, Play, Close | Same Discover state; detail panel still open; focus on Play | PASS | With a search, filters, a sort and the grid scrolled, Play then Close returned to the open detail panel with focus on Play; closing the panel showed Discover unchanged (search, chips, sort, cards, scroll) |
| M5a | Switch | Play one channel, close, play another; then start a second Play from Recently Played while one plays | Never two streams; the log shows stopped then started | PASS | Played Euronews, then France 24, then Euronews again from Recently Played (France 24 listed first, Euronews moved to the top after it played). A second Play while one plays cannot be started: the player covers the window and the page behind it is inert; clicks and Tab reached nothing behind it (D1). Log: each `playback stopped` before the next `playback started`, never overlapping; hosts only |
| M5b | Minimize | While playing, minimize the window for 30 s and restore it | Sound continues while minimized; the live picture shows on restore | PASS | France 24: sound continued for about 30 s minimized; on restore the picture was moving at the live point. No reconnect or error in the log |
| M5c | Source removed | While playing, turn off the channel's source in Settings, then close the player | Playback continues after the source is turned off; after closing, Play is no longer offered for that channel | N/A | Cannot be done as written: Settings cannot be reached while the player is open (inert page), so a source cannot change during playback from the app (D1). A channel whose source is turned off afterwards is covered by M9 ("No longer available") and by `history_keeps_unavailable_entries` |
| M6 | Errors | Play each failing case (DASH, protected HLS if available, `.invalid` host, `http://192.168.1.1/live.m3u8`, a web page, a missing file) | Each shows its message within 15 s; the private address shows its message at once and the log has no request to it; Check again works | PASS | Playlist `docs/samples/m6_failures.m3u` (not committed): plain DASH (dash.akamaized.net), Widevine DASH (storage.googleapis.com), a web page (example.com), a 404 (storage.googleapis.com), a 403 (httpbin.org), a `.invalid` host, `192.168.1.1`, and a rangeable MP4 (test-videos.co.uk). Each failing case showed its contracts/ui.md message and actions within 15 s; the private address failed at once; the MP4 played as `progressive`. Log: `playback failed host=… reason=` unsupported, protected, not_found, refused, no_answer and blocked_address as expected; the only line naming 192.168.1.1 is that failure, with no connection attempt (SC-005); hosts only, no paths or queries (SC-006). The channels stayed Not checked yet after failing (FR-017). Check again on M6 Missing file showed "Checked just now: Not working" and stored it (log `check again: host=storage.googleapis.com result=Unavailable reason=not_found`) |
| M7 | Stall | While playing, turn Wi-Fi off for 20 s | "Reconnecting…" once, then "No internet connection" (or the stream resumes if Wi-Fi returns first); health unchanged | PASS | Apple HLS example with Wi-Fi off for about 20 s: "Reconnecting…" appeared once, then "No internet connection" with Try again and Close; with Wi-Fi back, Try again played the stream again. Log: started at 04:55:07; 8 `stream request refused host=devstreaming-cdn.apple.com reason=no_answer` lines, hosts only; stopped (secs=73); a new start at 04:56:21 for Try again; no overlap. Health afterwards: still Working, checked 00:23:51 as before (FR-017) |
| M8 | Scan during playback | Turn on scan_load_10k, play Apple's stream, Check all anyway, watch for 5 minutes | Playback never stops; the scan progresses; Stop works | PASS | Apple HLS example played 299 s (04:59:26–05:04:25) during a manual scan without a stall or reconnect. Scan: `scan checking 3376 of 10073 stream(s) (force=false)` (streams checked recently were skipped), 1,204 checked while playing; Stop ended it within a second (`scan stop requested` then `outcome=stopped` at 05:04:28). Log since M7: no warnings or errors, no `stream request refused`, hosts only |
| M9 | Recently Played | Play 3 channels; open Recently Played; play one again; turn off its source; Clear history; turn the setting off with history present | Newest first, each once; moved to top; "No longer available"; cleared; the delete question appears; nothing recorded while off | PASS after fix (F1) | Played the M6 MP4, France 24 and Apple HLS example: listed newest first, once each, with "Played … ago" and health. Playing the MP4 again from Recently Played recorded it, but the list did not move it to the top until the page was opened again (F1, fixed). Turning off the M6 source showed the MP4 as "No longer available" (dimmed logo, no chip, not openable); turned back on afterwards. Clear history: Cancel kept the list; Clear emptied it ("No channels played yet"). With Keep playback history turned off after one play, "Delete playback history too?" appeared; Keep history kept it; France 24 played while off was not recorded (database: only Apple HLS example at 05:15:52) |
| M10 | Logs and keyboard with Narrator | Do M2–M6 with the keyboard only and Narrator on; read the log | Every control named and announced; errors announced once; log lines show hosts only, no paths or queries | PASS | Keyboard only with Narrator: the player is announced by the channel name, each control is named (volume with its percentage), the keys work, and closing returns to Play. The tester reported the error case as announced once with focus on its first action, but the log since the restart at 16:16 has no `playback failed` line, so that step rests on the tester's report and on `PlayerView.test.tsx` "PlayerView errors". Log check over every kept log file: 107 `playback …` and `stream request refused …` lines, none with a scheme, path, query or file name (SC-006); no warnings or errors |

## Findings and observations

| ID | Found in | Description | Status |
|---|---|---|---|
| D1 | M5 | quickstart.md M5 asks for a second Play from Recently Played, and for turning a source off in Settings, *while a channel plays*. Neither is possible: the player is a full-window modal and the page behind it is inert (contracts/ui.md "Player view"), which is what keeps one stream at a time. The scenario text should play A, close, then play B, and leave source changes to M9 | Fixed: quickstart.md M5 now plays A, closes, plays B, then A again from Recently Played, and points source changes to M9 |
| F1 | M9 | Recently Played loaded its list only when the page opened, so a channel played from it did not move to the top until the page was opened again. **Fixed**: the player store counts plays the backend has recorded (`historyVersion`, bumped when `playback_started` succeeds), and Recently Played refreshes the rows it shows in place when that changes, keyed by stream so the scroll position and the row focus returns to are kept. Tests: `RecentPage.test.tsx` "moves a channel to the top once its play is recorded, keeping the rows"; `PlayerView.test.tsx` "records the first frame…" checks the count | Fixed; rechecked in the app after a restart: the row moved to the top while the panel was open, and focus returned to it |
| O1 | M3 | The volume slider shows no number, so 20 % and 30 % look alike on screen (screen readers hear "20 %" through `aria-valuetext`). Not required by the spec; a visible percentage next to the slider would help | Fixed: the player shows the volume as a number next to the slider ("30 %"), white like the other controls and hidden from screen readers, which already hear it; checked in `PlayerView.test.tsx` "Pause, Mute and the volume slider work" |

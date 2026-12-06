# Tasks: Channel Playback

**Input**: Design documents from `/specs/005-channel-playback/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ (commands.md, ui.md), quickstart.md

**Tests**: Required. Constitution Principle IV makes tests mandatory for parsers, repositories and services, and for UI behaviour that acceptance depends on. Test tasks come before the implementation they cover and should fail first. Automated tests use only local fixtures and local `wiremock` servers (research.md R14).

**Organization**: Tasks are grouped by user story, so each story can be implemented and tested on its own. US1 and US2 are both P1: US1 delivers playback, and US2 turns every failure route into a clear message.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Which user story this task belongs to (US1–US3)

## Path Conventions

- Backend: `src-tauri/src/`, tests in `src-tauri/tests/`
- Frontend: `src/`, tests beside components (`*.test.tsx`)
- Generated bindings: `src/lib/bindings/` (written by `cargo test`)

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Dependency, module skeletons, test helpers.

- [X] T001 Add `hls.js` ^1.7 to `package.json` dependencies (research.md R1) and run `npm install`. Confirm `src-tauri/capabilities/` is unchanged.
- [X] T002 Create empty module skeletons with doc comments stating they are Tauri-free, and declare them:
  - `src-tauri/src/playback/mod.rs` with `gateway.rs`, `rewrite.rs` and `detect.rs` (in `lib.rs`)
  - `src-tauri/src/db/history.rs` (in `db/mod.rs`)
  - `src-tauri/src/models/playback.rs` (in `models/mod.rs`)
  - `src-tauri/src/commands/playback.rs` (in `commands/mod.rs`)
  - `src/features/player/` folder with empty `PlayerView.tsx`, `playerStore.ts` and `engine.ts`
- [X] T003 [P] Extend `src-tauri/tests/common/mod.rs` with playback helpers: a `wiremock` server that serves an HLS chain (master → two media playlists → `.ts` segments, an `EXT-X-KEY` AES-128 key and an `EXT-X-MAP` init segment) with relative and absolute URIs; an MP4 file of known size served with `Range` support; and a `PlaybackService` builder using `NetPolicy::for_tests` with the server's host mapped to a public test IP. (Done: `serve_hls_chain`, `RangeFile`, `serve_mp4`. The `PlaybackService` builder is added with T012, once the service exists; tests reuse `test_net`, whose `*.test` hosts reach the local server.)

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Schema v5, shared types, the ungated fetch, the session service and the stream scheme. Every story depends on them.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

### Tests for Foundation

- [X] T004 [P] Add `phase4_database_upgrades_to_v5` to `src-tauri/tests/migrations.rs`: a v4 database with sources, channels, health and settings upgrades with every row kept. The `playback_history` table has data-model.md `PlaybackHistory.streamKey`, `PlaybackHistory.channelName` and `PlaybackHistory.lastPlayedAt`, plus the `playback_history_recent` index. Update the supported version to 5 and fix other version assertions.
- [X] T005 [P] Add tests to `src-tauri/tests/settings_repo.rs`. data-model.md `Settings.playerVolume` defaults to 100 and accepts 0 and 100, but 101 and −1 give a validation error. `Settings.playerMuted` defaults to false. Both round-trip through update and are reset by `reset_settings`.
- [X] T006 [P] Add unit tests to `src-tauri/src/net/fetch.rs` (local `wiremock`):
  - an ungated fetch does not wait for a held host-gate permit;
  - `Range` request headers are sent;
  - a `206` body is returned with its `Content-Range`, `Content-Length` and `Accept-Ranges`;
  - blocked-address and redirect rules still apply when ungated.
- [X] T007 [P] Write unit tests in `src-tauri/src/playback/mod.rs` for the session table (research.md R5):
  - data-model.md `PlaybackSession.id` is 32 hex characters and new on every start;
  - a second start cancels the first session's `PlaybackSession.cancel` token;
  - stop with an unknown or old ID does nothing;
  - `PlaybackSession.resources` keeps at most 20,000 entries, dropping the oldest, and returns the same index for an address added twice.

### Implementation for Foundation

- [X] T008 Write `src-tauri/src/db/migrations/0005_playback.sql` per data-model.md: table `playback_history` with `PlaybackHistory.streamKey` (primary key), `PlaybackHistory.channelName` and `PlaybackHistory.lastPlayedAt`, and index `playback_history_recent`. No foreign key to `channels`. Register it in `src-tauri/src/db/mod.rs` and raise the supported version to 5. Make T004 pass.
- [X] T009 Add data-model.md `Settings.playerVolume` and `Settings.playerMuted` to `SettingKey`, `Settings`, `SettingsPatch` and their value mapping in `src-tauri/src/models/settings.rs`. Add the range validation, defaults and reset in `src-tauri/src/db/settings.rs`. Make T005 pass.
- [X] T010 [P] Define the ts-rs types from contracts/commands.md in `src-tauri/src/models/playback.rs`: data-model.md `PlaybackKind` and `PlaybackFailure` (snake_case values), `PlaybackStart` (tagged by `status`: `ready` or `failed`, like `ImportOutcome`; serde cannot tag by a boolean), `PlayerChannel`, `RecentEntry` and `RecentPage`.
- [X] T011 Extend `src-tauri/src/net/fetch.rs` (research.md R3, R6):
  - add `FetchOptions.ungated: bool`, which skips `net.gates`;
  - add `content_length`, `content_range` and `accept_ranges` to `FetchResponse`.

  Callers stay unchanged (default `false`). Make T006 pass.
- [X] T012 Implement `PlaybackService` in `src-tauri/src/playback/mod.rs` (research.md R5, data-model.md `PlaybackSession`). It holds the single current session with:
  - `PlaybackSession.id`, `PlaybackSession.channelId` and `PlaybackSession.streamKey`
  - `PlaybackSession.kind`, `PlaybackSession.resources` and `PlaybackSession.firstBody`
  - `PlaybackSession.cancel`, `PlaybackSession.lastFailure` and `PlaybackSession.startedAt`

  It provides `begin`, `stop(id)`, `stop_current()`, `current(id)` and resource add/lookup. Make T007 pass.

  (Done: a start is two steps, `prepare()` then `begin(ticket, …)`, so a new Play or a stop also cancels a start whose first fetch is still running. Resource 0, the channel address, is never dropped from the table.)
- [X] T013 Hold `PlaybackService` in `src-tauri/src/state.rs`. In `src-tauri/src/lib.rs`:
  - register the asynchronous `stream` URI scheme, like the `logo` scheme, forwarding to a `gateway::serve` stub that returns `404`;
  - call `stop_current()` from the main window's close event (contracts/commands.md "App close").
- [X] T014 Update the CSP in `src-tauri/tauri.conf.json` exactly as research.md R7: add `media-src 'self' blob: http://stream.localhost stream:`, add `http://stream.localhost stream:` to `connect-src`, and add `worker-src 'self' blob:`.
- [X] T015 Run `cargo test` to regenerate `src/lib/bindings/` (new types and settings fields). Add `playerVolume` and `playerMuted` to `src/stores/settingsStore.ts` defaults and types. Command wrappers in `src/lib/tauri.ts` are added by the tasks that create each command (T026, T038, T046). (Done: the store loads settings from Rust and has no defaults of its own, so only the test fixtures gained the two fields. `tauri.ts` re-exports the new types.)

**Checkpoint**: schema v5, settings, types and an empty gateway are in place; `cargo test` and `npm run check` pass.

---

## Phase 3: User Story 1 - Play a channel (Priority: P1) 🎯 MVP

**Goal**: Play from the detail panel opens a full player view that plays HLS and progressive MP4/WebM through the gateway, with pause, volume, mute, full screen and close, one stream at a time, and a return to the same page.

**Independent Test**: Play the Apple HLS example (quickstart.md M2–M5): picture and sound within 5 s; every control works by mouse and keys; closing returns to the same Discover state with focus on Play.

### Tests for User Story 1

- [X] T016 [P] [US1] Write unit tests in `src-tauri/src/playback/rewrite.rs`:
  - master variants and `#EXT-X-MEDIA` `URI=` attributes are rewritten;
  - media segments, `EXT-X-KEY` `URI=` and `EXT-X-MAP` `URI=` are rewritten;
  - relative paths, `../` paths, absolute addresses and query strings resolve against the playlist's final address;
  - comments, unknown tags and `#EXT-X-BYTERANGE` are left untouched;
  - CRLF input is handled;
  - a playlist over 2 MB is refused;
  - each rewritten URI is `<base>/<session>/<n>`, with `n` taken from the session's resource table.
- [X] T017 [P] [US1] Write unit tests in `src-tauri/src/playback/detect.rs`. Inputs come from the Phase 3 fixtures in `src-tauri/tests/fixtures/`:
  - an HLS master or media playlist is `hls`;
  - MP4 (`ftyp`) or WebM (EBML) with `Accept-Ranges: bytes` and a length is `progressive`;
  - MP4 without range support or length is `unsupported`.
- [X] T018 [P] [US1] Write unit tests in `src-tauri/src/playback/gateway.rs` for `Range` parsing and clamping (research.md R3):
  - `bytes=0-` gives at most 4 MB;
  - `bytes=a-b` is clamped to 4 MB and to the total length;
  - a suffix range and a malformed header give the first chunk;
  - a range past the end gives `416`.
- [X] T019 [P] [US1] Create `src-tauri/tests/playback.rs` with US1 cases (quickstart.md table):
  - `hls_chain_plays_through_the_gateway`: start, then fetch `0`, a variant, a segment, the key and the init map; bodies match upstream; content types are correct; `Cache-Control: no-store` and `X-Content-Type-Options: nosniff` are present.
  - `first_playlist_is_not_fetched_twice`: the upstream sees one request for the channel address.
  - `progressive_ranges_are_partial_chunks`: `206`, `Content-Range` and `Accept-Ranges` are correct; at most 4 MB per answer.
  - `new_start_stops_old_session`: the old session's resources give `404`.
  - `stop_cancels_in_flight_requests`: a slow segment request ends within 2 s of stop.
  - `unknown_resource_is_404`: also for unknown and old sessions.
  - `cors_only_for_app_origins`: `Access-Control-Allow-Origin` echoes `http://tauri.localhost` and `tauri://localhost` only; other origins get no header.
  - `non_get_is_405`: `OPTIONS` gives `204`.
  - `scan_does_not_delay_segments`: segment requests answer while host-gate permits for the same host are held.
  - `playback_does_not_touch_scans`: starting and stopping playback during a running scan neither starts, stops nor delays it, and with no scan running starts none (FR-016).
  - `playback_never_changes_health`: no health or check-history rows change.

  (Done: written alongside T022–T026 rather than strictly before them. The tests call `gateway::serve` directly, the same function the `stream` scheme handler calls.)
- [X] T020 [P] [US1] Write `src/features/player/PlayerView.test.tsx` with `mockIPC` and a mocked `engine.ts`:
  - **Opening**: Play opens a `dialog` named "Player: ‹name›" with the health chip and a LIVE badge for `hls`; focus starts on Play/Pause.
  - **Controls**: Pause/Play, Mute and the Volume slider (`aria-valuetext`) work.
  - **Volume and mute**: they are saved through `update_settings` and reused for the next channel.
  - **Keys**: Space and K, M, Up and Down, F (calls `set_player_fullscreen`), Escape (leaves full screen first, then closes).
  - **Focus trap**: Tab stays inside the player.
  - **Closing**: calls `stop_playback`, and focus returns to the Play button that opened it.
  - **Sound only**: shown when the engine reports no video.
  - **Starting state**: shows "Starting…".
  - **Hiding controls**: they hide after 3 s (fake timers) but not while focused or paused.
  - **Page underneath**: inert while the player is open.
  - **Reduced motion**: with `prefers-reduced-motion: reduce`, controls show and hide without a transition class and the spinner does not animate (FR-023).
- [X] T021 [P] [US1] Add tests to `src/components/ChannelDetailPanel.test.tsx`:
  - Play is shown for channels of turned-on sources and hidden for a missing channel;
  - the "may not play" line appears for Not working and Not checked yet (contracts/ui.md);
  - choosing Play calls `start_playback` with the channel ID.

### Implementation for User Story 1

- [X] T022 [US1] Implement HLS rewriting in `src-tauri/src/playback/rewrite.rs` (research.md R2), adding addresses to `PlaybackSession.resources` (data-model.md). Make T016 pass. (Done: resources keep their kind, so the gateway applies the right cap and content type.)
- [X] T023 [US1] Implement the success paths in `src-tauri/src/playback/detect.rs` with `validation::hls::is_hls` and `validation::sniff` (research.md R4). Make T017 pass. (Done: `failure_for_status` and `failure_for_error` exist but return `no_answer` until T035 fills in the failure table.)
- [X] T024 [US1] Implement `PlaybackService::start(channel, net)` in `src-tauri/src/playback/mod.rs`:
  - stop the current session;
  - make one ungated, capped fetch of the channel address and detect the kind;
  - for HLS, rewrite the body into `PlaybackSession.firstBody`;
  - create the session;
  - log `playback started host=… kind=…` (research.md R13).
- [X] T025 [US1] Implement `gateway::serve(session_id, n, method, range, origin)` in `src-tauri/src/playback/gateway.rs` (contracts/commands.md "Stream protocol", research.md R2, R3, R7):
  - **Body**: serve `firstBody` for `0`; otherwise fetch ungated under the session token.
  - **Playlists**: playlist responses are rewritten.
  - **Caps**: 2 MB playlists, 32 MB segments, 1 KB keys.
  - **Content type** chosen by kind.
  - **Range** answers as `206` chunks for progressive.
  - **Headers**: the cache, nosniff and CORS headers.
  - **Methods**: `405`/`204` for other methods.
  - **Unknown** sessions and resources give `404`.

  Wire it into the `stream` scheme in `src-tauri/src/lib.rs`. Make T018 and the success cases of T019 pass.
- [X] T026 [US1] Implement `start_playback`, `stop_playback` (logs `playback stopped host=… secs=…`) and `set_player_fullscreen` in `src-tauri/src/commands/playback.rs`, and register them in `src-tauri/src/lib.rs`. Regenerate bindings and add their wrappers to `src/lib/tauri.ts`. `start_playback` loads the channel and its source's state, returns `PlaybackStart` with `PlayerChannel`, and never writes health (FR-017). (Done: `stop_playback` takes `session_id: string | null`; `null` stops whatever is current, including a start still in progress, which has no session ID yet. contracts/commands.md updated. A start replaced by a newer one answers `busy`.)
- [X] T027 [US1] Implement `src/features/player/engine.ts` (research.md R1, R9):
  - `attach(video, kind, src)` uses `hls.js` (worker enabled, 2 retries per fragment and playlist) for `hls`, and the native `src` for `progressive`;
  - events: first frame, fatal error (mapped to a hint), and no-video;
  - `destroy()`.
- [X] T028 [US1] Implement `src/features/player/playerStore.ts`. Statuses follow data-model.md "States": idle, starting, playing, paused, reconnecting and failed. It holds the session, channel and failure. Its actions are `play(channelId, opener)`, `close()`, `togglePause()`, `setVolume()` and `toggleMute()`. Volume and mute use data-model.md `Settings.playerVolume` and `Settings.playerMuted`.
- [X] T029 [US1] Implement `src/features/player/PlayerView.tsx` per contracts/ui.md "Player view" and "Player keyboard":
  - the top bar (health chip updated from `channel-health-updated`) and the control bar;
  - the starting spinner (motion-safe) and the "Sound only" notice;
  - auto-hide with reduced motion respected;
  - the focus trap, Escape handling and full screen through `set_player_fullscreen`.

  Make T020 pass.

  (Done: the player is a nested modal Radix `Dialog`, because the detail panel it opens from is itself a modal dialog; Radix stacks focus, Escape and pointer handling. Only keyboard-visible focus (`:focus-visible`) keeps the controls up, so the programmatic focus on Play/Pause at open does not stop auto-hide for mouse users. The video has no caption track: subtitles are out of scope (spec.md "Live only").)
- [X] T030 [US1] Render `PlayerView` in `src/components/AppShell.tsx` above the routes. While the player is open, set `inert` on the page container. On close, return focus to the opener (FR-006).
- [X] T031 [US1] Add the Play button and the "may not play" line to `src/components/ChannelDetailPanel.tsx` (contracts/ui.md "Play in the channel detail panel"). Make T021 pass. (Done: the 004 test that asserted no Play control in the per-source list now asserts Play is there.)

**Checkpoint**: a working stream plays and every control works; the whole of US1 can be checked manually (quickstart.md M2–M5).

---

## Phase 4: User Story 2 - Clear errors when a stream cannot play (Priority: P1)

**Goal**: Every way a stream can fail ends within 15 s in one of eight plain messages, with Try again and Check again, one automatic reconnect, and no request to private addresses.

**Independent Test**: Run `tests/playback.rs` failure cases and `PlayerView` error tests; manually play the failing cases (quickstart.md M6, M7).

### Tests for User Story 2

- [X] T032 [P] [US2] Add failure-detection unit tests to `src-tauri/src/playback/detect.rs` (research.md R4, R8):
  - DASH gives `unsupported`, or `protected` when it declares content protection;
  - HLS with `SAMPLE-AES` or a DRM `KEYFORMAT` gives `protected`;
  - MPEG-TS sync bytes, HTML and unknown bytes give `unsupported`;
  - HTTP status mapping: 401, 403 and 451 give `refused`; 404 and 410 give `not_found`; 5xx gives `no_answer`;
  - `FetchError` mapping: Blocked gives `blocked_address`; Dns, Connect and Timeout give `no_answer`.
- [X] T033 [P] [US2] Add US2 cases to `src-tauri/tests/playback.rs`:
  - one start per reason: DASH, raw TS, HTML, protected HLS, 403, 404, 500, and a server that never answers (ends within the network timeout);
  - `private_address_blocked`: `192.168.1.1` returns `blocked_address`, and the test resolver records no lookup or connection;
  - `redirect_to_private_blocked`: a redirect from a public host to a loopback host stops before the second request;
  - `drm_key_in_later_playlist_is_403`: `playback_failure` then returns `protected`;
  - `segment_404_is_recorded`: `playback_failure` returns `not_found`;
  - `logs_contain_hosts_only`: captured log lines contain the host but no path, query or full address.

  (Done: the test policy allows loopback, where the mock servers live, so the redirect targets are `192.168.1.1` and a name resolving to a private address. The test resolver keeps no record of lookups; `private_address_blocked` checks that no request reached the server and that the failure came back within 500 ms. Also added `unreachable_requests_after_the_reconnect_read_as_offline` and `a_server_that_never_answers_ends_within_the_timeout`.)
- [X] T034 [P] [US2] Add error tests to `src/features/player/PlayerView.test.tsx`:
  - each `PlaybackFailure` shows its message, advice and actions from contracts/ui.md "Playback errors", in a `role="alert"` with focus on the first action;
  - Try again starts a new session;
  - Check again calls `check_channel` and shows "Checked just now: …";
  - with fake timers, no first frame within 15 s gives `no_answer`;
  - an 8 s stall gives one "Reconnecting…" and a reload, and a second stall gives `stream_stopped`;
  - a fatal engine error asks `playback_failure`;
  - `navigator.onLine === false` gives `offline`;
  - after the reconnect, when every gateway request failed to connect (`playback_failure` returns `offline`), the player shows `offline`;
  - each reason shows exactly the actions in the contracts/ui.md table (for example, `protected` offers only Close; `offline` offers no Check again).

### Implementation for User Story 2

- [X] T035 [US2] Implement failure detection and mapping in `src-tauri/src/playback/detect.rs` (data-model.md `PlaybackFailure`). Make T032 pass. (Done: other 4xx give `refused` and unfollowable 1xx/3xx give `no_answer`; an invalid address gives `not_found` and too many redirects `refused`. DASH manifests, like HLS playlists, are read whole up to the cap so late `ContentProtection` is seen. `validation::hls::is_protected` and `validation::dash::is_protected` were added for this.)
- [X] T036 [US2] Return `status: "failed"` with the failure from `PlaybackService::start` and `start_playback`, logging `playback failed host=… reason=…`.
- [X] T037 [US2] In the gateway, record upstream failures in `PlaybackSession.lastFailure` (data-model.md). Blocked addresses and redirects give `403`, and DRM keys in later playlists give `403` `protected`. Log refusals at debug as `stream request refused host=… reason=…` (research.md R13).
- [X] T038 [US2] Implement the `playback_failure` command in `src-tauri/src/commands/playback.rs`, register it, regenerate bindings, and add its wrapper to `src/lib/tauri.ts`. The gateway records `offline` when every upstream request of the session after the reconnect failed to connect (research.md R8). Make T033 pass. (Done: `offline` is recorded as two upstream requests in a row that reached no server (DNS or connection failure) with no answer between (`OFFLINE_AFTER`). This covers the reload after the reconnect and its retries without the gateway having to know which request is the reconnect.)
- [X] T039 [US2] Add to `src/features/player/playerStore.ts` and `engine.ts`:
  - the 15 s start limit (FR-010);
  - the 8 s stall watchdog with a single reconnect (FR-011, research.md R9);
  - mapping of engine errors to `playback_failure` or a local `unsupported`;
  - `offline` detection: `navigator.onLine === false`, or `playback_failure` returning `offline` after the reconnect (research.md R8).

  (Done: the stall watchdog lives in `PlayerView.tsx`, polling `currentTime` each second, so the tests can drive it with the engine mocked. The reconnect bumps `attempt`, which re-attaches the engine to the same session. `stall()` and `engineFailed()` in the store decide between the reconnect and the failure.)
- [X] T040 [US2] Add the error panel to `src/features/player/PlayerView.tsx` per contracts/ui.md "Playback errors". Each reason shows exactly the actions in that table, which is the authority for FR-009; Check again reuses `check_channel` and does not change playback. Make T034 pass. (Done: texts and actions live in `src/features/player/failures.ts`. A command error that is not a playback failure (for example a turned-off source) shows its message with Close only.)

**Checkpoint**: all eight reasons are reachable and tested; US1 and US2 together meet the phase acceptance criterion.

---

## Phase 5: User Story 3 - Recently Played (Priority: P3)

**Goal**: Played channels are listed newest first on Recently Played while Keep playback history is on, with clear, turning off and unavailable entries.

**Independent Test**: quickstart.md M9; `tests/playback.rs` history cases; `RecentPage.test.tsx` and the Settings dialog test.

### Tests for User Story 3

- [X] T041 [P] [US3] Write unit tests in `src-tauri/src/db/history.rs` (in-memory DB):
  - an upsert keeps one row per data-model.md `PlaybackHistory.streamKey` and moves it to the top by `PlaybackHistory.lastPlayedAt`;
  - `PlaybackHistory.channelName` snapshots are updated;
  - pruning keeps the newest 200 rows;
  - `list_recent` pages newest first, limit 1–200;
  - entries resolve to the primary channel of a turned-on source, or to `channelId: null` with the snapshot name;
  - `clear` deletes every row.
- [X] T042 [P] [US3] Add history cases to `src-tauri/tests/playback.rs`:
  - `history_only_with_setting_on`: `playback_started` records nothing while the setting is off and does nothing for unknown or old sessions;
  - `history_keeps_unavailable_entries`: turning the source off keeps the row, which is listed as unavailable.
- [X] T043 [P] [US3] Write `src/features/recent/RecentPage.test.tsx` (contracts/ui.md "Recently Played"):
  - rows are newest first with "Played … ago" and the health chip;
  - choosing a row opens the detail panel with Play;
  - unavailable rows say "No longer available" and cannot be opened;
  - Clear history shows a confirmation, then calls `clear_playback_history`;
  - the empty and history-off states;
  - paging while scrolling.

  (Done: also updates health from live events. The 003 AppShell test that expected a placeholder at `/recent` now covers `/playlists` only.)
- [X] T044 [P] [US3] Add tests to `src/features/settings/SettingsPage.test.tsx`:
  - Keep playback history no longer shows "Takes effect in a future update";
  - turning it off with history present shows "Delete playback history too?";
  - Keep history saves off only, and Delete also calls `clear_playback_history`.

### Implementation for User Story 3

- [X] T045 [US3] Implement `src-tauri/src/db/history.rs` (research.md R12): upsert of data-model.md `PlaybackHistory.streamKey`, `PlaybackHistory.channelName` and `PlaybackHistory.lastPlayedAt`, pruning to 200, `list_recent(offset, limit)` returning `RecentPage`, and `clear`. Make T041 pass. (Done: the name snapshot is trimmed and capped at 200 characters, with "Unnamed channel" for an empty name, to satisfy the table's length check. `count` is added for the Settings question.)
- [X] T046 [US3] Implement the `playback_started`, `list_recent` and `clear_playback_history` commands in `src-tauri/src/commands/playback.rs`. `playback_started` writes only while data-model.md `Settings.keepPlaybackHistory` is on and the session is current. Register the commands, regenerate bindings and add their wrappers in `src/lib/tauri.ts`. Make T042 pass. (Done: the name recorded is the channel's current name at the first frame. If the channel was removed while playing, nothing is recorded. No new bindings were needed: `RecentEntry` and `RecentPage` came in Phase 2.)
- [X] T047 [US3] Call `playback_started` from `src/features/player/playerStore.ts` at the first frame. (Done: only the first frame after Play or Try again counts; a frame after the automatic reconnect does not.)
- [X] T048 [US3] Replace the placeholder in `src/features/recent/RecentPage.tsx` with the list, the detail panel, Clear history and the empty states (contracts/ui.md). Refresh health from `channel-health-updated`. Make T043 pass. (Done: pages of 50 entries load as the list nears its end. History holds at most 200 rows, so the list is not virtualized. With the setting off, the empty state links to Settings; entries already kept are still listed.)
- [X] T049 [US3] In `src/features/settings/settingsRules.ts`, remove the future hint from Keep playback history and update its description. In `src/features/settings/SettingsPage.tsx`, add the "Delete playback history too?" `alertdialog` (contracts/ui.md "Settings → Keep playback history"). Make T044 pass. (Done: the setting is saved as off first, then `list_recent(0, 1)` gives the count; with no history nothing is asked. Focus returns to the switch.)

**Checkpoint**: all three stories work on their own and together.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [X] T050 [P] Update `README.md`:
  - a "Playing channels" section covering supported formats, why some streams can't play, and full screen and keys;
  - Recently Played and the Keep playback history setting;
  - a privacy note: playing contacts the stream's server, and addresses are never logged;
  - the local data section updated to schema v5.
- [X] T051 [P] Add Phase 5 decisions to `docs/StreamShelf_Product_Specification.md`:
  - built-in player only, which closes §15 open decision 2;
  - playback doesn't change health;
  - the full player view;
  - history keyed by stream.
- [X] T052 Accessibility and wording review of the player, errors and Recently Played against FR-013, FR-022 and FR-023:
  - contrast;
  - no state shown by color alone;
  - reduced motion;
  - no "guaranteed", "broken" or "dead" wording.

  Fix any issues in the touched components.

  (Done, see validation.md: Play in the detail panel now uses the accent-button tokens (5.09:1, was 3.95:1). Unavailable Recently Played rows dim only the logo and mute the name, because 60 % opacity on the whole row put the text near 3.4:1. hls.js is now loaded on first HLS playback, which removes the build's chunk-size warning.)
- [X] T053 Run the full automated gate in quickstart.md (fmt, clippy, cargo test, prettier, `npm run check`, `npm run build`, clean bindings). Fix any issues. (Done: all pass; results in validation.md.)
- [X] T054 Create `specs/005-channel-playback/validation.md` with manual scenarios M1–M10 from quickstart.md (including the minimize and source-removed steps of M5), ready for the user to record results.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: no dependencies.
- **Foundational (Phase 2)**: depends on Setup. It blocks every story.
- **US1 (Phase 3)**: depends on Foundational. It is the MVP.
- **US2 (Phase 4)**: depends on US1's service, gateway and player (T024, T025, T028, T029). It extends the same files with failure paths.
- **US3 (Phase 5)**: the backend (T041, T042, T045, T046) depends only on Foundational and T026. The page and settings UI are independent of US2, and `playback_started` (T047) needs US1's store.
- **Polish (Phase 6)**: after the stories.

### Within Each Story

- Tests are written first and should fail. Then parsers and the service, then commands, then bindings and wrappers, then the UI.
- T011 changes the shared fetch used by scans and logos. Re-run `stream_checks.rs`, `scan_lifecycle.rs` and `logos.rs` after it.

### Parallel Opportunities

- **Setup**: T003 with T001 and T002.
- **Foundational**: tests T004–T007 together; T010 alongside T008, T009 and T011.
- **US1**: tests T016–T021 together. T027 (engine) alongside the Rust tasks T022–T026.
- **US2**: tests T032–T034 together.
- **US3**: tests T041–T044 together. The US3 backend can be built alongside US2.
- **Polish**: T050 and T051.

---

## Parallel Example: User Story 1

```bash
# Tests first, all independent files:
Task: "T016 rewrite.rs unit tests"
Task: "T017 detect.rs unit tests"
Task: "T018 gateway.rs range tests"
Task: "T019 tests/playback.rs US1 cases"
Task: "T020 PlayerView.test.tsx"
Task: "T021 ChannelDetailPanel.test.tsx"

# Then, independent implementation:
Task: "T022 rewrite.rs"
Task: "T027 engine.ts"
```

## Parallel Example: User Story 3

```bash
Task: "T041 db/history.rs unit tests"
Task: "T042 tests/playback.rs history cases"
Task: "T043 RecentPage.test.tsx"
Task: "T044 SettingsPage.test.tsx history dialog"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 1 Setup → Phase 2 Foundational (schema v5, settings, types, ungated fetch, session service, stream scheme, CSP).
2. Phase 3 US1: a working stream plays with all controls.
3. **Stop and validate**: play the Apple HLS example (quickstart.md M2).

### Incremental Delivery

1. US1 → MVP: playback.
2. US2 → clear errors. This completes the phase acceptance criterion ("unsupported formats fail gracefully").
3. US3 → Recently Played and the history setting.
4. Polish → docs, accessibility review, the gate and the manual scenarios. Then stop for review before Phase 6 (constitution Principle VII).

---

## Notes

- [P] tasks touch different files and have no unfinished dependencies.
- Every data-model.md constrained field is cited by the task that implements it:

  | Fields | Tasks |
  |---|---|
  | `PlaybackHistory.streamKey`, `.channelName`, `.lastPlayedAt` | T004, T008, T041, T045 |
  | `Settings.playerVolume`, `Settings.playerMuted` | T005, T009, T028 |
  | `Settings.keepPlaybackHistory` | T046 |
  | `PlaybackSession.*` | T007, T012, T022, T037 |
  | `PlaybackKind`, `PlaybackFailure` | T010, T035 |

- Fixtures use `example.*`, `*.test` or `*.invalid` hosts and generated bytes. Never commit real broadcast content.

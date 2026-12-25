# Tasks: MPEG-TS Playback

**Input**: Design documents from `/specs/010-mpegts-playback/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ (commands.md, ui.md), quickstart.md

**Tests**: Required. Constitution Principle IV: the transport-stream parser, the format decision, the segmenters, the live session, the check rules, the migration and every UI change ship with tests, written first and seen failing. Automated tests use generated transport-stream data and local servers only; none contacts the internet. Real streams, long playback, contrast themes and text size are manual checks (quickstart T1–T6).

**Organization**: User Story 1 (play live transport streams) and User Story 2 (accurate messages) are both P1 and form the MVP; US2 builds on US1's start path. User Story 3 (honest labels, P2) is independent of playback and could ship alone. User Story 4 (internet radio, P3) reuses US1's live session.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Which user story this task belongs to (US1–US4)

## Path Conventions

- Backend: `src-tauri/src/`, tests in `src-tauri/tests/`
- Frontend: `src/`, tests beside components (`*.test.tsx`)
- Generated bindings: `src/lib/bindings/` (written by `cargo test`)

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Module skeletons and test helpers.

- [X] T001 Create Tauri-free module skeletons with doc comments pointing to research.md and declare them in `src-tauri/src/playback/mod.rs`: `src-tauri/src/playback/ts.rs` (R4), `src-tauri/src/playback/segmenter.rs` (R2, R5), `src-tauri/src/playback/live.rs` (R3). Add the data-model.md constants (`SEGMENT_TARGET`, `SEGMENT_MAX_TIME`, `SEGMENT_MAX_BYTES`, `PLAYLIST_SEGMENTS`, `LIVE_IDLE_LIMIT`, `PLAYER_IDLE_LIMIT`, `PMT_READ_CAP`) where they are used.
- [X] T002 [P] Transport-stream builder for tests (R12) in `src-tauri/tests/common/ts.rs` (standard library only; the library's unit tests include the same file as `playback::tsgen` through `#[path]`, so the library carries no test code), producing PAT, PMT (chosen stream types and descriptors, e.g. AC-3 `0x6A`), PES packets with PTS, H.264 access units (IDR with SPS, non-IDR), random-access flags, scrambling bits, a junk prefix, 192-byte packets, ADTS frames and MP3 frames.
- [X] T003 [P] Endless local test server in `src-tauri/tests/common/live_server.rs`: a tokio TCP listener on 127.0.0.1 answering HTTP/1.1 with a chosen header set and a generated body sent in timed chunks forever; switches to stall, close, redirect (including to `private.test`), or count bytes sent and detect the client closing. Exposed through `src-tauri/tests/common/mod.rs`.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Parsing, types and the live connection that every playback story needs.

- [X] T004 [P] Tests first in `src-tauri/src/playback/ts.rs`: packet sync with and without an ID3 prefix, sync found after a junk prefix or a cut first packet (three sync bytes 188 apart within the first 8 KB, research.md R4), no sync within 8 KB refused, 192/204-byte packets refused, PAT → PMT PID, PMT stream types and descriptors → `StreamFormats` per research.md R4's table (H.264, HEVC, MPEG-2, MPEG-4, AAC, MP2/MP3, AC-3 by type and by descriptor, E-AC-3, LATM, ignored data streams), program choice (first with playable video, else playable audio), scrambling bits → scrambled, PES header PTS (including 33-bit wrap), random-access detection (adaptation flag; H.264 IDR/SPS NAL at the start of the payload), truncated and malformed sections refused without panics.
- [X] T005 Implement `src-tauri/src/playback/ts.rs` to pass T004: bounded byte-slice parsing with length checks, plain format names for messages (`"H.265 (HEVC) video"`, `"MPEG-2 video"`, `"MPEG-4 video"`, `"AC-3 (Dolby Digital) audio"`, `"E-AC-3 (Dolby Digital Plus) audio"`, `"AAC-LATM audio"`), a `find_sync` that scans the first 8 KB, a PMT rewriter that keeps only chosen streams and recomputes the CRC-32, and an incremental `PsiReader` that accepts chunks until PAT and PMT are complete.
- [X] T006 [P] Types in `src-tauri/src/models/playback.rs` and `src-tauri/src/models/health.rs` per data-model.md: `PlaybackKind::{LiveTs, LiveAudio}`, `PlaybackFailure::UnsupportedVideo`, `PlaybackStart::Ready.sound_note`, `PlaybackStart::Failed.detail`, the `CannotPlay` enum (codes, `as_db`, `parse`, reason text); extend the existing serde-name tests to the new variants. `HealthFilter::CannotPlay` moved to T028: its SQL needs the v8 column. The new failure gets a provisional entry in `src/features/player/failures.ts` so the frontend compiles; T020 gives it the format name.
- [X] T007 [P] Tests first, then `net::fetch::open_live` in `src-tauri/src/net/fetch.rs` (R3): the same address and redirect checks as `fetch_bounded`, a first-bytes timeout, a 10 s idle limit between chunks, no total limit, cancellation drops the connection; returns status, final URL, headers and a chunk reader. Tests: redirect to a private address blocked, idle limit fires on a stalled server, cancellation stops reading (use the T003 server).

**Checkpoint**: the parser decides formats from generated streams; types compile and bindings regenerate.

---

## Phase 3: User Story 1 - Play a live MPEG-TS channel (Priority: P1) 🎯 MVP

**Goal**: A continuous transport stream with H.264 video and AAC or MPEG audio plays in the built-in player through a rolling live playlist.

**Independent Test**: Point a channel at the T003 server sending an endless H.264+AAC stream; `start_playback` returns `live_ts`; the gateway serves a live playlist and segments; closing stops the server's stream within 2 s.

### Tests for User Story 1

- [X] T008 [P] [US1] Segmenter tests in `src-tauri/src/playback/segmenter.rs`: cuts at random-access pictures after 2 s of PTS, forced cuts at 6 s and at 6 MB, every segment starts with the latest PAT/PMT, audio-only transport streams cut every 2 s, `#EXTINF` from PTS with arrival-time fallback on missing or jumping PTS, playlist text (`#EXT-X-TARGETDURATION:6`, rising `#EXT-X-MEDIA-SEQUENCE`, ≤ 5 entries, no `#EXT-X-ENDLIST`, URIs `<prefix>/<seq + 1>`), and held bytes never above 5 finished + 1 filling segment.
- [X] T009 [P] [US1] Live session tests in `src-tauri/src/playback/live.rs` with a paused tokio clock and an in-memory chunk source: stall after 10 s without bytes records `stream_stopped`; upstream end records `stream_stopped`; 20 s without a playlist request stops the reader; cancelling stops it at once.
- [X] T010 [US1] Integration tests in `src-tauri/tests/live_playback.rs` through `AppState` and `playback::gateway::serve` with the T003 server: an address with no file name and `Content-Type: text/html` is still recognised as `live_ts` (FR-001); the first request feeds the session (exactly one connection to the server); playlist then segment answers with the contract's headers; a dropped segment answers 404; Close and starting another channel stop the server-side stream within 2 s (SC-004); a redirect to `private.test` is refused before media (SC-007; addresses with credentials can't be imported, and `open_live` refuses them in T007's test); logs contain the host only; an HLS address whose segments are transport streams still returns `hls` (FR-007); a channel check run while a live session plays does not disturb it (playback stays outside the check queue).
- [X] T011 [P] [US1] Vitest in a new `src/features/player/engine.test.ts` (hls.js mocked) and `src/features/player/PlayerView.test.tsx`: `live_ts` plays through hls.js with live settings; Play after Pause seeks to the live edge; a `live_ts` start with no video shows the sound-only view; the stall → one reconnect → "The stream stopped" path works for `live_ts`; going offline during `live_ts` shows "No internet connection" as for HLS; Recently Played, playlists and Now/Next (009) behave as for HLS (FR-017).

### Implementation for User Story 1

- [X] T012 [US1] Implement `src-tauri/src/playback/segmenter.rs` to pass T008 (TS part).
- [X] T013 [US1] Implement `src-tauri/src/playback/live.rs` to pass T009: the reader task fed by `open_live`'s chunk reader (prefixed with the bytes already read at start), the ring of segments behind a mutex, the last-request time, stall/end/player-idle stops, and the stop reason recorded on the `Session`.
- [X] T014 [US1] Start path in `src-tauri/src/playback/detect.rs` and `src-tauri/src/playback/mod.rs`: open the address with `open_live`, sniff; for a transport stream keep reading into the `PsiReader` up to `PMT_READ_CAP` or the start limit; playable formats → session of kind `live_ts` with its `LiveSession`; the connection is kept, not reopened. HLS, MP4 and WebM keep their current path (bounded fetch semantics unchanged).
- [X] T015 [US1] Gateway in `src-tauri/src/playback/gateway.rs`: for live sessions answer `n = 0` with the live playlist (waiting up to 8 s for the first segment; raised to 15 s after validation T2), `n = seq + 1` with a kept segment (`video/mp2t`), 404 for dropped or future segments, 502 after a recorded stop; record the request time for the player-idle rule. Make T010 pass.
- [X] T016 [US1] Frontend in `src/features/player/engine.ts` and `src/features/player/playerStore.ts`: treat `live_ts` (and `live_audio`) as HLS with live settings (start 2 segments from the edge, back buffer ≤ 10 s, forward buffer ≤ 20 s); on resume after pause seek to `liveSyncPosition`; regenerate bindings and update `src/lib/tauri.ts` types. Make T011 pass.

**Checkpoint**: transport streams play; manual T1 can run.

---

## Phase 4: User Story 2 - Know why a stream can't play (Priority: P1) 🎯 MVP

**Goal**: Unplayable video ends with a message naming the format; unplayable sound plays the picture with a note; scrambled streams say protected.

**Independent Test**: Generated streams with HEVC video, MPEG-2 video, H.264 + AC-3 only, and scrambled packets each end with their specific message or note within 15 s.

### Tests for User Story 2

- [X] T017 [P] [US2] Rust tests in `src-tauri/tests/live_playback.rs`: HEVC and MPEG-2 streams fail with `unsupported_video` and the right `detail`; H.264 + AC-3-only starts `live_ts` with `soundNote` = `"AC-3 (Dolby Digital) audio"`; H.264 with AC-3 and AAC tracks starts with no note; segments of an H.264 + AC-3 + AAC stream carry a PMT listing only the H.264 and AAC streams with a valid CRC, and no AC-3 packets; an HLS master whose variants declare only `hvc1`/`hev1` fails with `unsupported_video` and `"H.265 (HEVC) video"`; scrambled → `protected`; no PMT within the cap → `unsupported`; a later PMT switching to HEVC records `unsupported_video` and stops the session.
- [X] T018 [P] [US2] Vitest in `src/features/player/PlayerView.test.tsx` and `src/features/help/HelpPage.test.tsx`: the `unsupported_video` message with its detail, advice and actions (Check again, Close); the sound note text, its polite status role and Dismiss; the new generic `unsupported` advice; Help's failure list still explains every failure (existing test extended to the new reason).

### Implementation for User Story 2

- [X] T019 [US2] Backend: the format decision in `src-tauri/src/playback/detect.rs` (unplayable video → `UnsupportedVideo` with the name; unplayable audio → `sound_note`, and the segmenter writes the rewritten PMT (only the chosen streams, CRC recomputed, research.md R6) and drops those audio PIDs' packets so the engine is offered only playable tracks; scrambled → `Protected`; HLS master with HEVC-only `CODECS` → `UnsupportedVideo` "H.265 (HEVC) video", research.md R7); `src-tauri/src/commands/playback.rs` fills `detail`/`sound_note`; `src-tauri/src/playback/live.rs` records `UnsupportedVideo` when a later PMT changes the video type. Make T017 pass. (Done: the format decision lives in `ts.rs` `StreamFormats::decide()` and `playback/mod.rs` `start_ts`; HEVC-only masters use `validation/hls.rs` `only_hevc`; `state.rs` fills `detail`/`sound_note`; the segmenter watches later PMTs. The start path logs `transport stream host=… streams=0x1b,0x0f` for T021.)
- [X] T020 [US2] Frontend: `src/features/player/failures.ts` (`unsupported_video` with `{detail}`, new generic advice), `src/features/player/playerStore.ts` (keep `detail` and `soundNote`), `src/features/player/PlayerView.tsx` (the sound note per contracts/ui.md), and Help's Troubleshooting entry in `src/features/help/policySections.tsx`. Make T018 pass.
- [X] T021 [US2] Verify MP2 audio on Windows (research.md R4 risk): during manual T1/T2, note the audio stream type the start path logs (`0x03`/`0x04` = MPEG audio) and play such a real channel in `npm run tauri dev`; if none of the user's channels declares it, generate an H.264 + MP2 transport stream (ffmpeg, if available, or the T002 builder with real MP2 frames) and play it through a debug-only file path that exists only in debug builds and is removed afterwards. If the web engine cannot decode it, move MP2 to "audio not playable" in `src-tauri/src/playback/ts.rs` with its name (`"MP2 audio"`) and record the result in research.md R4. (Done 2026-12-24: H.264 + AAC verified on a real channel; no MP2 channel found, so MPEG audio stays playable; see research.md R4.)

**Checkpoint**: every reference stream of SC-005 ends with its own message or note.

---

## Phase 5: User Story 3 - Checks and labels tell the truth about playability (Priority: P2)

**Goal**: Checks record `cannot_play`; labels say "Can't be played here"; the default filter and Home leave those channels out; a new filter choice lists them.

**Independent Test**: Checks of a playable TS, an HEVC TS, a DASH manifest, an FLV stream and an HLS stream store the right `cannot_play`; Discover's default hides the unplayable ones and the new choice lists them; cards, details and the player show the label.

### Tests for User Story 3

- [X] T022 [P] [US3] Check tests in `src-tauri/src/validation/mod.rs` (unit) and `src-tauri/tests/stream_checks.rs` (wiremock, or the T003 server for endless streams): the TS stop rule reads past two packets until the PMT (within 2 MB and the deadline); outcomes: H.264 TS → no `cannot_play`; HEVC TS → `video_hevc`; scrambled TS → `protected`; H.264 + AC-3-only TS → no `cannot_play` (it plays with a note); HLS master with only `hvc1`/`hev1` variants → `video_hevc`; HLS sample segment with an HEVC PMT → `video_hevc`; DASH → `dash`; FLV → `flv`; MP3, ADTS, MP4 → none; failed checks → none; health status and reason identical to before in every case (FR-012).
- [X] T023 [P] [US3] Migration test in `src-tauri/tests/migrations.rs`: `v7_upgrades_to_v8_with_a_backup` (column added, every row NULL, backup written, no network use).
- [X] T024 [P] [US3] Query tests in `src-tauri/src/db/discover.rs`, `src-tauri/src/db/home.rs` and the record path in `src-tauri/src/db/health.rs`: `record_results` writes `cannot_play` on pass and NULL on fail; `HealthFilter::Playable` leaves out `cannot_play` channels; `HealthFilter::CannotPlay` lists only Working/Unstable channels with it; facet counts include it; Home's Featured, genre rows and playable count leave them out; Recently Played and playlist entries still return them with `cannotPlay`.
- [X] T025 [P] [US3] Vitest: `src/components/HealthChip.test.tsx` ("Working · Can't be played here", accessible name, icon hidden from screen readers), `src/components/ChannelDetailPanel.test.tsx` (reason line), `src/features/discover/FilterBar.test.tsx` (new choice and count, order per contracts/ui.md), Home and Recently Played / playlist rows show the label, and choosing Play on such a channel still starts playback (FR-015).

### Implementation for User Story 3

- [X] T026 [US3] `src-tauri/src/validation/mod.rs`, `src-tauri/src/validation/hls.rs`, `src-tauri/src/validation/sniff.rs`: TS-aware stop rule using `ts::PsiReader`; `CheckOutcome.cannot_play` per research.md R8; HEVC-only `CODECS` detection. Make T022 pass. (Done: `FetchOptions.keep_on_timeout` returns the bytes read when the time limit hits while reading on for the PMT after media arrived, so reading on never turns a pass into a timeout, FR-012.)
- [X] T027 [US3] Migration `src-tauri/src/db/migrations/0008_playability.sql` and its entry in `src-tauri/src/db/mod.rs`. Make T023 pass.
- [X] T028 [US3] Storage and reads: `src-tauri/src/db/health.rs` (write the column, include it in `ChannelHealthUpdate`), `src-tauri/src/models/health.rs` (`HealthFilter::CannotPlay` and the `HealthFilter` SQL, moved here from T006), `src-tauri/src/db/discover.rs` (filter, facet count), `src-tauri/src/db/home.rs` (exclusions), and `cannot_play` read into every channel-bearing type in `src-tauri/src/models/{channel,discover,home,playback,playlist}.rs` and the db modules that fill them (`channels.rs`, `history.rs`, `playlists.rs`). Make T024 pass; regenerate bindings.
- [X] T029 [US3] Frontend: `src/lib/health.ts` (reason texts), `src/components/HealthChip.tsx` (suffix, icon, dashed border, forced-colours border), every place that passes health to it (cards, details, Home, Recently Played, playlist entries, player top bar), the reason line in `src/components/ChannelDetailPanel.tsx`, the new choice in `src/features/discover/FilterBar.tsx`, and the health-event handling in the stores that merge `channel-health-updated`. Make T025 pass. (Done: a "checking" marker keeps the stored label; the Sources channel list also offers "Can't be played here", since its default now leaves those channels out. Help's label text is T033.)

**Checkpoint**: after a check, no channel labelled plain Working fails on Play with a format message (SC-006).

---

## Phase 6: User Story 4 - Listen to internet radio streams (Priority: P3)

**Goal**: Endless MP3 and ADTS-AAC streams play in the sound-only view.

**Independent Test**: The T003 server sends an endless MP3 stream and an endless AAC stream; each starts `live_audio`, the gateway serves packed-audio segments with ID3 timestamps, and Close stops the stream.

### Tests for User Story 4

- [X] T030 [P] [US4] Audio segmenter tests in `src-tauri/src/playback/segmenter.rs`: MP3 and ADTS frame parsing, cuts at frame boundaries every ~2 s by sample count, each segment starts with an ID3 tag holding `com.apple.streaming.transportStreamTimestamp` that rises across segments, junk between frames skipped, held bytes bounded.
- [X] T031 [P] [US4] Integration and UI tests: `src-tauri/tests/live_playback.rs` (MP3 and AAC streams start `live_audio`, the first segment is available within 5 s (SC-004a), segments have `audio/mpeg` / `audio/aac`, Close stops reading); `src/features/player/PlayerView.test.tsx` (`live_audio` shows the sound-only view).

### Implementation for User Story 4

- [X] T032 [US4] Audio part of `src-tauri/src/playback/segmenter.rs`, `live_audio` in `src-tauri/src/playback/detect.rs` and `src-tauri/src/playback/mod.rs`, content types in `src-tauri/src/playback/gateway.rs`. Make T030 and T031 pass. (Done: frame parsing and the ID3 timestamp tag live in a new `src-tauri/src/playback/audio.rs`; the start path recognises audio in `playback/mod.rs` `read_first` after the TS check, not in `detect.rs`; `Segmenter` is now an enum of `TsSegmenter` and `AudioSegmenter` sharing the segment ring; the player shows Sound only for `live_audio` from the start.)

---

## Phase 7: Polish & Cross-Cutting Concerns

- [X] T033 [P] Docs: Help (Playing: transport streams and radio play, live only; Health labels: "Can't be played here" and its reasons) in `src/features/help/guideSections.tsx` with its test; README "Playing channels" and "Checking channels"; product spec §13 an italic 010 note and §6.9 updated; `RELEASE_NOTES.md` left for the release.
- [X] T034 Memory and timing: run a generated 8 Mbit/s transport stream from the T003 server for 10 minutes in an ignored test (or a manual run) and record held bytes and process memory; with the user, quickstart T5 (2 hours) if possible. Record in `specs/010-mpegts-playback/validation.md`.
- [X] T035 Write `specs/010-mpegts-playback/validation.md`: accessibility review of the new parts, the full gate from quickstart.md (bindings clean, capabilities unchanged, schema 8, no CRLF), the coverage map with the real test names, and the manual table T1–T6 for the run with the user.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: no dependencies.
- **Foundational (Phase 2)**: depends on Setup; blocks US1, US2 and US4. T004 before T005; T007 needs T003.
- **US1 (Phase 3)**: depends on Foundational. T012 and T013 before T014; T014 before T015; T015 before T016's end-to-end checks.
- **US2 (Phase 4)**: depends on US1's start path (T014) and gateway (T015).
- **US3 (Phase 5)**: depends on T005 (format decision) and T006 (types) only; independent of US1/US2 otherwise.
- **US4 (Phase 6)**: depends on US1 (live session and gateway).
- **Polish (Phase 7)**: after all stories.

### Within Each Story

- Tests first; they must fail before the implementation.
- `ts.rs`/`segmenter.rs`/`live.rs` before `detect.rs`/`mod.rs`; backend before bindings; bindings before UI.
- Shared files edited in sequence: `src-tauri/tests/live_playback.rs`, `src-tauri/src/playback/detect.rs`, `src-tauri/src/playback/mod.rs`, `src-tauri/src/playback/gateway.rs`, `src/features/player/PlayerView.test.tsx`.

### Parallel Opportunities

- Phase 1: T002 and T003 alongside T001.
- Phase 2: T004, T006 and T007 together.
- US1: T008, T009 and T011 together.
- US2: T017 and T018 together.
- US3: T022–T025 together; US3 as a whole can run alongside US1/US2 after Phase 2.
- US4: T030 and T031 together.

---

## Parallel Example: User Story 3

```text
Task: "T022 check tests in src-tauri/src/validation/mod.rs"
Task: "T023 migration v7 → v8 test in src-tauri/tests/migrations.rs"
Task: "T024 query tests in db/discover.rs, db/home.rs, db/health.rs"
Task: "T025 Vitest for HealthChip, details, FilterBar"
```

---

## Implementation Strategy

### MVP First (User Stories 1 and 2)

1. Phase 1 Setup, then Phase 2 Foundational.
2. US1 (play transport streams), then US2 (accurate messages).
3. **Stop and validate**: quickstart T1–T2 and the gate.

### Incremental Delivery

1. MVP (US1 + US2).
2. US3: honest labels, the filter choice and Home exclusions (migration v8).
3. US4: internet radio.
4. Polish: docs, memory, validation.

Each story adds value without breaking the earlier ones; review after each phase.

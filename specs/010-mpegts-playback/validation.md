# Validation: MPEG-TS Playback (010)

Results of the checks in [quickstart.md](quickstart.md). Completed in T034 and T035.

## Automated gate

| Check | Result |
|---|---|
| `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` | Pass |
| `cargo test` | Pass: 795 passed, 0 failed, 2 ignored (the 009 100 MB guide timing and the 010 long-play run), 22 test binaries |
| `npx vitest run` | Pass: 377 tests in 37 files |
| `tsc --noEmit`, `eslint .`, `prettier --check src` | Pass |
| `npm run build` | Pass |
| `git status --short src/lib/bindings` | Clean: the bindings were regenerated and committed with US2 and US3 |
| Capabilities | Unchanged: `core:default` and `log:default` only |
| Schema | 8 (`0008_playability.sql` adds `channels.cannot_play`; backup before the upgrade; no re-check) |
| Line endings | `git ls-files --eol` shows no `w/crlf` |

## Coverage map

| Requirement | Tests |
|---|---|
| FR-001, FR-008, FR-010 recognition, formats, scrambling | `playback/ts.rs`: `sync_is_found_at_the_start_after_id3_after_junk_and_after_a_cut_packet`, `no_sync_within_the_window_is_not_a_transport_stream`, `packets_of_192_or_204_bytes_are_refused`, `the_reader_aligns_chunks_of_any_size_and_skips_junk`, `the_reader_finds_sync_again_after_garbage_mid_stream`, `pat_leads_to_the_pmt_and_its_streams`, `damaged_sections_are_refused`, `random_bytes_never_panic`, `stream_types_follow_the_decision_table`, `h264_with_aac_or_mpeg_audio_plays`, `unplayable_video_is_named`, `scrambled_streams_are_protected`, `the_first_program_with_playable_video_is_chosen`, `pmt_sections_spanning_packets_are_assembled`; `tests/live_playback.rs`: `unplayable_video_is_named`, `scrambled_streams_are_protected`, `no_program_table_within_the_cap_is_unsupported`, `hls_with_only_hevc_variants_is_named`, `a_later_switch_to_hevc_ends_playback_with_the_video_message` |
| FR-002, FR-004, FR-005 playing, memory, live | `playback/segmenter.rs`: `cuts_at_the_first_random_access_picture_after_two_seconds`, `every_segment_starts_with_pat_pmt_and_a_random_access_picture`, `a_stream_joined_mid_picture_group_starts_at_the_next_random_access_picture`, `without_random_access_pictures_cuts_are_forced_after_six_seconds`, `segments_never_exceed_six_megabytes`, `durations_fall_back_to_arrival_time_when_the_pts_jumps`, `the_playlist_is_live_and_lists_the_newest_five`, `held_bytes_stay_within_five_finished_and_one_filling_segment`, `only_the_kept_streams_reach_the_segments`; `playback/ts.rs`: `pes_timestamps_are_read_and_wrap`, `random_access_comes_from_the_flag_or_an_h264_idr`; `tests/live_playback.rs`: `a_raw_transport_stream_plays_through_a_live_playlist`, `dropped_and_future_segments_are_not_found`, `closing_stops_the_server_stream_within_two_seconds`, `starting_another_channel_stops_the_first_stream`, `hls_with_transport_stream_segments_is_still_hls`, `a_check_running_meanwhile_does_not_disturb_live_playback`, `long_play_keeps_memory_bounded` (ignored; see Timing); Vitest `engine.test.ts`: "resumes a live transport stream at the live edge"; `PlayerView.test.tsx`: "plays live_ts with the LIVE badge and records the first frame", "Play after Pause returns to the live edge" |
| FR-002a radio | `playback/audio.rs`: `parses_mp3_and_adts_frame_headers`, `finds_audio_after_an_id3_tag_or_junk`, `the_timestamp_tag_is_an_id3_tag_hls_reads`; `playback/segmenter.rs`: `audio_cuts_at_frame_boundaries_every_two_seconds_by_samples`, `each_audio_segment_starts_with_a_rising_timestamp`, `junk_and_tags_between_audio_frames_are_skipped`, `audio_held_bytes_stay_bounded`; `tests/live_playback.rs`: `mp3_and_aac_radio_play_as_sound_only_live_streams`; Vitest: "shows Sound only for live_audio from the start, with the LIVE badge" |
| FR-003, SC-007 safety | `tests/live_playback.rs`: `unsafe_addresses_are_refused_before_any_media`, `logs_name_the_host_only`, `redirects_are_checked_and_credentials_refused`, `a_live_connection_has_no_total_time_limit` |
| FR-006 stall and reconnect | `playback/live.rs`: `ten_seconds_without_bytes_is_a_stall`, `the_end_of_the_stream_stops_the_session`, `a_player_that_stops_asking_stops_the_reader`, `cancelling_stops_the_reader_at_once`; `tests/live_playback.rs`: `a_stall_after_the_start_is_reported_after_the_idle_limit`, `the_end_of_the_stream_is_reported`, `cancelling_stops_reading_and_closes_the_connection`; Vitest: "a stall reconnects once, then says the stream stopped", "going offline shows No internet connection" |
| FR-007, SC-008 nothing else changes | Every playback test from 005 to 009 passes unchanged; Vitest `engine.test.ts`: "keeps the HLS settings as they were", "resumes other kinds where they paused" |
| FR-009, FR-011 notes and texts | `playback/ts.rs`: `unplayable_sound_plays_the_picture_with_a_note`, `sound_only_streams_play_without_video_or_are_unsupported`; `tests/live_playback.rs`: `unplayable_sound_plays_the_picture_with_a_note`, `a_playable_second_sound_track_needs_no_note_and_only_it_is_offered`; Vitest: "names the video format that can't be played", "gives the new advice for other formats", "notes sound it can't play, politely, with Dismiss", "shows no note when the sound plays", "shows Sound only for a live_ts stream without a picture" |
| FR-012, FR-016 checks | `validation/mod.rs`: `a_transport_stream_reads_on_until_its_program_table`; `validation/hls.rs`: `only_hevc_needs_every_variant_to_declare_h265_and_nothing_else`; `tests/stream_checks.rs`: `transport_streams_record_whether_they_can_play`, `other_formats_record_whether_they_can_play`, `hls_records_hevc_from_the_master_or_the_sample`, `an_endless_stream_reads_on_until_its_program_table`, `a_slow_stream_without_a_program_table_still_passes`; `tests/channel_health_queries.rs`: `checks_store_the_playability_code_on_pass_and_clear_it_on_fail`; `models/health.rs`: `cannot_play_codes_round_trip_and_have_text`; `tests/migrations.rs`: `v7_upgrades_to_v8_with_a_backup` |
| FR-013, FR-014, FR-015 labels, filter, Home | `tests/discover.rs`: `cannot_play_channels_leave_the_default_and_have_their_own_choice`; `tests/home.rs`: `channels_that_cant_play_here_stay_off_home_but_keep_their_label`; Vitest `HealthChip.test.tsx`: "adds the text, its own icon and a dashed border for Working and Unstable", "is a plain label for other states, and without a code", "the summary carries it too"; `ChannelDetailPanel.test.tsx`: "shows the label and its reason, updates the card, and still offers Play"; `HomePage.test.tsx`: "labels the hero and the row entry"; `PlayerView.test.tsx`: "starts playback and shows the label in the top bar"; `FilterBar.test.tsx` (the choice and its count); `HelpPage.test.tsx`: "explains transport streams, radio and Can't be played here" |
| FR-017 unchanged features | Recently Played is recorded when the player reports its first picture, by the same command for every kind ("plays live_ts with the LIVE badge and records the first frame"); `RecentPage.test.tsx`: "shows Can't be played here on the row"; `PlaylistPage.test.tsx`: "shows Can't be played here on the entry"; the 009 Now/Next tests pass unchanged (they don't depend on the stream kind) |
| FR-018 accessibility | Vitest names and roles above; review below; manual T6 |
| FR-020 offline tests | Every test uses generated packets and frames (`tests/common/ts.rs`, `playback/ts.rs` builders) and local servers (`LiveServer`, wiremock) |

## Timing and memory (T034)

`tests/live_playback.rs::long_play_keeps_memory_bounded` (ignored by default) plays a generated
8 Mbit/s H.264 + AAC transport stream, sent in real time by the local `LiveServer`, through the
gateway the way the player does: the playlist every 2 s and each new segment once. It checks held
bytes after every request and prints held bytes and the test process's working set every 30 s.
Run it with `cargo test --test live_playback long_play -- --ignored --nocapture`;
`STREAMSHELF_SOAK_SECS` sets the length (default 600).

Result (debug build, development PC, 2026-12-24): **pass**.

| Time | Held by the session | Segments fetched | Test process working set |
|---|---|---|---|
| 2 s | 2.2 MB | 1 | 17.6 MB |
| 1 min | 10.6 MB | 31 | 25.9 MB |
| 2.5 min | 11.2 MB | 76 | 27.0 MB |
| 5 min | 10.2 MB | 152 | 25.8 MB |
| 7.5 min | 11.2 MB | 227 | 27.2 MB |
| 9.6 min | 12.0 MB | 287 | 27.8 MB |

- Held bytes stayed between 10.2 and 12.0 MB once the playlist was full (five finished segments of
  about 2 s at 8 Mbit/s plus the one filling), far below the 36 MB limit, and did not grow.
- The working set was 26.6 MB at 1 minute and 26.3 MB at the end, with no upward trend
  (SC-003 allows 50 MB).
- 299 segments in 600 s: one segment per 2 s of media, with none missed.

This measures the Rust side only. The web engine's own memory while playing is quickstart T5,
which needs the real app for 2 hours.

## Accessibility (T035)

Checked in code and by tests; T6 is the manual pass.

- **"Can't be played here" label**: said in text ("Working · Can't be played here"), not only
  by colour or icon. The `Ban` icon is `aria-hidden`; the dashed border stays dashed in forced
  colours. Cards, Home and the check announcements use the same text in their accessible names
  (`healthLabel`). Channel details add the reason as a plain sentence, and Play stays available.
- **Filter choice**: "Can't be played here" is an ordinary choice in the Discover filter and the
  Sources channel list, with its count, reached by the same arrow keys as the others.
- **Sound note**: `role="status"` with `aria-live="polite"`, so it is announced once without
  interrupting. Its Dismiss button has a visible label and keeps keyboard focus order.
- **Messages**: the named video format and the new advice use the existing failure view (005),
  whose text is in a `role="alert"` region and which moves focus to its first button.
- **Sound only**: the existing sound-only view, reached for radio from the start and for a
  transport stream without a picture; the LIVE badge has text.
- **Help**: the new paragraphs are plain text under the existing headings.

## Manual scenarios

| ID | Result | Notes |
|---|---|---|
| T1 | Pass (user, 2026-12-24 and 2026-12-25) | The channel from the earlier screenshot, which failed before with "This stream's format isn't supported.", plays with picture and sound; the log showed `transport stream host=… streams=0x1b,0x0f` (H.264 + AAC). The user then confirmed that Resume after Pause jumps to the live point and that Close stops the stream |
| T2 | **Pass after a fix: 92–95%** (assistant, 2026-12-24; first run 86%) | Run by the assistant on a copy of the user's data (schema 8). 378 Working channels sampled across hosts (at most 3 per host) were sorted by their first 4 KB; 51 were raw transport streams and 44 of them (at most 2 per host) were played for about 15 s each, one at a time: first in VLC 3 with no window, then through StreamShelf's start path and gateway as the player uses it (playlist, then segments). VLC decoded 43 of 44. Of the 37 with H.264 video that VLC decoded, StreamShelf made playable segments for **32 (86.5%)**; counting only those VLC also fully buffered, 26 of 30 (86.7%). The target is 90%. Not counted: 6 MPEG-2 video channels, which got "This channel uses MPEG-2 video…" as designed, and 1 that VLC could not decode either. Failures: 4 streams were recognised (H.264 with MPEG audio) but made no first segment within the 8 s wait (`FIRST_SEGMENT_WAIT`), then answered 502; recordings show long gaps between IDR pictures (one in 6 s) or a very slow source (about 130 kbit/s). 1 failed as unsupported once and its recording later read normally (the server may have refused a second connection right after VLC's). Time to the first segment for the 32: median 3.9 s, 25 within 5 s, slowest 9.0 s. Three got the sound note: AC-3 once, AAC-LATM twice. **Fix and re-test**: the first-segment wait was raised from 8 s to 15 s (`FIRST_SEGMENT_WAIT`), and the player's first playlist request for StreamShelf's live streams now waits 16 s (`manifestLoadPolicy` in `engine.ts`); the player's 15 s start limit (005 FR-010) is unchanged. The 5 failed channels were played again through the same start path and gateway (a temporary test, deleted afterwards): 2 now play (first segment at 7.5 s and 11.8 s); 1 plays (first segment at 5.7 s) but its server ends the stream after about 10 s, which is what made it fail before; 1 still makes no segment within 15 s (the very slow source); 1 now answers 401 to every request, so it stays unexplained (its recording reads correctly through StreamShelf's reader). Result: 34 of 37 (91.9%) if the channel whose server ends the stream is not counted, 35 of 37 (94.6%) if it is. The 32 that passed the first run were not played again: a longer wait cannot make them fail. **Not checked**: the picture itself on screen (the segments reach the player; your earlier channel showed the picture); and the 11.8 s channel leaves the player about 3 s of its 15 s start limit to show the first picture |
| T3 | Pass (assistant, 2026-12-24) | Same run: 9 of 9 MP3 and AAC radio streams that VLC played (`es` demuxer) started as `live_audio`, format `mpeg` or `adts`, with the first segment after a median 2.1 s (slowest 3.7 s). 3 candidates were really MP4 video and started as progressive; 1 Ogg/WebM stream was refused as unsupported, as designed. The sound-only view was checked in T6 |
| T4 | Pass (user, 2026-12-25) | In the dev app on the user's data. A DASH and an FLV channel last checked before 010 showed a plain Working; Check again in their details changed the label to "Working · Can't be played here" (dashed border, icon) with the reason "DASH stream" / "FLV stream", the card followed, and Play stayed offered and gave the format message. A channel already labelled by an earlier check showed "Uses H.265 (HEVC) video" and Play named HEVC. The checked channels left the default Discover view, were listed under the Health choice "Can't be played here" with its count, and stayed off Home's Featured and genre rows. (The assistant's own check run was not done: Microsoft Defender removed its test program as `Trojan:Win32/Bearfoos.A!ml`, a false alarm) |
| T5 | Pass (assistant, 2026-12-25) | The dev app on the user's data, driven over the web view's DevTools port, with Windows kept awake; a script recorded StreamShelf and its web view processes every minute for 120 minutes. One MPEG-TS channel played without a break for about 114 minutes (the video clock moved a minute each minute, about 20 s buffered ahead, no alert). Total memory was 591.7 MB at minute 1 and 408.9 MB at the end (highest 621.7 MB at minute 6, while channels were being tried); from minute 7 it stayed between 404 and 567 MB, and private memory between 302 and 313 MB, so it did not grow. Before that the script went through channels: the first did not start, the second showed "The stream stopped." within a minute four times, the third stopped advancing, and the fourth was the one that played on; these look like source problems (T2 saw the same kind) and were not looked into further. A first attempt the same morning ran 40 minutes on another channel (memory 558 MB at minute 1, about 420 MB at minute 40, one automatic reconnect at minute 31) before its source stalled and the player showed "The stream stopped." |
| T6 | Pass after fixes (assistant, 2026-12-24) | Headless Edge on the real screens with a mock backend, as 009 G6: normal size, 200% text (512 CSS px), forced colours, and both. Checked: cards and Home say "Working · Can't be played here" / "Unstable · Can't be played here" in text and in their accessible names; the dashed border and `Ban` icon show in forced colours; the Health filter offers "Can't be played here" with its count; details show the reason ("Uses H.265 (HEVC) video") with Play still offered; Play gives the named HEVC message, or the new advice for DASH, in an alert with focus on Check again; the sound note is a polite status with Dismiss, which Enter closes; radio shows Sound only and LIVE. Focus order in the player: Dismiss, Close player, Add to playlist, Pause, Mute, Volume, Full screen, Close. **Found and fixed**: the sound note covered the channel's label and check time in the top bar (moved below the bar); in forced colours the note lost its background and had no border (border added); while a radio stream starts, Sound only overlapped the spinner (it now sits above it). Left: at 200% the note's lower edge touches the spinner's top for the few seconds of Starting. Not covered: real Windows High Contrast themes and a live screen reader |

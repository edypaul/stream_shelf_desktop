# Quickstart: MPEG-TS Playback (010)

How to check this feature end to end. Details are in [contracts/](contracts/) and
[data-model.md](data-model.md).

## Automated quality gate

Run from the repository root, with `tauri dev` stopped. Run `cargo test` on its own, then the
frontend tests.

```powershell
cd src-tauri; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test; cd ..
npx prettier --check src
npm run lint; npm run typecheck; npm test; npm run build
git status --short src/lib/bindings
git ls-files --eol | Select-String "w/crlf"   # must print nothing
```

Capabilities must still be only `core:default` and `log:default`. Schema version becomes 8.

| Requirement | Covered by |
|---|---|
| FR-001, FR-008, FR-010 recognition, formats, scrambling | `playback/ts` unit tests with generated packets (PMT table of research.md R4, junk prefix, 192-byte packets refused, scrambled → protected) |
| FR-002, FR-004, FR-005 playing, memory, live | segmenter unit tests (random access, 2 s / 6 s / 6 MB cuts, PAT/PMT prefix, PTS wrap); `tests/live_playback.rs` with a local endless TCP server: playlist and segments through the gateway, held bytes ≤ 36 MB after many segments, Close stops reading within 2 s |
| FR-002a radio | audio segmenter tests (MP3, ADTS, ID3 timestamp); `tests/live_playback.rs` radio case |
| FR-003, SC-007 safety | `tests/live_playback.rs`: redirect to a private address refused before media; credentials refused; logs host-only |
| FR-006 stall and reconnect | gateway records `stream_stopped` after 10 s without bytes (paused clock); Vitest player reconnect for `live_ts` |
| FR-007, SC-008 nothing else changes | all existing playback tests unchanged |
| FR-009, FR-011 notes and texts | Vitest: sound note, `unsupported_video` text, new generic advice |
| FR-012, FR-016 checks | `validation` unit tests: TS stop rule reads to the PMT; outcomes for TS (H.264, HEVC, scrambled), HLS HEVC-only, DASH, FLV, MP3; `tests/migrations.rs::v7_upgrades_to_v8_with_a_backup` (no re-check) |
| FR-013, FR-014, FR-015 labels, filter, Home | `db/discover` and `db/home` tests for the filter and exclusions; Vitest labels in cards, details, player, playlists and the filter choice |
| FR-017 unchanged features | Vitest Recently Played, playlists and Now/Next with a `live_ts` start |
| FR-018 accessibility | Vitest names and roles; manual T6 |
| FR-020 offline tests | every test uses generated data and local servers |

## Manual scenarios

Use the dev build and back up `%APPDATA%\dev.streamshelf.desktop` first.

| ID | Scenario | Steps | Expected | Covers |
|---|---|---|---|---|
| T1 | Real transport stream | Play a Working channel that failed before with "format isn't supported" (one whose address answers `video/mp2t`) | Picture and sound within 5 s; pause/resume jumps to live; Close stops traffic | US1, SC-001 |
| T2 | Sample of 20 | Play 20 such channels; compare with a common media player | ≥ 90% of those that play there play here | SC-002 |
| T3 | Internet radio | Play an MP3 and an AAC radio channel | Sound within 5 s, sound-only view | US4 |
| T4 | Labels after a check | Check now; look at a DASH, an FLV and an HEVC channel if the library has them | "Working · Can't be played here" with the reason; hidden from the default Discover view; listed under the new filter choice | US3 |
| T5 | Long play | Play a transport stream for 2 hours; watch the app's memory in Task Manager | Within 50 MB of the 1-minute value | SC-003 |
| T6 | Keyboard, contrast, 200% | Tab through the player with a sound note and the new label in cards and details; High Contrast; 200% text | Readable, focus visible, nothing cut off | FR-018 |

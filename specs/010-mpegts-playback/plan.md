# Implementation Plan: MPEG-TS Playback

**Branch**: `010-mpegts-playback` | **Date**: 2026-12-24 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/010-mpegts-playback/spec.md`

## Summary

Play live MPEG transport streams and plain internet radio streams in the built-in player, and
make health labels say when a reachable stream can't be played here. Tauri's custom scheme sends
one finished answer per request, so the gateway keeps one connection to the channel's server,
cuts the endless stream into ~2-second segments at random-access pictures (each starting with
PAT/PMT), and serves a rolling live HLS playlist of the newest 5; the existing hls.js player plays
it (research.md R1–R3). At start the gateway reads the PMT and decides from the declared formats:
H.264 with AAC or MPEG audio plays; H.265, MPEG-2 video and similar end with a message naming the
format; unplayable sound plays the picture with a note (R4). Checks read up to the PMT too and
record `cannot_play` (DASH, FLV, unplayable video, scrambled) without changing how health is
computed; migration 0008 (v8) adds the column, the default health filter leaves those channels
out, a new filter choice lists them, and Home no longer features them (R8–R10).

## Technical Context

**Language/Version**: Rust stable 2024 edition (MSVC); TypeScript 5 (strict)

**Primary Dependencies**: existing Tauri 2, reqwest (via `net::fetch`), tokio, rusqlite, ts-rs;
React 19, Zustand, Tailwind 4, hls.js 1.7. **No new dependencies** (R13).

**Storage**: SQLite; migration `0008_playability` (v7 → v8) with the 007 pre-upgrade backup

**Testing**: `cargo test` (unit tests with generated transport-stream packets; integration tests
in `tests/live_playback.rs` with a local endless TCP server); Vitest with mockIPC

**Target Platform**: Windows 10/11 desktop (WebView2)

**Project Type**: Desktop app (Tauri: Rust backend + React frontend)

**Performance Goals**: picture within 5 s of Play (as HLS); stop reading within 2 s of Close;
check cost at most the bytes up to the PMT (usually < 200 KB) more than today

**Constraints**: ≤ 36 MB held per live session (5 segments + 1 filling, 6 MB cap each); idle
limit 10 s for the server, 20 s for the player; no request except the channel's own address;
host-only logs; capabilities unchanged

**Scale/Scope**: one live session at a time; libraries of 50,000 channels (filter and Home queries
keep their shape); about 15 Rust files and 15 frontend files touched

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | How this plan complies | Status |
|---|---|---|
| I. Lawful sources | No new sources; only channels the user added are played | ✅ Pass |
| II. Untrusted input & least privilege | Stream bytes are parsed as bounded binary structures (packet, PMT, PES header) with length checks; never executed; memory capped per session; same address rules and redirects as 005; no listening socket and no new capability | ✅ Pass |
| III. Honest health | Health computed as before; a reachable but unplayable stream is labelled "Can't be played here" and left out of default playable views and Home's Featured (FR-012–FR-014) | ✅ Pass |
| IV. Tests alongside every unit | Parser, decision table, segmenter, playlist, audio segmenter, check rules, migration, filters and UI each get tests with generated data and local servers | ✅ Pass |
| V. Layered architecture & typed contracts | `playback/ts.rs`, `playback/segmenter.rs`, `playback/live.rs` without Tauri types; gateway and commands stay thin; ts-rs types | ✅ Pass |
| VI. Local-first & migrations | One nullable column via migration 0008 with backup; the upgrade contacts nothing | ✅ Pass |
| VII. Responsive delivery | The upstream reader is a background task per session; checks keep their limits; nothing blocks the UI | ✅ Pass |
| Platform & accessibility | Labels in text and shape, not colour; note and messages announced; wraps at 200% | ✅ Pass |
| New dependencies need a reason | None added | ✅ Pass |

**Post-design re-check (after Phase 1)**: still passing; nothing in Complexity Tracking.

## Project Structure

### Documentation (this feature)

```text
specs/010-mpegts-playback/
├── plan.md
├── research.md          # R1–R13
├── data-model.md        # migration 0008, types
├── quickstart.md        # gate, coverage map, T1–T6
├── contracts/
│   ├── commands.md
│   └── ui.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
src-tauri/
├── src/
│   ├── playback/
│   │   ├── ts.rs                    # + packets, PAT/PMT, PES/PTS, random access, formats, scrambling
│   │   ├── segmenter.rs             # + TS segments (R2) and audio segments with ID3 (R5); playlist text
│   │   ├── live.rs                  # + LiveSession: reader task, ring, idle/stall/player-idle stops
│   │   ├── detect.rs                # ~ live_ts / live_audio, PMT-based decision, unsupported_video
│   │   ├── gateway.rs               # ~ live playlist and segment answers
│   │   └── mod.rs                   # ~ start keeps the connection for live kinds; soundNote/detail
│   ├── net/fetch.rs                 # + open_live (same rules, idle limit, no total timeout)
│   ├── validation/
│   │   ├── mod.rs                   # ~ TS stop rule to the PMT; cannot_play in CheckOutcome
│   │   ├── hls.rs                   # ~ HEVC-only CODECS
│   │   └── sniff.rs                 # ~ FLV/MP3/ADTS kinds exposed
│   ├── models/
│   │   ├── playback.rs              # ~ kinds, failure, start result fields
│   │   ├── health.rs                # + CannotPlay; ~ HealthFilter::CannotPlay
│   │   └── channel.rs, discover.rs, home.rs  # ~ cannotPlay fields, facet count
│   ├── db/
│   │   ├── migrations/0008_playability.sql   # + channels.cannot_play
│   │   ├── mod.rs                   # ~ migration list
│   │   ├── health.rs                # ~ write cannot_play
│   │   ├── discover.rs, home.rs, channels.rs, history.rs, playlists.rs  # ~ read cannot_play; filters
│   └── commands/playback.rs         # ~ result fields
└── tests/
    ├── common/ts.rs                 # + generated transport streams, endless TCP server
    ├── live_playback.rs             # + integration tests
    └── migrations.rs                # ~ v7 → v8

src/
├── features/player/
│   ├── engine.ts                    # ~ live kinds via hls.js, live settings, resume at live edge
│   ├── playerStore.ts               # ~ soundNote, detail
│   ├── PlayerView.tsx               # ~ sound note
│   └── failures.ts                  # ~ unsupported_video, new advice
├── components/HealthChip.tsx (and users)  # ~ "· Can't be played here"
├── components/ChannelDetailPanel.tsx      # ~ reason line
├── features/discover/FilterBar.tsx        # ~ new health choice
├── features/help/                         # ~ Playing, Health labels, Troubleshooting
├── lib/health.ts                          # ~ CannotPlay texts
└── lib/bindings/                          # ~ regenerated

README.md, product spec §13 note           # ~ docs
```

**Structure Decision**: the existing Tauri layout. The transport-stream logic is a Tauri-free
part of `playback/`; the gateway answers live sessions from the session's ring; checks gain one
field; the frontend reuses the hls.js engine and the health label component.

## Complexity Tracking

No constitution violations to justify.

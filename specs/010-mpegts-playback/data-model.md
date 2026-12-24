# Data Model: MPEG-TS Playback (010)

Changes to stored data and to the types shared with the frontend. Decisions are in
[research.md](research.md).

## Migration 0008_playability (schema v7 → v8)

Runs after the 007 pre-upgrade backup, like every migration.

```sql
ALTER TABLE channels ADD COLUMN cannot_play TEXT;
```

- `channels.cannot_play`: NULL, or one `CannotPlay` code (below). NULL means playable or not yet
  judged by a check from this version. No index: it is only read together with
  `health_status`, which queries already filter.
- Written by `db::health::record_results` with every stored check: the outcome's code when the
  check passed, NULL when it failed. Channels whose source is off are not written (as today).
- The upgrade adds the column and nothing else (FR-016).

## Constants

| Name | Value | Use |
|---|---|---|
| `SEGMENT_TARGET` | 2 s | target segment length (R2) |
| `SEGMENT_MAX_TIME` | 6 s | forced cut without a random-access picture |
| `SEGMENT_MAX_BYTES` | 6 MB | forced cut by size |
| `PLAYLIST_SEGMENTS` | 5 | finished segments listed and kept |
| `LIVE_IDLE_LIMIT` | 10 s | no bytes from the server → stall |
| `PLAYER_IDLE_LIMIT` | 20 s | no playlist request from the player → stop |
| `PMT_READ_CAP` | 2 MB | most bytes read at start or in a check to find the PMT |

## Types (Rust, exported to TypeScript with ts-rs)

### `CannotPlay` (new enum, snake_case)

| Code | Meaning | Reason text (details) |
|---|---|---|
| `dash` | DASH manifest | "DASH stream" |
| `flv` | FLV stream | "FLV stream" |
| `video_hevc` | transport stream or HLS with H.265 video | "Uses H.265 (HEVC) video" |
| `video_mpeg2` | MPEG-1/2 video | "Uses MPEG-2 video" |
| `video_mpeg4` | MPEG-4 Part 2 video | "Uses MPEG-4 video" |
| `video_other` | another video format | "Uses a video format StreamShelf can't play" |
| `protected` | scrambled transport stream | "Protected stream" |

`db` text = the code; `parse` returns `None` for unknown codes (treated as playable).

### `PlaybackKind` (changed)

Adds `live_ts` and `live_audio` beside `hls` and `progressive`.

### `PlaybackFailure` (changed)

Adds `unsupported_video`.

### `PlaybackStart` (changed)

```text
Ready  { sessionId, kind, src, channel, soundNote: string | null }
Failed { failure, detail: string | null, channel }
```

- `soundNote`: the unplayable audio format's name when the picture plays without sound
  (R6), else null.
- `detail`: for `unsupported_video`, the video format's name (R4 table); else null.

### `cannotPlay: CannotPlay | null` (added field)

Added to every type that carries a channel's health for display: `ChannelSummary`,
`ChannelCard`, `ChannelDetail`, `PlayerChannel`, `RecentEntry`, playlist entry types, and Home's
card types. Null for channels that are playable or not yet judged.

### `HealthFilter` (changed)

Adds `cannot_play`:

| Choice | SQL condition |
|---|---|
| `playable` (default) | `health_status IN ('healthy','degraded') AND cannot_play IS NULL` |
| `cannot_play` (new) | `health_status IN ('healthy','degraded') AND cannot_play IS NOT NULL` |
| `all`, `unavailable`, `unknown` | unchanged |

`DiscoverFacets.health` gains a count for `cannot_play`.

### `CheckOutcome` (internal, changed)

Adds `cannot_play: Option<CannotPlay>`; `status`, `reason`, `failure_kind` are computed as
before.

## Internal (not exported)

- `StreamFormats { video: Option<VideoFormat>, audio: Vec<AudioFormat>, scrambled: bool }` from
  the PMT; `VideoFormat`/`AudioFormat` hold the stream type and its plain name.
- `LiveSession` (per playback session of kind `live_ts`/`live_audio`): the upstream reader task,
  a ring of at most `PLAYLIST_SEGMENTS` finished segments `{ seq, duration, bytes }`, the segment
  being filled, the last PAT/PMT, the time of the last playlist request, and the stop reason.
  Exists only while the session exists.

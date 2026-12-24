# Research: MPEG-TS Playback (010)

Decisions for [plan.md](plan.md). Each has the decision, why, and what else was considered.

## R1 — How an endless stream reaches the player

- **Decision**: the gateway turns a live transport stream into a **rolling live HLS playlist**
  that it builds itself, and the existing hls.js player plays it.
  - The gateway keeps one connection to the channel's server and cuts the incoming packets into
    segments of about 2 seconds (R2).
  - `stream.localhost/<session>/0` answers a live playlist naming the newest segments;
    `/<session>/<n>` answers segment `n`. The playlist never ends (`#EXT-X-ENDLIST` is never
    written).
  - hls.js already demuxes transport-stream segments and repackages them for the web engine,
    so no new library is needed.
- **Rationale**:
  - Tauri's custom-scheme responder sends one complete answer per request; it cannot hold an
    endless response open. Bounded segments fit the gateway as it is (R2–R7 of 005: one resource
    table per session, CORS, `no-store`, host-only logs).
  - hls.js's transport-stream demuxer is mature and already ships with the app; the reconnect,
    stall and failure handling of 005 applies unchanged.
  - Memory is bounded by the number of segments kept (R2).
- **Alternatives considered**:
  - *mpegts.js* (a library that plays live transport streams through Media Source Extensions)
    with a custom loader long-polling the gateway for chunks: a second media library, less
    actively maintained, and its own error model to map; rejected.
  - *Repackaging in Rust* into fragmented MP4 and feeding the web engine directly: a large,
    delicate remuxer (timestamps, codec configuration, audio framing) to own; rejected.
  - *A local HTTP server on a loopback port* that streams the response: a listening socket other
    programs on the PC could reach, and a second safety surface; rejected (constitution II).

## R2 — Cutting segments

- **Decision**:
  - Packets are read in 188-byte units after the stream is recognised (R4).
  - A segment starts at a video packet that begins a picture and is a random-access point: the
    adaptation field's random-access flag, or an H.264 IDR or SPS unit found at the start of the
    picture's data. Each segment begins with the latest PAT and PMT so hls.js can read it alone.
  - Target length 2 s, measured by the video PTS (90 kHz). A segment is cut at the first
    random-access picture after 2 s; if none comes, it is cut at the next picture start after
    6 s or when it reaches 6 MB, whichever is first.
  - Audio-only transport streams cut at audio packet starts every 2 s of PTS.
  - The playlist lists the newest 5 finished segments; `#EXT-X-TARGETDURATION:6`,
    `#EXT-X-MEDIA-SEQUENCE` counts up; `#EXTINF` is the PTS duration (falling back to arrival
    time when PTS is missing or jumps).
  - Older segments are dropped. At most 5 finished segments plus the one being filled are held:
    **≤ 36 MB** per session, normally a few MB.
- **Rationale**: hls.js plays segments that start at random-access points without glitches; 2 s
  segments give a start-up near HLS's (SC-001) and a live delay of about 6–10 s.
- **Tradeoff**: above about 24 Mbit/s the 6 MB cap is reached before 2 s, so some cuts fall
  between keyframes and may show a brief glitch. Such bitrates are rare for these channels; the
  cap stays at 6 MB to keep the 36 MB memory bound.
- **Alternatives considered**: fixed byte-size cuts (split pictures cause visible errors);
  longer segments (slower start, more memory).

## R3 — The upstream connection

- **Decision**: a new `net::fetch::open_live` opens the channel address under the same rules as
  `fetch_bounded`: address checks before every request and after every redirect, at most 5
  redirects, no user name or password, ungated like other playback.
  - Limits: the Network timeout setting for the connection and the first bytes; then an
    **idle limit of 10 s** between chunks (a stall); no limit on total length or duration.
  - `start_playback` reads the first bytes from this connection to recognise the stream (R4);
    the same connection then feeds the segmenter, so no second request is made.
  - A reader task per session stops when the session is cancelled (Close, another channel,
    `stop_playback`), when the stream stalls or ends, or when the player has not asked for the
    playlist for 20 s (the window went away). Cancelling drops the connection at once (SC-004).
- **Rationale**: the existing per-request timeout covers the whole body, which an endless stream
  never finishes; an idle limit is the right test for a live stream.
- **Alternatives considered**: reopening the address for each segment (many servers allow one
  connection per client and restart the stream each time); rejected.

## R4 — Recognising a transport stream and its formats

- **Decision**:
  - Recognition looks at the data only, never the address or `Content-Type`: after an optional
    ID3 tag, the first 8 KB are scanned for three sync bytes (`0x47`) 188 bytes apart; parsing
    starts at the first of them, so junk or a cut packet before it is skipped (spec edge case).
    192- and 204-byte packets are not accepted (generic unsupported message).
  - `start_playback` keeps reading until the PAT and the first program's PMT are parsed, up to
    2 MB or the start time limit. No PMT → `unsupported`.
  - Program choice: the first program with playable video; else the first with playable audio
    (sound only).
  - PMT stream types, decided once at start:

    | Type | Format | Result |
    |---|---|---|
    | 0x1B | H.264 video | playable |
    | 0x24 | H.265 (HEVC) video | not playable: "H.265 (HEVC) video" |
    | 0x01, 0x02 | MPEG-1/MPEG-2 video | not playable: "MPEG-2 video" |
    | 0x10 | MPEG-4 Part 2 video | not playable: "MPEG-4 video" |
    | other video | — | not playable: "an unusual video format" |
    | 0x0F | AAC (ADTS) audio | playable |
    | 0x03, 0x04 | MPEG audio (MP2/MP3) | playable (see risk) |
    | 0x81, or 0x06 with an AC-3 descriptor | AC-3 (Dolby Digital) | audio not playable |
    | 0x87, or 0x06 with an E-AC-3 descriptor | E-AC-3 (Dolby Digital Plus) | audio not playable |
    | 0x11 | AAC-LATM | audio not playable: "AAC-LATM audio" |
    | 0x15, subtitles, data | — | ignored |

  - Scrambled packets (transport scrambling bits set) on the chosen video or audio → `protected`.
  - A change of video type in a later PMT ends playback with the video message (edge case).
- **Risk**: MP2 audio (layer II) depends on the web engine decoding it inside fragmented MP4.
  Task T021 checks it on Windows 10 and 11; if it fails, MP2 moves to "audio not playable"
  in this table and in the check (R8), with no other change.
  **T021 result (2026-12-24)**: a real H.264 + AAC channel (`streams=0x1b,0x0f`) plays with
  sound on Windows 10. No channel tried so far declares MPEG audio, and no MP2 test stream
  was made (no ffmpeg on the machine). Decision: MPEG audio stays playable; if a real channel
  with `0x03`/`0x04` ever plays silent, set `MPEG_AUDIO_PLAYABLE` in `playback/ts.rs` to
  false (its name is "MP2 audio").
- **Rationale**: the decision is made before playing, so unplayable streams get their specific
  message within the start time (SC-005) instead of a black screen.

## R5 — Plain audio streams (User Story 4)

- **Decision**: endless MP3 or ADTS-AAC streams (already recognised by the sniff rules) use the
  same reader and playlist. Segments are cut at frame boundaries every ~2 s by sample count
  (MP3 1152, AAC 1024 samples per frame) and each starts with an ID3 tag carrying an
  `com.apple.streaming.transportStreamTimestamp`, which hls.js uses to time packed audio.
- **Rationale**: one path for every endless stream; hls.js plays packed audio segments.
- **Alternatives considered**: playing the address in an `<audio>` element directly (would bypass
  the gateway and its address rules); rejected.

## R6 — Player behaviour

- **Decision**:
  - New playback kinds `live_ts` and `live_audio`; the engine plays both with hls.js using live
    settings (start 2 segments from the edge, back buffer ≤ 10 s, forward buffer ≤ 20 s).
  - On resume after pause, the player jumps to the live edge (`liveSyncPosition`) (FR-005).
  - `live_audio`, and `live_ts` with no video, show the sound-only view.
  - A playable picture with unplayable sound: the start result carries a `soundNote` (for
    example "AC-3 (Dolby Digital) audio"), shown as a non-blocking note in the player, announced
    politely; the audio track is not offered to the engine: each segment carries a rewritten
    PMT listing only the chosen video and playable audio streams (CRC-32 recomputed), and the
    unplayable audio packets are dropped.
  - Stall and reconnect: unchanged (005 R9). The gateway marks a stalled or ended upstream as
    `stream_stopped`, and the playlist then answers an error, which the player already handles.
- **Rationale**: reuses the player's state machine; the only new UI is the note.

## R7 — Failure reasons and texts

- **Decision**: a new `PlaybackFailure::UnsupportedVideo` with a `detail` (the format's name) in
  the failed start result. Text: "This channel uses {detail}, which StreamShelf can't play."
  Advice: "StreamShelf can play H.264 video with AAC or MP3 sound." Actions: Check again, Close.
  The generic `unsupported` advice becomes "StreamShelf can play HLS streams, MPEG-TS streams and
  common MP4 or WebM video."
  The HLS start path uses the same reason: a master playlist whose variants all declare only
  HEVC codecs (`hvc1`, `hev1`, the R8 rule) fails with `unsupported_video` and
  "H.265 (HEVC) video", so the label and the player's message agree.
- **Rationale**: one new reason covers every codec case; the name comes from R4's table.

## R8 — What checks record about playability

- **Decision**: a check's outcome gains `cannot_play: Option<CannotPlay>`, set only when the
  check passes (Working or Unstable); health is computed exactly as before (FR-012).
  - Transport stream at the first response: the response stage now keeps reading until the PMT
    is parsed (stop rule extended), still within its 2 MB cap and the check's deadline. Its
    formats are judged by R4's table: unplayable video → `video_*`; scrambled → `protected`.
    A stream with playable video but unplayable sound counts as playable (it plays, with the
    note).
  - HLS: a master playlist whose variants all declare only HEVC codecs (`hvc1`, `hev1`) →
    `video_hevc`; a sampled transport-stream segment is judged as above when its PMT is in the
    sample.
  - DASH → `dash`; FLV → `flv`. MP3, ADTS, MP4, WebM → playable.
  - Deliberate difference: a scrambled transport stream stays Working with "Can't be played
    here (Protected)", while a DRM-protected HLS stream stays "Not working: Protected" as it is
    today. FR-012 forbids changing how health is computed; unifying the two would be a separate
    health-rule change.
- **Cost**: at most the bytes until the PMT (usually under 200 KB) beyond today's two packets;
  per-host limits, spacing and backoff unchanged.

## R9 — Storage, filters and Home

- **Decision**:
  - Migration `0008_playability` (v7 → v8, with the 007 pre-upgrade backup) adds
    `channels.cannot_play TEXT NULL`. NULL means playable or not yet judged. Written with each
    check result (NULL on a failed check). The upgrade writes nothing else and contacts nothing
    (FR-016).
  - `HealthFilter::Playable` (the default "Working & unstable") adds `AND c.cannot_play IS NULL`;
    a new `HealthFilter::CannotPlay` lists `health_status IN ('healthy','degraded') AND
    c.cannot_play IS NOT NULL`. Facet counts include it.
  - Home's Featured, genre rows and "playable" count add `cannot_play IS NULL`.
  - Playlists, Recently Played and channel details show the label; nothing is hidden there.
- **Rationale**: one nullable column, indexed queries unchanged in shape; no re-check needed.

## R10 — Labels

- **Decision**: wherever a health label is shown, a Working or Unstable channel with
  `cannotPlay` shows "Working · Can't be played here" (or "Unstable · …") in text, with a
  distinct icon and border style; details show the reason ("Uses H.265 (HEVC) video", "DASH
  stream", "FLV stream", "Protected stream"). The health filter's new choice reads
  "Can't be played here".
- **Rationale**: text, not colour, carries the difference (007 rules, constitution III).

## R11 — Privacy and logs

- **Decision**: logs keep the 005 form: `playback started host=… kind=live_ts`, stall and stop
  lines with host and reason only. Formats may be logged by type number; never addresses,
  paths, channel names or segment contents.

## R12 — Tests

- **Decision**:
  - A Rust test helper builds transport streams: PAT, PMT with chosen stream types, PES packets
    with PTS, H.264 IDR/non-IDR access units (tiny dummy NAL units), ADTS frames, scrambling
    bits, and junk prefixes.
  - Unit tests: PMT parsing and the decision table, segment cutting (random access, 2 s, 6 s/6 MB
    forced cuts, PAT/PMT prefix, PTS wrap), playlist text, the audio segmenter, check stop rules.
  - Integration tests: a small local TCP server that streams generated packets endlessly (and
    can stall, close, or redirect to a private address) drives `start_playback` and the gateway
    through `AppState`; memory bound checked by counting held bytes; cancellation within 2 s.
  - Vitest: engine kind handling, pause → live edge, the sound note, new failure text, labels and
    the new filter choice.
  - Manual (quickstart): a real transport-stream channel, a real radio stream, 2-hour memory.

## R13 — Dependencies

- **Decision**: no new dependencies. The transport-stream parsing (PAT, PMT, PES headers,
  adaptation fields, H.264 NAL scan) is a few hundred lines of Rust over byte slices; hls.js and
  reqwest are already used.

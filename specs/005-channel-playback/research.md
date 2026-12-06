# Research: Channel Playback (005)

Decisions for [plan.md](plan.md). Each lists the decision, why, and what else was considered.

## R1 — Player engine

- **Decision**:
  - **HLS**: `hls.js` 1.7 (Apache-2.0, maintained) on Media Source Extensions in WebView2. It
    handles master and media playlists, adaptive quality (FR-008), AES-128 segments, MPEG-TS and
    fMP4 segments, and live playlist reloads.
  - **Progressive MP4 / WebM**: the `<video>` element directly, with codecs WebView2 supports on
    Windows 10/11 (H.264/AAC in MP4; VP8/VP9/AV1/Opus/Vorbis in WebM).
  - **Everything else** (MPEG-DASH, raw MPEG-TS over HTTP, RTMP, RTSP, unknown-length live
    progressive streams) is reported as "format not supported" (spec Assumptions).
- **Rationale**: HLS is what catalogs use. `hls.js` is the standard small engine for it, needs no
  native code, and runs inside the existing webview. MP4/WebM need nothing extra.
- **Alternatives considered**:
  - **video.js / Shaka Player**: larger. Shaka targets DASH and DRM, which this phase does not
    play.
  - **Native HLS in the webview**: not available in WebView2 on all supported Windows versions.
  - **`mpegts.js` for raw MPEG-TS**: a live TS stream has no end, and the gateway (R2) answers
    each request with a complete body, so it cannot stream an endless response. Deferred.
  - **libVLC / mpv through native code**: a native player window and a large binary dependency,
    out of proportion for this phase.

## R2 — Stream gateway: every request through the app

- **Decision**: the player never contacts a stream server itself. It loads everything from an
  asynchronous custom URI scheme `stream` (`http://stream.localhost/<session>/<resource>` on
  Windows, `stream://localhost/...` elsewhere). Rust answers each request:
  1. Look up the session (R5). Unknown or closed sessions get `404`.
  2. Look up `<resource>`, a number in that session's resource table. Only addresses found in
     the session's own playlists (or the channel address itself) are in the table, so the
     gateway is never an open proxy.
  3. Fetch it with the Phase 3 safe client (`net/`): `http`/`https` only, private, loopback and
     link-local addresses refused before connecting, DNS results and every redirect checked
     again, a timeout and a size cap per request.
  4. For playlists, rewrite every URI (variants, segments, `EXT-X-KEY`, `EXT-X-MAP`, media
     renditions) to `…/<session>/<n>` and add the absolute upstream address to the table.
  5. Return the body with the correct `Content-Type`, `Cache-Control: no-store`,
     `X-Content-Type-Options: nosniff` and the CORS header of R7.
- **Rationale**:
  - FR-014 needs the address-safety rules on every request, including after redirects. A webview
    fetching directly cannot be held to them.
  - The webview never learns a stream address (FR-015).
  - The CSP stays narrow: no `http:`/`https:` wildcard in `media-src` or `connect-src`.
  - Closing a session can cut every request at once (FR-006).
- **Alternatives considered**:
  - **Let the webview fetch streams**: no SSRF or redirect control; addresses exposed to the page
    and to the web inspector; needs a wildcard CSP.
  - **Local HTTP proxy on `127.0.0.1`**: could stream endless bodies. But it opens a port any
    local program can use, so it needs its own authentication; it is rejected for least
    privilege (Principle II).
  - **Rewrite only the first playlist**: misses later playlist reloads and redirects.

## R3 — Response sizes and progressive files

- **Decision**:
  - **Size caps per fetch**: playlists 2 MB (`MANIFEST_CAP`); segments and init segments 32 MB;
    keys 1 KB.
  - **Progressive MP4/WebM**: the `<video>` element sends `Range` requests. The gateway answers
    each with at most 4 MB as `206 Partial Content` with `Content-Range` and the total length,
    and fetches only that range upstream. If the server reports no length or does not support
    ranges, the stream is "format not supported" (an endless progressive stream cannot be served
    as whole responses).
- **Rationale**: the Tauri asynchronous protocol answers with a complete body. HLS segments are a
  few MB at most, and ranges keep MP4/WebM memory bounded.
- **Alternatives considered**:
  - **Whole-file responses**: unbounded memory.
  - **Tauri streaming responses**: not offered by the custom protocol API.

## R4 — Recognizing the format when Play is chosen

- **Decision**: `start_playback` fetches the channel address once through the gateway rules and
  decides from the bytes, reusing the Phase 3 code in `validation/`:
  - HLS playlist (`hls::is_hls`): DRM key formats or `SAMPLE-AES` → **protected**; otherwise
    **hls**. The body is kept so the player's first request needs no second fetch.
  - DASH manifest → **not supported** (protected when it declares content protection).
  - MP4 (`ftyp`) or WebM (EBML header), with `Accept-Ranges: bytes` and a length → **progressive**.
  - MPEG-TS sync bytes, other media, an HTML page, or anything else → **not supported**.
  - Network failures map to the reasons of R8.
- **Rationale**: one request settles the player type and catches protected and unsupported
  streams before the player opens (SC-002), using code already tested against these cases.
- **Alternatives considered**:
  - **Trust the file extension or the last check**: extensions lie, and checks may be old.
  - **Let the player find out**: slower and gives worse messages.

## R5 — Sessions and stopping

- **Decision**: a Tauri-free `PlaybackService` held in `AppState` keeps **at most one** session:
  - a random ID (UUID v4, 32 hex characters), the channel ID and stream key, the kind (hls or progressive);
  - the resource table: addresses in insertion order with a reverse map, at most 20,000 entries
    per session (oldest dropped; live playlists keep adding segments);
  - a `CancellationToken`; the last failure reason (R8); the start time; the first-playlist body.
- **Starting** a new session cancels the old one (FR-005). **Stopping** (`stop_playback`, closing
  the window, app exit) cancels the token. Every upstream fetch runs under `select!` with the
  token, so it aborts at once. The gateway answers `404` for the closed session, and the player
  is torn down in the same step (FR-006, SC-004: ≤ 2 s).
- **Rationale**: one session matches "one stream at a time". The random ID keeps a stale page
  from reaching a new session.
- **Alternatives considered**:
  - **Session per channel ID**: stale requests would reach the next playback of the same channel.

## R6 — Independence from scans; politeness

- **Decision**:
  - **No gates**: playback requests use the shared safe client (same connection pool, same
    address rules) but **not** the per-host gates or check slots.
  - **Timeouts**: each request is limited by the Network timeout setting (2–60 s, default 10 s).
    The player gives up if no media arrives within 15 s of Play (FR-010).
  - **Scans unchanged**: a scan does not wait for playback, and playback does not stop it
    (FR-016).
- **Rationale**: the gates exist for automated checks of many streams. One user watching one
  stream is ordinary viewing. Sharing the gates would let a scan delay segment requests (0.5 s
  spacing, 2 at a time), which breaks FR-016.
- **Alternatives considered**:
  - **Gates for playback too**: stalls during scans.
  - **Pause scans while playing**: needlessly slows checks and couples the two features.

## R7 — CSP and cross-origin requests

- **Decision**:
  - **CORS**: `hls.js` loads playlists and segments with `fetch`/XHR, a cross-origin request from
    the app origin (`http://tauri.localhost` on Windows, `tauri://localhost` elsewhere) to the
    stream scheme. Gateway responses carry `Access-Control-Allow-Origin` set to the request's
    `Origin` only when it is one of the app origins, otherwise no CORS header.
  - **CSP additions**:
    - `media-src 'self' blob: http://stream.localhost stream:` (MSE uses `blob:` URLs)
    - `connect-src` gains `http://stream.localhost stream:`
    - `worker-src 'self' blob:` (the `hls.js` transmuxing worker)
  - **Unchanged**: `script-src 'self'`. Capabilities stay `core:default` and `log:default`.
- **Rationale**: the narrowest policy that lets `hls.js` work. No stream origin is ever allowed
  directly.
- **Alternatives considered**:
  - **`hls.js` without a worker** (`enableWorker: false`): avoids `worker-src` but transmuxes on
    the main thread, which can stutter the UI. Kept as a fallback if WebView2 refuses the worker.

## R8 — Failure reasons

- **Decision**: one fixed list (data-model.md `PlaybackFailure`). The gateway records the last
  upstream failure of the session; when `hls.js` or the `<video>` element reports a fatal error,
  the frontend asks `playback_failure(session_id)` for it.

  | Reason | From |
  |---|---|
  | `unsupported` | R4 detection; `hls.js` `manifestIncompatibleCodecsError` / `bufferAddCodecError` / media decode errors; `<video>` `MEDIA_ERR_SRC_NOT_SUPPORTED` or `MEDIA_ERR_DECODE` |
  | `protected` | R4 detection, or a DRM key in a later playlist |
  | `refused` | HTTP 401, 403, 451, or other 4xx |
  | `not_found` | HTTP 404 or 410 |
  | `blocked_address` | the address or a redirect target is local or private (checked before any request) |
  | `no_answer` | connect or read timeout, DNS failure of the stream's host, HTTP 5xx, or nothing playing 15 s after Play |
  | `stream_stopped` | a stall that the one automatic reconnect did not fix (R9) |
  | `offline` | the browser reports no network, or every request fails to connect after the reconnect |

- **Rationale**: the same plain reasons for every route to failure. Codes, not addresses, reach the
  frontend and the log.

## R9 — Stalls and the single reconnect

- **Decision**:
  - **Watchdog**: a frontend watchdog watches `currentTime` while the player is not paused. If it
    does not advance for 8 s (or `hls.js` reports a fatal network error mid-stream), the player
    reconnects **once**: it destroys `hls.js` and loads the session's first playlist again from
    the live edge.
  - **Second failure**: another stall or a fatal error in the same playback ends with
    `stream_stopped` (or the reason of R8), with **Try again** and **Check again**.
  - **Retry limits**: `hls.js` internal retries are limited (2 per fragment or playlist) so the
    total stays within the 15 s rule.
- **Rationale**: FR-011 asks for exactly one automatic reconnect. A bounded watchdog avoids an
  endless spinner.

## R10 — Full screen without new webview permissions

- **Decision**: a command `set_player_fullscreen(on)` calls `WebviewWindow::set_fullscreen` from
  Rust. The player view already fills the window with CSS, so full screen only changes the window
  state. Closing the player or pressing Escape leaves full screen.
- **Rationale**: the webview's own window API would need the `core:window:allow-set-fullscreen`
  permission. A Rust command keeps capabilities at `core:default` and `log:default`.
- **Alternatives considered**:
  - **The HTML Fullscreen API**: in WebView2 it fills only the webview area and depends on host
    handling, so its behaviour across Windows versions is uncertain.

## R11 — Player view and state

- **Decision**:
  - **Overlay**: a `PlayerView` overlay rendered by `AppShell` above the routes, driven by a
    Zustand `playerStore` (session, channel summary, status, failure, volume, muted).
  - **Underlying page**: stays mounted, so Discover's search, filters, scroll and open detail
    panel are kept. It is `inert` while the player is open.
  - **Close**: focus returns to the Play button (or the card) it came from (FR-006).
  - **Controls**: hide after 3 s without pointer movement while playing; any key or pointer
    movement shows them. They never hide while focused, paused or failed. With reduced motion
    they appear and hide without fading.
  - **Keyboard** (FR-022): Space toggles pause, M mute, Up/Down volume ±10 %, F full screen,
    Escape leaves full screen or closes.
  - **Volume and mute**: stored as settings `player_volume` (0–100, default 100) and
    `player_muted` (default false). Not shown on the Settings page; Restore defaults resets them.
- **Rationale**: a full view over the app (Q3 = A) without unmounting the page is the simplest
  way to "return exactly where they were".

## R12 — Recently Played storage

- **Decision**:
  - **Table**: migration `0005_playback` (v5) adds `playback_history`, keyed by `stream_key`
    (stable across sources and refreshes, like playlists will be), with a name snapshot and
    `last_played_at`.
  - **Writing**: a row is written when the frontend reports the first frame
    (`playback_started(session_id)`), only while `keep_playback_history` is on. Upsert moves it
    to the top.
  - **Limit**: at most 200 rows, oldest pruned.
  - **Listing**: entries resolve `stream_key` to the primary channel of turned-on sources (Phase 4
    `is_primary`) for the current name, ID and health. Without one, the entry is shown as no
    longer available with the snapshot name.
  - **Turning the setting off**: the Settings page asks whether to delete existing history
    (`clear_playback_history`).
- **Rationale**: channel IDs depend on the source, so `stream_key` keeps history meaningful when a
  source is replaced or the same stream comes from another source.
- **Alternatives considered**:
  - **Store channel IDs**: history breaks when a source is removed and re-added.
  - **Store every play**: unbounded, and not needed for "newest first, each once".

## R13 — Logging

- **Decision**:
  - **Info**:
    - `playback started host=… kind=hls|progressive`
    - `playback stopped host=… secs=…`
    - `playback failed host=… reason=…`
  - **Debug, refusals only**: `stream request refused host=… reason=…`. Successful segment
    requests are not logged (one every few seconds would flood the log).
  - **Never logged**: paths, query strings and full addresses (FR-015, Principle II).

## R14 — Testing

- **Decision**:
  - **Rust unit tests**: playlist rewriting (relative and absolute URIs, variants, `EXT-X-KEY`,
    `EXT-X-MAP`, `#EXT-X-MEDIA` `URI=`, comments and unknown tags untouched), resource table
    limits, format detection, failure mapping, range header parsing.
  - **Rust integration tests** (`tests/playback.rs`, local `wiremock`):
    - start and serve a master → media → segment chain through the gateway
    - unknown session and unknown resource give 404
    - private address and redirect to a private address are blocked with no request
    - protected and DASH streams are refused at start
    - MP4 ranges come back as 206 chunks
    - stop cancels an in-flight segment request within 2 s
    - a running scan does not delay segment requests
    - logs contain hosts only
    - history is recorded only with the setting on
  - **Migrations**: `tests/migrations.rs` gains v4 → v5.
  - **Vitest**: `hls.js` mocked (jsdom has no MSE). Player controls and keys, each failure
    message, the 15 s start limit and the single reconnect (fake timers), focus return, volume
    persistence, the Recently Played page, and the history setting dialog.
  - **Manual**: real playback of a public test stream on Windows (SC-001) and a scan during
    playback (SC-003), in quickstart.md.
- **Rationale**: Principle IV. No automated test touches the internet.

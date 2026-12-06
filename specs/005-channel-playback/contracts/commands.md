# Contract: Tauri Commands (Phase 5 additions and changes)

Extends [004 contracts/commands.md](../../004-discovery-experience/contracts/commands.md).

- **Types and calls**: every type is generated with ts-rs into `src/lib/bindings/`, and the
  frontend calls commands only through `src/lib/tauri.ts`.
- **Errors**: `AppError` with a safe message.
- **Addresses**: no command or response contains a stream address; the player only ever sees
  stream-scheme URLs that name a session and a resource number.
- **Events**: no new events. The player and Recently Played reuse `channel-health-updated`
  (Phase 3) to update health labels.

## Types

```ts
type PlaybackKind = "hls" | "progressive";

type PlaybackFailure =
  | "unsupported" | "protected" | "refused" | "not_found"
  | "blocked_address" | "no_answer" | "stream_stopped" | "offline";

type PlaybackStart =
  | {
      status: "ready";
      sessionId: string;          // 32 hex chars
      kind: PlaybackKind;
      src: string;                // "http://stream.localhost/<sessionId>/0" (Windows) or "stream://localhost/<sessionId>/0"
      channel: PlayerChannel;
    }
  | { status: "failed"; failure: PlaybackFailure; channel: PlayerChannel };

type PlayerChannel = {
  id: string;
  name: string;
  healthStatus: HealthStatus;     // Phase 3
  lastCheckedAt: string | null;
  healthReason: HealthReason | null;
  hasLogo: boolean;
};

type RecentEntry = {
  streamKey: string;
  channelId: string | null;       // null: no longer available
  name: string;
  lastPlayedAt: string;           // RFC 3339
  countryName: string | null;
  hasLogo: boolean;
  healthStatus: HealthStatus | null;
  lastCheckedAt: string | null;
  healthReason: HealthReason | null;
};

type RecentPage = { total: number; offset: number; items: RecentEntry[] };
```

`Settings` and `SettingsPatch` gain `playerVolume: number` (0–100) and `playerMuted: boolean`;
`SettingKey` gains `"playerVolume" | "playerMuted"` (data-model.md `Settings.playerVolume`,
`Settings.playerMuted`).

## New commands

### `start_playback(channel_id: string) -> PlaybackStart`

1. **Stop**: stops any current session (FR-005).
2. **Look up**: loads the channel. A missing channel or a turned-off source gives `AppError`
   (`not_found` / `invalid`).
3. **Fetch and decide**: fetches the stream address once through the gateway rules
   (research.md R2, R4) and decides the kind or a failure.
4. **Result**: on success creates the session, logs `playback started host=… kind=…`, and
   returns `status: "ready"`. On a failure logs `playback failed host=… reason=…` and returns
   `status: "failed"` with the reason; no session remains.

Never changes health or history (FR-017).

### `stop_playback(session_id: string | null) -> void`

Cancels the session if it is the current one; in-flight upstream requests abort (research.md R5).
Logs `playback stopped host=… secs=…`. Unknown IDs are ignored. `null` stops whatever plays and
cancels a start still in progress (a Close while "Starting…", when no session ID exists yet).

### `playback_started(session_id: string) -> void`

Called by the player at the first frame. While `keep_playback_history` is on, upserts
`playback_history` for the session's stream and prunes it to 200 rows (data-model.md
`PlaybackHistory.lastPlayedAt`). Unknown or stale IDs are ignored.

### `playback_failure(session_id: string) -> PlaybackFailure | null`

The gateway's last recorded upstream failure for the session (research.md R8), or `null`.

### `set_player_fullscreen(on: boolean) -> void`

Sets the main window's full-screen state from Rust (research.md R10). No webview permission is
added.

### `list_recent(offset: number, limit: number) -> RecentPage`

Recently Played, newest first; `limit` 1–200. Entries resolve to the primary channel of a
turned-on source, or are unavailable (`channelId: null`) (data-model.md `PlaybackHistory`).

### `clear_playback_history() -> void`

Deletes every `playback_history` row.

## Changed commands

### `get_settings` / `update_settings` / `reset_settings` (changed)

- **New fields**: `playerVolume` (validated 0–100, `validation` error otherwise) and
  `playerMuted`.
- **Reset**: `reset_settings` resets them too.
- **History setting**: turning `keepPlaybackHistory` off does **not** delete history by itself;
  the UI asks and then calls `clear_playback_history`.

### App close

Closing the main window stops the current session before the app exits (FR-006).

## Stream protocol (not a command)

`GET http://stream.localhost/<session_id>/<n>` (Windows; `stream://localhost/...` elsewhere),
answered by `PlaybackService` (research.md R2, R3, R7).

| Case | Response |
|---|---|
| Method other than `GET` (or `OPTIONS` preflight) | `405` with `Allow: GET` (`OPTIONS`: `204` with the CORS headers) |
| Session unknown, stopped, or not current | `404` |
| `<n>` not in the session's resource table | `404` |
| `n = 0` on the first request | The playlist body fetched at start (no second fetch) |
| HLS playlist | `200`, `Content-Type: application/vnd.apple.mpegurl`, every URI rewritten to `…/<session_id>/<m>` |
| Segment, init segment or key | `200` with the upstream bytes (capped: 32 MB segments, 1 KB keys) and a content type by kind |
| Progressive with `Range` | `206` with at most 4 MB, `Content-Range`, `Accept-Ranges: bytes` |
| Upstream failure | `502` (or `404` for not found); the reason is recorded for `playback_failure` |
| Blocked address or redirect | `403`; nothing is contacted; reason `blocked_address` |
| A DRM key appears in a later playlist | `403`; reason `protected` |

Every response has:
- `Cache-Control: no-store`
- `X-Content-Type-Options: nosniff`
- `Access-Control-Allow-Origin: <Origin>`, only when the Origin is an app origin

Requests are not logged unless refused (`stream request refused host=… reason=…`, debug).

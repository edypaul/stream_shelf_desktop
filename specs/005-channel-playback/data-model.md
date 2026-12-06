# Data Model: Channel Playback (005)

Schema v4 → v5 through migration `0005_playback` (additive). Everything else is in memory.

## PlaybackHistory (table `playback_history`, new)

One row per stream the user has played, kept only while Keep playback history is on (FR-018).

| Field | Column | Type | Rules |
|---|---|---|---|
| `PlaybackHistory.streamKey` | `stream_key` | TEXT PRIMARY KEY | The Phase 2 normalized stream key; stable across sources and refreshes |
| `PlaybackHistory.channelName` | `channel_name` | TEXT NOT NULL | Snapshot of the clean name when last played; 1–200 characters; shown when the stream no longer exists |
| `PlaybackHistory.lastPlayedAt` | `last_played_at` | TEXT NOT NULL | RFC 3339 UTC with milliseconds; set when the first frame plays |

- **Index**: `playback_history_recent` on `last_played_at DESC`.
- **Writing**: upsert on `stream_key` (playing again moves it to the top). After each write, rows
  beyond the newest 200 are deleted.
- **Clearing**: `clear_playback_history` deletes every row; turning the setting off offers it.
- **No foreign key to `channels`**: entries survive source removal (FR-021).

### Recently Played entry (read model)

Built by joining `playback_history.stream_key` to the primary channel (`is_primary = 1`) of a
turned-on source:

| Field | Type | Notes |
|---|---|---|
| `streamKey` | string | Not shown; identifies the entry |
| `channelId` | string \| null | null when no turned-on source lists the stream: shown as "No longer available", without Play |
| `name` | string | Current clean name, or the snapshot |
| `lastPlayedAt` | string | "Played … ago" |
| `healthStatus`, `lastCheckedAt`, `healthReason` | as Phase 3 | Absent when unavailable |
| `hasLogo`, `countryName` | as Phase 4 cards | For the row's logo or initials |

Paged: `offset`, `limit` ≤ 200 (Principle V).

## Settings (existing table `settings`, two new keys)

| Field | Key | Type | Default | Rules |
|---|---|---|---|---|
| `Settings.playerVolume` | `player_volume` | integer | 100 | 0–100; validated by the backend like other ranges |
| `Settings.playerMuted` | `player_muted` | bool | false | |
| `Settings.keepPlaybackHistory` | `keep_playback_history` | bool | true | Existing; now takes effect (FR-020) |

- **Settings page**: the two new keys are not shown there. **Restore defaults** resets them with
  everything else.
- **Future hint**: Keep playback history loses its "Takes effect in a future update" hint.

## PlaybackSession (memory, `PlaybackService`)

At most one at a time (FR-005).

| Field | Type | Rules |
|---|---|---|
| `id` | string | 32 hex characters from a random UUID v4; new for every Play or Try again |
| `channelId` | string | The channel played |
| `streamKey` | string | For history |
| `kind` | `PlaybackKind` | `hls` or `progressive` |
| `resources` | ordered list of upstream addresses | Index 0 is the channel address (or its final redirect target); at most 20,000, oldest evicted; never sent to the webview |
| `firstBody` | bytes | The first playlist as rewritten at start; served once without a second fetch |
| `cancel` | cancellation token | Cancelled by stop, by a new start, at window close |
| `lastFailure` | `PlaybackFailure` or none | The latest upstream failure, for R8 |
| `startedAt` | instant | For the stopped log line |

### States (frontend `playerStore.status`)

```text
idle ──Play──▶ starting ──first frame──▶ playing ⇄ paused
                 │                         │
                 │ refused at start /      │ stall or fatal error
                 │ no media in 15 s        ▼
                 │                    reconnecting ──ok──▶ playing
                 ▼                         │ fails
               failed ◀────────────────────┘
any state ──Close / Escape / new Play / app close──▶ idle (session stopped)
failed ──Try again──▶ starting (new session)
```

`reconnecting` happens at most once per session (FR-011).

## PlaybackKind (enum)

`hls` | `progressive` (MP4 or WebM with byte ranges).

## PlaybackFailure (enum)

Shared by backend and frontend (ts-rs). Messages from [contracts/ui.md](contracts/ui.md).

| Value | Meaning |
|---|---|
| `unsupported` | Format or codec the player cannot play (includes DASH, raw MPEG-TS, HTML pages) |
| `protected` | DRM-protected; never worked around (FR-012) |
| `refused` | The server refused (401, 403, 451, other 4xx) |
| `not_found` | 404 or 410 |
| `blocked_address` | Local, loopback, link-local or private address, also after a redirect; nothing contacted |
| `no_answer` | Timeout, DNS failure, 5xx, or nothing playing within 15 s |
| `stream_stopped` | Stalled again after the one reconnect |
| `offline` | No internet connection |

## Relationships

- `playback_history.stream_key` ↔ `channels.stream_key` (logical, not a foreign key; many channel
  rows may share a key, the primary one is shown).
- Playback never writes `channels`, `health_checks` or scan rows (FR-017).

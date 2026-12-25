# Command Contract: MPEG-TS Playback (010)

Types are in [../data-model.md](../data-model.md). No new commands; three change shape, and the
stream protocol gains live sessions. Capabilities stay `core:default` and `log:default`.

## Changed commands

| Command | Change |
|---|---|
| `start_playback(channelId)` / `play_playlist_entry(entryId)` | May return `kind: "live_ts"` or `"live_audio"`, and `soundNote`. A failed result may be `unsupported_video` with `detail`. Recognition reads the first bytes and the PMT (up to 2 MB, within the Network timeout setting) from one connection that then stays open for the session |
| `discover_channels(query)` and the browse/list commands that take `HealthFilter` | Accept `health: "cannot_play"`; `playable` now leaves out channels with `cannotPlay` |
| `discover_facets(query)` | `health` counts include `cannot_play` |
| Every command returning channel cards, summaries, details, player channels, Recently Played or playlist entries | Each item has `cannotPlay: CannotPlay \| null` |
| `get_home()` | Featured, genre rows and the playable count leave out channels with `cannotPlay` |
| `stop_playback()` | Also ends a live session's upstream connection within 2 s |
| `playback_failure(sessionId)` | May answer `stream_stopped` when a live stream stalls (no bytes for 10 s) or ends |

Health events (`channel-health-updated`) carry `cannotPlay` with each update.

## Stream protocol (changed)

`GET http://stream.localhost/<session_id>/<n>` as in 005, plus for `live_ts` and `live_audio`
sessions:

| Case | Response |
|---|---|
| `n = 0` | `200`, `Content-Type: application/vnd.apple.mpegurl`: a live playlist (`#EXT-X-VERSION:3`, `#EXT-X-TARGETDURATION:6`, `#EXT-X-MEDIA-SEQUENCE:<first>`, up to 5 `#EXTINF` entries pointing at `…/<session_id>/<seq + 1>`, never `#EXT-X-ENDLIST`). Before the first segment is finished it waits up to 15 s for it (8 s until validation T2 showed slow-starting broadcast streams needing longer), then answers with what it has |
| `n = seq + 1` of a kept segment | `200`, `Content-Type: video/mp2t` (`audio/aac` or `audio/mpeg` for `live_audio`), the segment's bytes |
| `n` of a segment already dropped, or not yet made | `404` |
| Upstream stalled (no bytes for 10 s), ended, or failed | the reason is recorded (`stream_stopped`, or the fetch reason); `n = 0` answers `502` |
| Player stopped asking for the playlist for 20 s | the session's upstream connection is closed; later requests `404` |

Headers as in 005 (`no-store`, `nosniff`, CORS for app origins only). Segment and playlist
requests are not logged unless refused.

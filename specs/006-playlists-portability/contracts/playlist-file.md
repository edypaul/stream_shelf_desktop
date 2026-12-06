# Contract: StreamShelf Playlist File, Version 1

The portable file written by `export_playlists` and read by `preview_playlist_import`
(spec FR-018–FR-030, research.md R8, R9).

- **Encoding**: UTF-8 JSON, no byte order mark expected (one is ignored on reading).
- **Extension**: `.streamshelf.json`. The reader does not rely on the extension.
- **Size**: readers refuse files over 10 MB before parsing.

## Shape

```json
{
  "format": "streamshelf-playlists",
  "version": 1,
  "exportedAt": "2026-12-06T12:00:00.000Z",
  "app": "StreamShelf 0.1.0",
  "playlists": [
    {
      "name": "Morning News",
      "description": "",
      "createdAt": "2026-12-01T08:00:00.000Z",
      "updatedAt": "2026-12-06T07:30:00.000Z",
      "channels": [
        {
          "name": "Example News",
          "streamUrl": "https://example.org/live.m3u8",
          "logoUrl": null,
          "countryCode": "GB",
          "languages": ["en"],
          "genres": ["news"],
          "sourceName": "Example public catalog",
          "channelId": "ch_0123456789abcdef0123456789abcdef"
        }
      ]
    }
  ]
}
```

## Fields

| Path | Type | Required | Reader rules |
|---|---|---|---|
| `format` | string | yes | Must equal `"streamshelf-playlists"`, else "This is not a StreamShelf playlist file." |
| `version` | integer | yes | `1` only; higher → "made by a newer version"; lower or not an integer → not a StreamShelf file |
| `exportedAt` | string | no | Shown in the preview when it is a valid RFC 3339 time |
| `app` | string | no | Ignored |
| `playlists` | array | yes | 0 or more; more than 500 → limit problem in the preview |
| `playlists[].name` | string | yes | Trimmed, control characters removed, cut to 100; empty after cleaning → "Unnamed playlist" |
| `playlists[].description` | string | no | Cleaned (line breaks kept), cut to 500 |
| `playlists[].createdAt`, `updatedAt` | string | no | Kept when valid RFC 3339, else the import time |
| `playlists[].channels` | array | yes | In order; more than 5,000 → limit problem |
| `channels[].name` | string | yes | Cleaned, cut to 200; missing or empty → skipped `missing_name` |
| `channels[].streamUrl` | string | yes | Phase 2 `validate_stream_url`; missing → `missing_url`; else its `SkipReason` |
| `channels[].logoUrl` | string \| null | no | Phase 2 `validate_logo_url`; invalid → dropped, channel kept |
| `channels[].countryCode` | string \| null | no | Phase 2 country normalizer; unknown → null |
| `channels[].languages` | string[] | no | Phase 2 language normalizer (ISO 639-1, or 639-2/T when there is no 639-1 code); unknown codes dropped |
| `channels[].genres` | string[] | no | The app's genre values; unknown → `other` (once) |
| `channels[].sourceName` | string \| null | no | Cleaned, cut to 100 |
| `channels[].channelId` | string \| null | no | Used only as a matching fallback (R9) |

- Unknown fields anywhere are ignored (forward-compatible within version 1).
- A wrong JSON type for a required field, or invalid JSON → "This file is damaged: …" with a
  short reason such as "line 12: expected a list". No partial import happens.
- Text is never interpreted as markup or executed (FR-029).

## Writer rules

- Playlists in the order of `list_playlists` (name A–Z) for Export all, or the single playlist.
- Channels in position order, with their snapshot details refreshed first (R4).
- `languages` and `genres` always present (possibly empty); absent values written as `null`.
- No health, check times, scan data, playback history, settings or playlist IDs (FR-019).
- Pretty-printed with two-space indentation, ending with a newline.

## M3U export (FR-020)

```text
#EXTM3U
#EXTINF:-1 tvg-logo="https://example.org/logo.png" tvg-country="GB" tvg-language="en" group-title="News",Example News
https://example.org/live.m3u8
```

- One `#EXTINF` and address pair per entry, in order; attributes omitted when empty.
- Quotes, commas in attribute values and line breaks are removed; genres joined with `;` in
  `group-title` using their display names.
- Entries whose saved address fails `validate_stream_url` are left out and counted.
- The Phase 2 importer reads this output back with the same stream keys (round-trip test).

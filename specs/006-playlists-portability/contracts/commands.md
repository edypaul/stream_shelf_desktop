# Contract: Tauri Commands (Phase 6 additions)

Extends [005 contracts/commands.md](../../005-channel-playback/contracts/commands.md).

- **Types and calls**: every type is generated with ts-rs into `src/lib/bindings/`; the frontend
  calls commands only through `src/lib/tauri.ts`.
- **Errors**: `AppError` with a safe, user-readable message. New messages are listed per command.
- **Addresses**: no command or response contains a stream address, stream key or file path.
  Entries are named by `entryId` (research.md R2); files by their file name only.
- **Dialogs**: open and save dialogs are opened in Rust; the webview passes no paths and gains no
  capability (research.md R11).
- **Events**: none new. Pages re-read after their own changes and when they regain focus; health
  labels update from `channel-health-updated` (Phase 3).

## Types

```ts
type PlaylistSummary = {
  id: string;                 // "pl_" + 32 hex
  name: string;
  description: string;
  entryCount: number;
  createdAt: string;          // RFC 3339
  updatedAt: string;
};

type PlaylistEntry = {
  entryId: string;            // "pe_" + 32 hex
  position: number;           // 0-based
  name: string;               // current name when connected, else saved name
  channelId: string | null;   // primary channel when connected; null = Not in your sources
  countryName: string | null;
  hasLogo: boolean;           // only when connected (logos of unconnected entries are never fetched)
  healthStatus: HealthStatus | null;     // null when not connected
  lastCheckedAt: string | null;
  healthReason: HealthReason | null;
  sourceName: string | null;
};

type PlaylistEntryPage = { total: number; offset: number; items: PlaylistEntry[] };

type PlaylistMembership = { id: string; name: string; contains: boolean; full: boolean };

type AddToPlaylistResult =
  | { status: "added"; playlist: PlaylistSummary }
  | { status: "already_there"; playlist: PlaylistSummary };

type ExportOutcome =
  | { status: "cancelled" }
  | { status: "saved"; fileName: string; playlists: number; entries: number; leftOut: number };

type ImportSkipReason =
  | "missing_name" | "missing_url" | "invalid_url" | "unsupported_scheme"
  | "url_has_credentials" | "field_too_long";

type ImportPreviewPlaylist = {
  index: number;              // position in the file
  name: string;               // cleaned
  total: number;              // channels that will be imported
  inSources: number;          // matched to a channel a turned-on source lists
  newToYou: number;           // total - inSources
  skipped: { reason: ImportSkipReason; count: number }[];
  duplicates: number;         // same stream twice in this playlist
  trimmed: number;            // fields cut to their limits
  match: { playlistId: string; name: string; entryCount: number } | null;
  alreadyThere: number;       // when match: channels the existing playlist already holds
};

type ImportPreview =
  | { status: "cancelled" }
  | {
      status: "ready";
      token: string;
      fileName: string;
      exportedAt: string | null;
      playlists: ImportPreviewPlaylist[];
      limitProblem: string | null;   // set when applying would exceed FR-010; import is refused
    };

type ImportChoice = { index: number; mode: "merge" | "new" };   // "merge" only when match != null

type ImportResult = {
  created: PlaylistSummary[];
  merged: { playlist: PlaylistSummary; added: number }[];
  skipped: number;
};
```

## Playlists

| Command | Args | Returns | Notes |
|---|---|---|---|
| `list_playlists` | — | `PlaylistSummary[]` | All playlists (≤ 500, so not paged), by name A–Z ignoring case (FR-004) |
| `create_playlist` | `name`, `description?` | `PlaylistSummary` | FR-001/FR-002. Errors: "Enter a playlist name.", "Playlist names can be up to 100 characters.", "A playlist with this name already exists.", "You can have up to 500 playlists." |
| `update_playlist` | `playlistId`, `name?`, `description?` | `PlaylistSummary` | Rename and/or describe; same name errors; "Descriptions can be up to 500 characters." Sets `updatedAt` |
| `delete_playlist` | `playlistId` | `null` | FR-003; entries go with it; channels untouched |
| `get_playlist` | `playlistId` | `PlaylistSummary` | Not found: "This playlist no longer exists." |
| `list_playlist_entries` | `playlistId`, `offset`, `limit` (1–200) | `PlaylistEntryPage` | In position order; refreshes snapshots of the returned connected rows (R4) |

## Entries

| Command | Args | Returns | Notes |
|---|---|---|---|
| `playlists_for_channel` | `channelId` | `PlaylistMembership[]` | For the Add to playlist menu; `full` when the playlist has 5,000 entries |
| `add_to_playlist` | `playlistId`, `channelId` | `AddToPlaylistResult` | Appends (FR-005, FR-006). Errors: "This playlist is full (5,000 channels)." |
| `create_playlist_with_channel` | `name`, `channelId` | `PlaylistSummary` | "New playlist…" in the menu: create and add in one transaction |
| `remove_from_playlist` | `playlistId`, `entryId` | `PlaylistSummary` | Closes the gap; sets `updatedAt` |
| `undo_remove_from_playlist` | `playlistId`, `entryId` | `PlaylistSummary` | Puts back the entry removed last from that playlist at its old position (clamped), with its saved details. The removed row is kept in memory for 10 minutes, the 20 most recent removals in all; afterwards: "This can no longer be undone." |
| `remove_channel_from_playlist` | `playlistId`, `channelId` | `PlaylistSummary` | Unchecking in the menu (by the channel's stream) |
| `move_playlist_entry` | `playlistId`, `entryId`, `toPosition` | `{ position: number; total: number }` | FR-011; `toPosition` clamped to `0..total-1`; returns the final position for "Moved to N of M" |
| `play_playlist_entry` | `playlistId`, `entryId` | `PlaybackStart` (Phase 5) | R12: connected → as `start_playback(channelId)`; otherwise from the saved address, same rules. `PlayerChannel.id` is the entry ID and `healthStatus` is `unknown` with a `notInSources` flag (below) |

`PlayerChannel` (Phase 5) gains `notInSources: boolean` (false for every Phase 5 path), so the
player shows "Not in your sources" and hides Check again for such entries.

## Export and import

| Command | Args | Returns | Notes |
|---|---|---|---|
| `export_playlists` | `playlistIds: string[] \| null` | `ExportOutcome` | `null` = all, in list order. Save dialog "StreamShelf playlists (*.streamshelf.json)"; writes [playlist-file.md](playlist-file.md) version 1 atomically (FR-018, FR-019, FR-021). Error: "The file could not be saved: <reason>." |
| `export_playlist_m3u` | `playlistId` | `ExportOutcome` | Save dialog "M3U playlist (*.m3u)"; `leftOut` counts entries without a usable address (FR-020) |
| `preview_playlist_import` | — | `ImportPreview` | Open dialog; checks size (≤ 10 MB), format, version, structure; nothing is written (FR-022–FR-025, FR-028). Errors: "This file is larger than 10 MB.", "This is not a StreamShelf playlist file.", "This file was made by a newer version of StreamShelf.", "This file is damaged: <short reason>." |
| `apply_playlist_import` | `token`, `choices: ImportChoice[]` | `ImportResult` | One transaction (FR-030). Missing choices default to merge when matched, else new. Errors: "This preview has expired. Choose the file again.", the limit message |
| `cancel_playlist_import` | `token` | `null` | Drops the preview; unknown tokens are ignored |

- **Busy**: only one export or import dialog at a time; a second call while one is open returns
  `AppError::busy` ("Another file dialog is already open.").
- **No network**: none of these commands uses the network client, the logo cache or the scan
  (FR-029, SC-005).

## Logs (FR-032)

| Event | Line (INFO) |
|---|---|
| Create / rename / delete | `playlist created entries=0`, `playlist renamed`, `playlist deleted entries=N` (no names) |
| Add / remove / move | DEBUG only: `playlist entry added`, `… removed`, `… moved` |
| Export | `playlists exported format=json playlists=N entries=N file=<file name>` |
| Import | `playlist import previewed playlists=N channels=N skipped=N`, `playlist import applied created=N merged=N added=N` |
| Refused file | `playlist import refused reason=too_large\|not_streamshelf\|newer_version\|damaged` |

No line contains a playlist name, channel name, address, or folder.

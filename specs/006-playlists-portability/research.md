# Research: Playlists and Portability (006)

Decisions for [plan.md](plan.md). Each lists the decision, why, and what else was considered.

## R1 — Entry identity: the stream key, not the channel ID

- **Decision**: a playlist entry is identified by the channel's **stream key** (the Phase 2
  normalized stream address, `discovery::stream_url::validate_stream_url(..).key`). Each playlist
  holds a stream key at most once. The entry also stores the last channel ID it was connected to,
  for export and as an import fallback.
- **Rationale**:
  - Channel IDs are `sha256(source_id + stream_key)` (Phase 2 `identity::channel_id`). They
    change when a source is removed and added again, and differ between devices, so an entry
    keyed by channel ID would be lost on an ordinary source re-add (FR-012, SC-004).
  - The stream key is already the identity Discover uses to combine one stream listed by several
    sources (Phase 4 `is_primary`), and Recently Played uses it too (Phase 5 R12). Using it here
    makes "Not in your sources" and reconnection exactly the same rule as Recently Played's "No
    longer available".
  - Two catalog channels with the same stream count as one entry (spec Edge Cases).
- **Alternatives considered**:
  - **Keep `playlist_channels` keyed by `channel_id`** (0001 schema): breaks on source re-add and
    on import from another device.
  - **A global "saved channel" table shared by playlists**: one more table and lifecycle without
    a user-visible gain; per-entry snapshots are small.

## R2 — Opaque entry IDs at the bridge

- **Decision**: the webview sees entries by an **entry ID** `pe_` + the first 32 hex characters
  of SHA-256(stream key), never by the stream key or address. Commands take `(playlistId,
  entryId)`.
- **Rationale**: Phase 5 kept stream addresses out of the webview, commands, events and logs
  (005 FR-015). A stream key *is* a normalized address and can carry tokens in its query. Hashing
  keeps the bridge free of addresses while staying deterministic, so the same stream has the
  same entry ID in every playlist.
- **Note**: Phase 5's `RecentEntry.streamKey` does cross the bridge. It is not shown, but it is an
  address. Changing it is out of scope here; it is recorded as a follow-up for Phase 7 hardening.
- **Alternatives considered**: random row IDs (needs one more column and lookup, no benefit);
  positions as IDs (change on every move).

## R3 — Connection to channels: computed on read

- **Decision**: an entry is **connected** when a channel with its stream key has
  `is_primary = 1` (that is, a turned-on source lists it). Queries LEFT JOIN
  `playlist_entries.stream_key` to the primary channel, as `db::history::list_recent` does. There
  is no stored "resolved" flag.
- **Rationale**: primaries are already recomputed inside every source import, toggle and removal
  transaction (Phase 4 `discovery::primary`). Computing connection on read means reconnection is
  automatic and immediate (FR-014, Story 3 scenario 3) and cannot drift. Scans never touch
  `playlist_entries` (FR-012).
- **Alternatives considered**: a `resolved_channel_id` column updated by import and toggle code
  (more write paths to keep correct, and a stale value would lie about availability).

## R4 — Saved details (snapshots) and keeping them current

- **Decision**: each entry stores a snapshot: name, stream address (original text), logo address,
  country code, languages, genres, source name, channel ID, and when it was added. The snapshot
  is written when the entry is added or imported, and **refreshed from the connected channel**:
  - when a playlist's entries are read (one `UPDATE … FROM` per page, only for rows whose values
    differ), and
  - before an export (the whole playlist).
- **Rationale**: FR-013 needs details for entries that no source lists; FR-017 needs exports to
  carry current details. Refreshing at read and export time avoids hooking the import, refresh
  and normalization code paths, and the rows touched are only the ones being shown or exported.
  Refreshing does not change `playlists.updated_at` (it is not a user change).
- **Alternatives considered**: refreshing inside every source import (touches the hot import path
  and every playlist, for data nobody may look at); storing no snapshot (loses entries when
  sources go).

## R5 — Positions and moves

- **Decision**: `position` is a dense 0-based integer per playlist, maintained in Rust inside one
  transaction: add appends at `count`; remove closes the gap; a move from `i` to `j` shifts the
  rows between them by one and sets the moved row to `j`. A `(playlist_id, position)` index
  serves ordered paging. Every mutation sets `playlists.updated_at`.
- **Rationale**: at most 5,000 entries per playlist (FR-010), so a move rewrites at most 5,000
  small rows in one transaction, well under the 100 ms budget. Dense positions make "position N
  of M" announcements and paging by offset trivial.
- **Alternatives considered**: fractional or gap-based positions (fewer writes, but renormalizing
  and the off-by-one risks are not worth it at this size); linked lists (no ordered paging).
- **Invariant test**: after any sequence of add, remove, move and merge, positions are exactly
  `0..n` with no gaps or duplicates (property-style unit test).

## R6 — Reordering in the UI: pointer drag plus keyboard, no new package

- **Decision**:
  - **Drag**: each row has a drag handle. Dragging uses pointer events (`pointerdown` with pointer
    capture, `pointermove`, `pointerup`), shows a drop line between rows, auto-scrolls near the
    list's edges, and on drop calls `move_playlist_entry` once. Escape cancels a drag.
  - **Keyboard**: on a focused row, Alt+Up / Alt+Down move one place, Alt+Home / Alt+End move to
    top and bottom. The row's menu has Move up, Move down, Move to top and Move to bottom. Focus
    stays on the moved row; a polite live region says "Moved to N of M".
  - The list is virtualized with `@tanstack/react-virtual` (already used by Discover).
- **Rationale**:
  - HTML5 drag-and-drop does not reach the page on Windows while Tauri's window drag-drop handler
    is on (the default, `dragDropEnabled: true`). Turning it off would change app-wide behaviour
    for one list.
  - Pointer events work with a virtualized list, need no package, and are easy to test.
- **Alternatives considered**: `@dnd-kit/sortable` (a good library, but a new dependency, and
  virtualization support needs extra work); HTML5 DnD with `dragDropEnabled: false` (as above).

## R7 — Add to playlist menu

- **Decision**: add `@radix-ui/react-dropdown-menu` (MIT, same family as the Radix Dialog,
  AlertDialog and Switch already used) for the Add to playlist menu: checkbox items for each
  playlist (checked = contains), then "New playlist…" which opens a small naming dialog and adds
  the channel to the new playlist.
- **Rationale**: a menu with checkable items, typeahead, roving focus and correct ARIA is exactly
  what Radix provides; hand-writing it would duplicate that and risk accessibility bugs (FR-031).
- **Alternatives considered**: a Radix Dialog listing playlists (heavier interaction for a
  one-click action); a custom menu (accessibility risk).
- **Implementation notes** (found in Phase 3):
  - All Radix packages must share one copy of `react-dismissable-layer` and
    `react-focus-scope`, or a menu inside a dialog (detail panel, player) loses focus and Escape
    closes both. Dialog, AlertDialog and Switch were raised to the versions the menu uses;
    `npm ls @radix-ui/react-dismissable-layer` must show a single version.
  - The Add to playlist menu stays modal (it lives inside dialogs) and opens its naming dialog
    from `onCloseAutoFocus`, after the menu has closed. Menus on the playlist pages, outside
    any dialog, are non-modal because they open dialogs directly.

## R8 — The playlist file format (version 1)

- **Decision**: JSON, UTF-8, pretty-printed, file extension `.streamshelf.json` (filter
  "StreamShelf playlists"). Shape in [contracts/playlist-file.md](contracts/playlist-file.md):
  `format: "streamshelf-playlists"`, `version: 1`, `exportedAt`, `app`, and `playlists[]` with
  `name`, `description`, `createdAt`, `updatedAt` and ordered `channels[]` holding `name`,
  `streamUrl`, `logoUrl`, `countryCode`, `languages`, `genres`, `sourceName` and `channelId`.
- **Rationale**: follows product spec §6.8. No playlist `id` (playlists match by name: spec
  Clarifications). Health, check results and history are left out (FR-019). Fields are camelCase
  to match the rest of the app's contracts.
- **Versioning**: readers accept `version` 1 only; a higher version gives "This file was made by
  a newer version of StreamShelf." Unknown fields are ignored, so a later version 1 writer can add
  optional fields without breaking older readers.
- **Alternatives considered**: M3U as the backup format (loses description, times, and playlist
  boundaries); a zipped bundle (no need, no binary content).

## R9 — Import: parse once, preview, then apply

- **Decision**:
  - `preview_playlist_import` opens the native open dialog in Rust (as Phase 2 does for sources),
    checks the size before reading (≤ 10 MB), parses with `serde_json` into typed structs, cleans
    each field, matches entries against channels and playlists, and keeps the parsed result in
    memory under a random token. It returns only counts, names and choices; no addresses.
  - `apply_playlist_import(token, choices)` writes everything in **one transaction** and drops the
    token. `cancel_playlist_import(token)` drops it. Only one preview is kept; a new preview
    replaces it, and it expires after 30 minutes.
  - Cleaning: names and descriptions are trimmed, control characters removed, cut to their limits
    (100 / 500 for playlists; 200 for channel names, matching Phase 2), and counted as trimmed.
    Stream addresses must pass Phase 2 `validate_stream_url` (http/https, a host, no user name or
    password, ≤ 2,048 characters), otherwise the channel is skipped with that reason. Logo
    addresses use `validate_logo_url` (invalid ones are dropped, not skipped). Country codes and
    languages pass the Phase 2 normalizers; unknown values are dropped. Genres outside the app's
    list become Other.
  - Matching: an entry is "in your sources" when a primary channel has the same stream key; the
    file's `channelId` is a fallback when the key matches no channel but the ID does. A playlist
    matches an existing one when the trimmed, lower-cased names are equal (R10).
  - Duplicates inside one file playlist (same stream key twice) keep the first and count the rest
    as duplicates.
- **Rationale**: the preview must not change anything (FR-022) yet the apply must see exactly what
  was previewed. Keeping the parsed file in memory avoids re-reading a file that may have changed
  and keeps the webview from ever holding addresses. One transaction gives all-or-nothing
  (FR-030).
- **No network**: nothing in this path calls `Net`, the logo cache or the scan. A test asserts
  that the scan queue and `Net` see no request during preview and apply (SC-005).
- **Alternatives considered**: sending the parsed file to the webview and back (exposes addresses,
  allows tampering); applying per playlist (partial imports).

- **Implementation notes (Phase 7)**:
  - The `channelId` fallback takes over the channel's stream: the entry is saved with that
    channel's stream key and current details, so it is connected at once. Two entries that end
    on the same stream this way count as duplicates.
  - A file that cannot be opened or read is refused with "This file could not be read."
    (`reason=unreadable`), next to the four refusals of the contract.
  - The header is checked in a first pass that skips everything else, then the whole file is
    read into the version 1 types, so a damaged file still reports its line.
  - `limitProblem` assumes the default choices (merge when matched). Apply checks the limits
    again with the actual choices and refuses with the same messages.
  - A failed apply keeps the preview, so the same token can be applied once the cause is gone;
    a successful apply, Cancel, a new preview or 30 minutes drop it.
  - The "Creates “Name (2)”" hint shows the first candidate; the name actually used is the first
    free one.
  - After an import, the playlist opens when exactly one playlist was created or merged;
    otherwise My Playlists reloads. A refused file shows the alert "This file can't be
    imported" with the message and OK.
  - Test builds compile `serde_json`, `url` and `idna` at opt-level 3 (as `libsqlite3-sys`
    already was), so the 10 MB preview test (SC-007) measures realistic timings: about 1.2 s in
    a debug build.

## R10 — Name uniqueness and "Name (2)"

- **Decision**: `playlists.name_key` holds the trimmed, Unicode-lower-cased name (Rust
  `str::to_lowercase`) with a UNIQUE index. Create and rename check it inside the transaction and
  return a clear "A playlist with this name already exists." error. Import as new picks the first
  free "Name (2)", "Name (3)", …, trimming the base so the result stays ≤ 100 characters.
- **Rationale**: SQLite `NOCASE` folds ASCII only; names are often in other scripts. A stored key
  keeps the rule in one place and is enforced by the database.
- **Alternatives considered**: case-sensitive uniqueness (two "News" playlists that look alike);
  allowing duplicates (makes import matching ambiguous).

## R11 — Export: native save dialog, atomic write, M3U

- **Decision**:
  - The save dialog is opened from Rust with a suggested file name (`<playlist name>.streamshelf.json`
    or `StreamShelf playlists <date>.streamshelf.json`; `<name>.m3u` for M3U) with characters
    Windows does not allow in names replaced.
  - The file is written to a temporary file in the same folder, flushed, then renamed over the
    target, so a failure leaves no partial file (FR-021). On failure the temporary file is
    removed.
  - **M3U**: `#EXTM3U`, then per entry `#EXTINF:-1 tvg-logo="…" tvg-country="…"
    tvg-language="…" group-title="…",<name>` and the stream address on the next line. Quotes and
    line breaks are removed from attribute values and names. Genres join with `;`. Entries whose
    saved address no longer passes `validate_stream_url` are left out and counted.
  - Logs: `playlists exported count=… entries=… format=json|m3u` and the file name only, never
    the folder or the contents (FR-032).
- **Rationale**: the dialog in Rust keeps the webview without filesystem or dialog permissions
  (constitution Principle II; same as Phase 2). The M3U output is readable by the Phase 2 importer,
  so adding it as a source reconnects every entry (spec Assumptions).
- **Alternatives considered**: `tauri-plugin-fs` with write scopes (a new capability; refused by
  Principle II); writing in place (partial files on failure).

- **Implementation notes (Phase 6)**:
  - Rows are read and snapshots refreshed before the save dialog opens, so a playlist that no
    longer exists fails without showing a dialog.
  - Export and import share their own one-dialog guard ("Another file dialog is already open."),
    separate from the source import lock, so a running source import does not block an export.
  - Characters Windows does not allow in names become `_`; trailing dots and spaces are removed;
    an empty result becomes "Playlist". A chosen name without a fitting extension gets
    `.streamshelf.json` or `.m3u`.
  - M3U: languages join with `;` (the Phase 2 importer splits on `;`); a saved address with a
    control character is left out like an invalid one.
  - The stream-address note is shown after the first JSON export of each app run only.
  - Error toasts show the backend message as is: "The file could not be saved: <reason>." for
    write failures (the reason never holds a path), and the busy or "no longer exists" message
    otherwise.

## R12 — Playing an entry that is not in your sources

- **Decision**: new command `play_playlist_entry(playlistId, entryId)`:
  - **Connected entry**: identical to `start_playback(channelId)` for the primary channel.
  - **Not connected**: starts a Phase 5 session from the entry's saved stream address through the
    same `PlaybackService::start` path and `Net` policy (private and local addresses refused, size
    caps, redirect re-checks). The player shows the saved name and a "Not in your sources" chip
    instead of health; there is no Check again (nothing to store the result on).
  - History records the stream key like any play.
- **Rationale**: Clarification 2 allows playing on request only. Reusing the Phase 5 session
  keeps every safety rule in one place. No logo is fetched for unconnected entries: the logo cache
  downloads only for channels, so an imported logo address is never fetched (FR-029; initials are
  shown instead).
- **Alternatives considered**: refusing to play unconnected entries (Clarification 2 chose
  otherwise); creating a hidden channel row to reuse `start_playback` (would leak into Discover
  queries and scans).

## R13 — Confirmations: a small toast region, no package

- **Decision**: add a minimal `Toaster` in the app shell: one polite `role="status"` region (and
  an assertive one for errors), at most 3 toasts, each 8 s, paused while hovered or focused, with
  an optional action button (Undo) and Close. A tiny Zustand store `toastStore` exposes
  `show({ message, action?, tone })`.
- **Rationale**: Phase 6 is the first feature with quick confirmations (added, removed, exported,
  imported) and Undo (contracts/ui.md). Earlier phases showed results inline. Eight seconds and
  hover/focus pausing meet WCAG 2.2.1 (timing adjustable) for the Undo action.
- **Alternatives considered**: `@radix-ui/react-toast` (fine, but one more package for ~80 lines
  of code); inline messages only (no place for Undo on the playlist page).

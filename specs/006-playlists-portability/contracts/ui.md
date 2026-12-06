# Contract: UI (Phase 6)

Extends [005 contracts/ui.md](../../005-channel-playback/contracts/ui.md). Wording below is
exact unless marked as an example. Every control is reachable by keyboard and named for screen
readers (FR-031); colour is never the only signal.

## My Playlists (`#/playlists`, replaces the placeholder)

- **Heading** "My Playlists"; buttons **New playlist**, **Import playlists…**, **Export all…**
  (Export all is disabled with no playlists).
- **List** (`<ul aria-label="My Playlists">`): one row per playlist, name A–Z ignoring case.
  Each row: name (`dir="auto"`), "N channels" ("1 channel"), "Updated 5 minutes ago" (full time
  on hover and focus), and a **More actions for <name>** menu: Open, Rename, Export…, Export as
  M3U…, Delete…. Enter on the row opens it.
- **Empty**: "No playlists yet" / "Create a playlist, then add channels from their details." with
  New playlist and Import playlists….
- **New playlist / Rename** dialog: "Name" (required, 100 max, counter at 80+) and "Description
  (optional)" (500 max). Buttons Create / Save and Cancel. Errors under the field with
  `aria-describedby`.
- **Delete** (`alertdialog`): "Delete “<name>”?" / "The playlist and its order are deleted.
  Channels stay in your sources." Buttons Cancel (focused first) and Delete.

## Playlist page (`#/playlists/:id`)

- **Header**: name (h1), description (if any), "N channels · Updated …", and buttons **Rename**,
  **Export…**, **More** (Export as M3U…, Delete…).
- **List**: virtualized (`role="list"`, `aria-label="<name> channels"`), rows in saved order.
  Each row:
  - drag handle (`button`, "Reorder <channel name>"),
  - position number (visual only),
  - logo or initials (connected entries only show logos),
  - name (`dir="auto"`), country, source name,
  - status: the Phase 3 health chip with "Checked … ago" when connected; plus "Not working —
    this channel failed its last check" (icon + text) when unavailable; or a "Not in your
    sources" chip (icon + text) and, as secondary text, "Saved from <source name>" when not
    connected,
  - **Play** and **More actions for <name>** (Move up, Move down, Move to top, Move to bottom,
    Remove from playlist).
- **Open details**: activating the row (Enter, or click outside the buttons) opens the Phase 4
  detail panel for connected entries; for unconnected entries it opens a small panel with the
  saved details, Play and Remove, and the line "This channel is not in any of your turned-on
  sources. It was saved with the playlist."
- **Empty**: "This playlist is empty" / "Open a channel's details and choose Add to playlist."
  with a link **Go to Discover**.
- **Not found** (deleted elsewhere): "This playlist no longer exists." with **Back to My
  Playlists**.

### Reordering (research.md R6)

- **Drag**: pointer down on the handle starts a drag; a 2 px accent line shows the drop place;
  the list auto-scrolls within 48 px of its edges; Escape cancels; drop saves once.
- **Keys** on a focused row: Alt+Up, Alt+Down, Alt+Home, Alt+End. The moved row keeps focus and
  scrolls into view.
- **Announcement** (polite live region): "Moved to 2 of 5". At the edges: "Already at the top" /
  "Already at the bottom".
- **Reduced motion**: rows jump without animation.

### Remove

- Remove from playlist acts at once and shows a toast "Removed <name> from <playlist>" with
  **Undo** (8 s; Undo calls `undo_remove_from_playlist`, which puts it back at the old position with its saved details). Focus moves to the next row (or the previous
  one at the end).

## Add to playlist (channel detail panel and player)

- **Button** "Add to playlist" (icon `ListPlus`) next to Play in the detail panel, and in the
  player's top bar.
- **Menu** (Radix DropdownMenu): one checkbox item per playlist (checked = contains), name A–Z;
  disabled with "(full)" at 5,000; then a separator and **New playlist…**.
  - Checking adds; unchecking removes. A polite announcement and a short toast: "Added to Morning
    News" / "Removed from Morning News".
  - **New playlist…** opens the name dialog (title "New playlist", button "Create and add"); the
    channel is added to it.
- With no playlists the menu shows only **New playlist…**.
- In the player the menu opens above the controls; the player stays playing and keeps its focus
  trap.

## Export

- **Export…** (one playlist) and **Export all…** open the system save dialog. After saving: toast
  "Saved <file name> (N playlists, N channels)." Then a one-time note under it: "The file
  contains the channels' stream addresses. Share it only with people you trust."
- **Export as M3U…**: toast "Saved <file name> (N channels)." and, when entries were left out,
  "N channels without a usable address were left out."
- Cancelling the dialog shows nothing. Errors: an `alert` toast "The file could not be saved:
  <reason>."

## Import

- **Import playlists…** opens the system open dialog (filter "StreamShelf playlists
  (*.streamshelf.json; *.json)"). A refused file shows an `alertdialog` with the message from
  contracts/commands.md and **OK**.
- **Preview** (dialog, title "Import playlists from <file name>"):
  - "Exported <date>" when known.
  - **Notice** (role `note`, icon + text): "Stream addresses come from this file. They may be
    unsafe, unavailable or not allowed for you to use. StreamShelf won't check or play them
    until you ask."
  - One row per playlist: name; "N channels: N in your sources, N new to you"; when skipped
    "N skipped" with a disclosure listing reasons ("12 without a stream address", "3 with an
    address that isn't a web address", "1 with a user name or password in the address", …);
    "N duplicates ignored"; "N long names or descriptions shortened".
  - For a matching playlist: "You already have “Morning News” (24 channels)." and a radio group
    **Merge into it** (default; "Adds N channels at the end") / **Import as a new playlist**
    ("Creates “Morning News (2)”").
  - Limit problem: the message in place of the Import button.
  - Buttons **Import** and **Cancel**.
- **Result**: toast "Imported N playlists (N channels)." / "Merged N channels into <name>." and
  My Playlists shows the new or changed playlists; if one playlist was imported, it opens.

## Player (Phase 5 changes)

- Top bar gains **Add to playlist** (above), except while playing an entry that is Not in your
  sources: it has no channel to add, so the button is not shown.
- For an entry that is Not in your sources: the health chip is replaced by a "Not in your
  sources" chip, and failure panels don't offer Check again.

## Settings

- A new section **Playlists** (`<section aria-labelledby="settings-playlists">`, after Sources):
  "Back up your playlists or move them to another device." with **Import playlists…** and
  **Export all…** (same commands as on My Playlists).
- The Remove source confirmation keeps its Phase 2 line about playlist entries, now reading:
  "Playlist entries that refer to them stay, marked Not in your sources."

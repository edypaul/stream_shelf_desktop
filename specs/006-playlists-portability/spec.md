# Feature Specification: Playlists and Portability

**Feature Branch**: `006-playlists-portability`

**Created**: 2026-12-06

**Status**: Draft

**Input**: User description: "Phase 6 — Playlists and portability (docs/StreamShelf_Product_Specification.md §4.4, §6.7, §6.8, §13 Phase 6, §15 items 4–6). Users create multiple named playlists (create, rename, delete, optional description, created/updated times), add and remove channels, add a channel to several playlists, and reorder channels (drag-and-drop with a keyboard alternative). Playlist order and channel references stay stable across scans and re-imports; deleting a playlist never deletes channels; a channel that disappears from all sources stays in the playlist as an unresolved entry the user can repair or remove, and unavailable channels are shown with a warning, not removed. Playlists can be played from. Versioned JSON export ("streamshelf-playlists", version 1) of one playlist or all, through a native save dialog, without scan logs or settings; import of that file validates size, version, URLs and required fields, never fetches or plays imported URLs, shows a preview (playlist names, channel counts, duplicates by stable ID and normalized URL), and offers merge or create-new, with a warning that imported stream addresses may be unsafe, unavailable or unauthorized. Decide whether M3U export is included (open decision §15 item 4). Acceptance: a playlist can be exported and re-imported without losing its name, order or channel metadata. Everything stays local."

## Clarifications

### Session 2026-12-06

The user asked for these to be decided on their behalf; each is the recommended option.

- Q: Should an imported channel that none of your sources lists stay only inside its playlist, or also appear in Discover as a channel of its own? → A: Playlist only. It is kept with its saved details as Not in your sources, playable on request, never scanned and never shown in Discover; adding the exported M3U file as a source is the way to bring such channels into Discover.
- Q: Can an entry that is Not in your sources be played, given that its address may come from a file? → A: Yes, on the user's request only, through the same address safety rules as any playback (private and local addresses refused); it is never checked or played automatically.
- Q: In what order does My Playlists list playlists (and Export all write them)? → A: By name, A to Z ignoring case, so the list and exported files stay in a stable, predictable order; the last-updated time is shown on each.
- Q: How does an imported playlist decide it matches one the user already has? → A: By name, ignoring case and surrounding spaces. Playlist IDs are not portable between devices, so the file carries none to match on.
- Q: Where is Add to playlist offered? → A: In the channel details panel (Discover, a source's channel list, Recently Played) and in the player; cards keep opening details, so the Phase 4 grid keyboard model is unchanged.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Make playlists and play from them (Priority: P1)

A user opens **My Playlists** and creates a playlist named "Morning News" with an optional description. In Discover they open a channel's details and choose **Add to playlist**, pick "Morning News" (or create a new playlist from the same menu), and repeat for a few channels; a channel can be in several playlists. Opening the playlist shows its channels in the order they were added, each with its logo or initials, name, country and health, and the user can play any of them, remove one, rename the playlist, edit its description, or delete the playlist. Deleting a playlist leaves the channels themselves untouched.

**Why this priority**: Named playlists are the phase's core and the thing users keep coming back to; reordering, export and import all act on playlists that already exist.

**Independent Test**: With a source of known channels, create two playlists, add the same channel to both and two other channels to one, play a channel from a playlist, remove one, rename and describe a playlist, delete the other, and confirm the channels are still in Discover and the remaining playlist shows the right entries and times.

**Acceptance Scenarios**:

1. **Given** My Playlists with no playlists, **When** the user creates "Morning News", **Then** it appears in the list with 0 channels and its creation time, and opens to an empty playlist that explains how to add channels.
2. **Given** a channel's details, **When** the user chooses Add to playlist, **Then** a menu lists every playlist with a mark on those already holding the channel, plus "New playlist…"; choosing one adds the channel at the end and confirms it in words.
3. **Given** a channel already in a playlist, **When** the user adds it to the same playlist again, **Then** no duplicate is made and the menu shows it is already there (choosing it again removes it).
4. **Given** a playlist with channels, **When** the user opens it, **Then** the entries appear in their saved order with name, logo or initials, country, health and "Checked … ago", and choosing an entry offers Play and Remove.
5. **Given** a playlist entry, **When** the user chooses Play, **Then** the Phase 5 player opens for that channel and closing it returns focus to that entry.
6. **Given** a playlist, **When** the user renames it, edits its description, or removes an entry, **Then** the change is saved at once and the playlist's "Updated" time changes.
7. **Given** a playlist, **When** the user deletes it and confirms, **Then** the playlist is gone and none of its channels are removed from Discover, other playlists, or Recently Played.

---

### User Story 2 - Reorder a playlist (Priority: P2)

The user drags an entry to a new place in the playlist, or, without a mouse, focuses an entry and moves it up or down with the keyboard or with **Move up / Move down / Move to top / Move to bottom** actions. The new order is saved immediately and stays the same after restarts and scans.

**Why this priority**: Order is part of what a playlist means and part of the phase acceptance (order survives export and import), but a playlist is already useful without reordering.

**Independent Test**: In a playlist of 5 entries, move the last to the top by dragging, move the new second entry down two places with the keyboard, restart the app, run a scan, and confirm the order is exactly as left.

**Acceptance Scenarios**:

1. **Given** a playlist, **When** the user drags an entry and drops it between two others, **Then** it lands there and the rest keep their relative order.
2. **Given** an entry with keyboard focus, **When** the user uses the move keys or the move actions, **Then** the entry moves one place (or to the top or bottom), focus stays on it, and a screen reader hears its new position ("Moved to 2 of 5").
3. **Given** a reordered playlist, **When** the app restarts or a scan or source re-import runs, **Then** the order is unchanged.

---

### User Story 3 - Entries survive source changes (Priority: P2)

Channels come and go as sources are re-imported, turned off, or removed. A playlist keeps every entry anyway. An entry whose channel is Not working shows a warning but stays playable on request. An entry whose channel is no longer in any turned-on source is shown as **Not in your sources** with the name and details it had when it was saved; the user can still remove it, and it reconnects to the channel by itself when a source with the same stream is turned on or imported again.

**Why this priority**: Without this, playlists would silently lose channels after an ordinary source refresh, which the constitution forbids; it matters as soon as users have playlists, but it can be tested after Story 1.

**Independent Test**: Put channels from two sources in a playlist, turn one source off, confirm its entries show "Not in your sources" in their original places; turn it back on and confirm they reconnect with current health; remove the source entirely and confirm the entries remain with their saved names.

**Acceptance Scenarios**:

1. **Given** a playlist entry whose channel is Not working, **When** the user opens the playlist, **Then** the entry shows the Not working health with its check time and a warning, keeps its place, and Play is still offered.
2. **Given** a playlist entry whose channel's source is turned off or removed, **When** the user opens the playlist, **Then** the entry keeps its place, shows its saved name with "Not in your sources", and offers Remove and Play (Play uses the saved stream address, on request only).
3. **Given** such an entry, **When** a turned-on source again lists the same stream, **Then** the entry reconnects to that channel and shows its current name and health, without any user action.
4. **Given** a channel listed by two turned-on sources, **When** one source is turned off, **Then** entries for that stream stay connected through the other source.
5. **Given** any of the above, **When** a scan runs, **Then** no playlist entry is added, removed, or moved by it.

---

### User Story 4 - Export playlists (Priority: P2)

The user exports one playlist, or all playlists at once, to a file chosen through the system's save dialog. The file is a versioned StreamShelf playlist file that keeps every playlist's name, description, times and channel order, and each channel's name, stream address, logo address, country, languages, genres and source name. A single playlist can also be exported as an M3U file for other media players.

**Why this priority**: Export is half of the phase's acceptance criterion and the user's backup; import (Story 5) needs a file to read.

**Independent Test**: Export one playlist and then all playlists to files, open them in a text editor, and confirm the format name and version, the playlist names, descriptions, order and channel details are all present, and that no settings, scan history, check results or playback history are in them. Export one playlist as M3U and play the file in another media player.

**Acceptance Scenarios**:

1. **Given** a playlist, **When** the user chooses Export and a location in the save dialog, **Then** a StreamShelf playlist file (format "streamshelf-playlists", version 1) is written with that playlist and a confirmation names the file.
2. **Given** several playlists, **When** the user chooses Export all, **Then** one file holds every playlist in the order shown in My Playlists.
3. **Given** a playlist with entries that are Not in your sources, **When** it is exported, **Then** those entries are written with their saved details, in their places.
4. **Given** a playlist, **When** the user chooses Export as M3U, **Then** an M3U file lists its channels in order with their names, logo addresses and genres, and entries whose saved address is no longer usable are left out and counted in the confirmation.
5. **Given** the save dialog, **When** the user cancels it, **Then** nothing is written and nothing changes.
6. **Given** any export, **Then** the file contains no settings, scan results, health, check history, playback history, or logs.

---

### User Story 5 - Import playlists with a preview (Priority: P2)

The user chooses **Import playlists…**, picks a StreamShelf playlist file in the system's open dialog, and sees a preview before anything changes: each playlist's name and channel count, how many of its channels are already in their sources, how many are new to them, and which playlists match ones they already have. For each matching playlist they choose **Merge** (add the channels it lacks to the end) or **Import as new**. A notice says that imported stream addresses come from the file, may be unsafe, unavailable or unauthorized, and are not checked or played until the user asks. Nothing is downloaded or played during the preview or the import.

**Why this priority**: Import completes the phase acceptance (export then re-import without loss) and lets users move playlists between devices; it depends on export to have files to read.

**Independent Test**: Export a playlist, delete it, import the file, and confirm the restored playlist has the same name, description, order and channel details, and that no network request was made. Import the same file again and confirm the preview reports the match, that Merge adds nothing new, and that Import as new creates a second copy with a distinct name.

**Acceptance Scenarios**:

1. **Given** a valid file, **When** the user picks it, **Then** a preview lists each playlist with its name, channel count, channels found in their sources, channels new to them, and whether it matches an existing playlist, with the safety notice; nothing has changed yet.
2. **Given** the preview, **When** the user cancels, **Then** nothing changes.
3. **Given** a playlist that does not match any existing one, **When** the user imports, **Then** it is created with the file's name, description and order, and each channel that a turned-on source lists (same channel ID or same stream address once normalized) is connected to it, while the others appear as Not in your sources with the file's details.
4. **Given** a playlist that matches an existing one, **When** the user chooses Merge, **Then** channels not already in it are added at the end in the file's order and existing entries keep their order; **When** the user chooses Import as new, **Then** a separate playlist is created with a distinct name such as "Morning News (2)".
5. **Given** an export of a playlist that was then deleted, **When** the file is imported, **Then** the playlist comes back with the same name, description, order and channel details (phase acceptance).
6. **Given** a file that is too large, not a StreamShelf playlist file, from a newer version, or malformed, **When** the user picks it, **Then** a plain message says why it cannot be imported and nothing changes.
7. **Given** a file with some unusable channels (missing name or stream address, or an address that is not a web address), **When** previewed, **Then** those channels are counted as skipped with the reason, and the rest can still be imported.
8. **Given** any import, **Then** no imported stream address is fetched, checked or played, and no imported text is executed or shown as markup.

---

### Edge Cases

- **Playlist names**: required, 1–100 characters after trimming, unique ignoring letter case; a duplicate name is refused with a message (import uses "Name (2)", "Name (3)", …).
- **Description**: optional, up to 500 characters.
- **Size limits**: up to 500 playlists and 5,000 entries per playlist; adding beyond a limit is refused with a message, and an import that would exceed one is refused in the preview with the reason.
- **Same stream twice**: a playlist holds each stream once; two catalog channels with the same stream address count as the same entry.
- **Empty playlist**: can be kept, exported and imported.
- **Channel renamed by a source re-import**: the entry shows the current name; the saved details are updated to it so a later export carries it.
- **Source removed or turned off**: the next time the playlist is shown (opening it, or returning to the window), the affected entries show Not in your sources in place, without moving.
- **Playing an entry that is Not in your sources**: allowed only on request, through the same address safety rules as any playback; a private or local address is refused as in Phase 5.
- **Recently Played and history**: playing from a playlist is recorded like any play; clearing history does not touch playlists.
- **Import file limits**: files over 10 MB are refused before reading; text fields over their limits are trimmed to them and counted in the preview; unknown fields are ignored.
- **Newer format version**: refused with "This file was made by a newer version of StreamShelf."
- **Addresses carrying keys**: addresses with keys or tokens in their query keep their full text in the file (the file is the user's), but they never appear in logs; the export confirmation reminds the user that the file contains stream addresses. Addresses with a user name or password are refused on import, as catalogs already refuse them.
- **Unsafe text**: names and descriptions from files are shown as plain text; control characters are removed.
- **Exporting while a scan runs, or importing while a scan or playback runs**: allowed; neither waits for the other.
- **Save dialog target cannot be written**: a plain message names the problem; no partial file is left behind.

## Requirements *(mandatory)*

### Functional Requirements

**Playlists**

- **FR-001**: Users MUST be able to create, rename and delete playlists, and set or clear an optional description; each playlist records when it was created and last updated.
- **FR-002**: Playlist names MUST be 1–100 characters after trimming and unique ignoring case; descriptions MUST be at most 500 characters.
- **FR-003**: Deleting a playlist MUST ask for confirmation and MUST NOT delete, hide or change any channel, other playlist, health result or playback history.
- **FR-004**: My Playlists MUST list every playlist with its name, number of channels, and last-updated time, sorted by name A to Z ignoring case, and MUST let the user open, export, or delete each.
- **FR-005**: The channel details view and the player MUST offer Add to playlist, listing every playlist with a mark on those holding the channel and an option to create a new playlist; choosing a marked playlist removes the channel from it.
- **FR-006**: A playlist MUST hold each stream at most once; adding a channel appends it at the end.
- **FR-007**: A playlist MUST show its entries in saved order with name, logo or initials, country, health with check time (for entries connected to a channel), and offer Play and Remove for each.
- **FR-008**: Playing from a playlist MUST use the Phase 5 player and its rules (one stream at a time, failure messages, history); closing the player MUST return focus to the entry.
- **FR-009**: Changes to playlists MUST be saved immediately and survive restarts.
- **FR-010**: Up to 500 playlists and 5,000 entries per playlist MUST be supported; beyond that, adding MUST be refused with a message.

**Order**

- **FR-011**: Users MUST be able to reorder entries by drag-and-drop and by keyboard alone (move up, down, to top, to bottom), with focus staying on the moved entry and its new position announced to screen readers.
- **FR-012**: Entry order MUST change only through user action (reorder, add, remove, merge import); scans, source re-imports, turning sources on or off, and removing sources MUST NOT change it.

**Stability and availability**

- **FR-013**: Each entry MUST keep the channel's stream identity (its stream address, normalized) and a saved copy of its details (name, stream address, logo address, country, languages, genres, source name), so it can be shown and exported even when no source lists it.
- **FR-014**: An entry MUST be shown as connected to a channel when a turned-on source lists the same stream, using that channel's current name, details and health, and MUST reconnect automatically when such a source appears again.
- **FR-015**: An entry with no such channel MUST stay in place, be marked "Not in your sources" with its saved details, and offer Remove and Play; Play MUST happen only on the user's request and follow the Phase 5 address safety rules.
- **FR-016**: An entry whose channel is Not working MUST show that health and a warning, and MUST NOT be removed or hidden.
- **FR-017**: Saved details MUST be refreshed from the connected channel when it changes, so exports carry current details.

**Export**

- **FR-018**: Users MUST be able to export one playlist or all playlists through the system's save dialog to a StreamShelf playlist file: format "streamshelf-playlists", version 1, with the export time, and for each playlist its name, description, created and updated times, and its entries in order with name, stream address, logo address, country, languages, genres, source name and channel ID.
- **FR-019**: Exports MUST NOT include settings, health or check results, scan history, playback history or logs.
- **FR-020**: Users MUST be able to export one playlist as an M3U file listing its entries in order with name, logo address and genres; entries whose saved address is no longer usable are left out and counted.
- **FR-021**: An export MUST either write the complete file or leave no file behind, and MUST report success with the file name or failure in plain words; cancelling the dialog MUST change nothing.

**Import**

- **FR-022**: Users MUST be able to import a StreamShelf playlist file chosen through the system's open dialog; nothing changes until they confirm the preview.
- **FR-023**: Before the preview, the file MUST be checked: at most 10 MB, the right format name, a supported version (1), and valid structure; otherwise a plain message explains why and nothing changes.
- **FR-024**: Each imported channel MUST have a name and a web (http or https) stream address; others MUST be skipped and counted with their reason. Text MUST be trimmed to the same limits as elsewhere, control characters removed, and unknown fields ignored.
- **FR-025**: The preview MUST show, per playlist: name, channel count, how many channels a turned-on source already lists (matched by channel ID or by normalized stream address), how many are new, how many were skipped, and whether it matches an existing playlist by name (ignoring case and surrounding spaces).
- **FR-026**: For a matching playlist, the user MUST choose Merge (append missing channels in file order; existing entries unchanged) or Import as new (a separate playlist with a distinct name); playlists without a match are imported as new.
- **FR-027**: Imported entries MUST connect to existing channels as in FR-014; the rest MUST appear as Not in your sources with the file's details.
- **FR-028**: The preview MUST warn that stream addresses from files may be unsafe, unavailable, or unauthorized and will not be checked or played until the user asks.
- **FR-029**: Importing MUST NOT fetch, check or play any imported address, MUST NOT add sources or channels to Discover (imported channels no source lists exist only as playlist entries, and scans never check them), and MUST NOT execute or render any imported content as markup.
- **FR-030**: An import MUST apply completely or not at all, and MUST respect the limits of FR-002 and FR-010 (refusing in the preview if they would be exceeded).

**Accessibility, privacy and logs**

- **FR-031**: Every playlist action MUST work with the keyboard alone and be named for screen readers; confirmations, import results and errors MUST be announced; colour MUST NOT be the only sign of availability.
- **FR-032**: Playlists MUST be stored only on the device; logs MUST record playlist actions, export and import without stream addresses, file paths beyond the file name, or playlist contents.

### Key Entities *(include if feature involves data)*

- **Playlist**: a user-named list. Name (unique ignoring case), optional description, created and updated times, and an ordered list of entries.
- **Playlist entry**: one stream in one playlist. Its position, the stream identity (normalized stream address), and saved details (name, stream address, logo address, country, languages, genres, source name, channel ID when known). Connected to the channel of a turned-on source with the same stream when one exists; otherwise Not in your sources.
- **StreamShelf playlist file**: the portable, versioned file (format name, version, export time, playlists with their entries' saved details), used for export and import.
- **Import preview**: the checked contents of a chosen file before anything changes: per playlist its counts, match, the user's Merge/Import as new choice, and skipped channels with reasons.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A playlist of 500 channels exported and re-imported after deleting it comes back with the same name, description, order and every channel's saved details, in 100 % of test runs (phase acceptance).
- **SC-002**: A user can create a playlist and add a channel to it from Discover in under 30 seconds and at most 5 actions.
- **SC-003**: A playlist of 5,000 entries opens and shows its first entries in under 1 second, and scrolls without visible stutter.
- **SC-004**: After a full scan, a source re-import, and turning a source off and on, 100 % of playlist entries keep their order and membership; entries of channels no source lists remain as Not in your sources.
- **SC-005**: Previewing and importing a playlist file makes zero network requests.
- **SC-006**: 100 % of malformed, oversized, wrong-format and newer-version test files are refused with a plain message and leave all data unchanged.
- **SC-007**: The preview of a 10 MB playlist file appears in under 3 seconds.
- **SC-008**: Every playlist action, including reordering, can be completed with the keyboard alone and Narrator, with moves announced as "position N of M".
- **SC-009**: Exported files contain no settings, health, check results, scan history or playback history (verified by inspecting files from tests).

## Assumptions

- **M3U export is included** (product spec §15 open decision 4): one playlist at a time, for use in other media players. It is export only; M3U files can already be added as sources, so M3U playlist import is not part of this phase.
- **Imported channels stay in playlists** (not in Discover): imported channels that no source lists are kept as playlist entries with their saved details, not added as a source or shown in Discover, and never checked automatically. Users who want them in Discover can add the exported M3U file as a source. This keeps the constitution's rule that imported addresses are not fetched or played automatically (Principle II).
- **Unavailable entries are kept with a warning** (product spec §15 open decision 5, as recommended): Not working and Not in your sources entries stay visible and in place.
- **Local only** (product spec §15 open decision 6, as recommended): playlists, exports and imports never leave the device except as files the user saves.
- **Matching**: an entry matches a channel by its stream address once normalized (the identity channels already use to combine duplicates across sources), or by channel ID; playlists match by name ignoring case. Channel IDs are not portable between devices, so the stream address is the main key.
- **Repair** means reconnection when a source lists the stream again, plus Remove. Replacing an entry with a different channel is done by removing it and adding the other; there is no "find a replacement" search in this phase.
- **Play from a playlist** plays one channel at a time; there is no automatic advance to the next entry, shuffle, or "play all", since channels are live streams.
- **Not in your sources** matches the Phase 5 Recently Played wording "No longer available" in spirit; the playlist wording says why, because the entry can still be played.
- **Home**: the "My Playlists" row on Home waits for the Home screen (Phase 7); My Playlists in the sidebar is where playlists live.
- **Where Add to playlist appears**: the channel details panel and the player; cards keep opening details.
- **Settings**: Import playlists and Export all are offered on My Playlists (and in a Playlists section in Settings); private settings are never exported (product spec §6.8).
- **Times** are shown as relative times ("Updated 5 minutes ago") with the full time on hover or focus, as elsewhere in the app.
- **Tests**: automated tests use local fixture files only and never contact the internet (constitution Principle IV); export and import go through the system dialogs in the app (Principle II), and tests exercise the file reading and writing directly.
- **Product spec reference**: this feature follows docs/StreamShelf_Product_Specification.md §§4.4, 6.7, 6.8, 7.2 (Playlist detail, Channel detail "Add to playlist"), 7.3, 10, 13 Phase 6 and 15, and constitution Principles II, IV, V and VI.

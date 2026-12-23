# Feature Specification: TV Guide

**Feature Branch**: `009-tv-guide`

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: "TV guide (EPG), product spec §15 item 3 (open: "Should electronic program guide data be part of the MVP or a later release?") and §6.2 (channels already store an optional `epg_id`, the playlist's `tvg-id`). Add a first, small TV guide to StreamShelf: the user can add guide sources, XMLTV files from this computer or from a web address they enter (the same way as catalog sources: nothing is enabled by default and nothing ships built in; constitution Principle I), each listed in Settings with its attribution, last refresh and status, and can turn one off, refresh it or remove it. StreamShelf reads the guide's channels and programmes (title, start and end times, optionally a short description) and matches them to channels by guide ID (`tvg-id` = XMLTV channel id), so a channel with a match shows "Now" (the programme on air, with its time span and how far through it is) and "Next" in its details and in the player, and the Home hero shows what is on now for its channel. Keep only a short window of programmes (for example from a few hours ago to two or three days ahead) and refresh web guides together with catalog refreshes and on demand. Guide data is untrusted input from the open internet (Principle II): XMLTV files can be large and are often gzip-compressed, so enforce download and decompressed size limits, a cap on channels and programmes, stream the parsing, refuse external entities and other XML attacks, validate times and time zones (XMLTV offsets, daylight-saving changes) and never execute anything. Channels without a guide ID, or whose ID the guide does not list, simply show no guide; a stale or failed guide never hides channels or changes their health. Everything stays local: no network traffic except fetching guide sources the user added, logs name hosts only, never full addresses or programme titles. Times are shown in the user's local time. Keyboard access, screen-reader names, high contrast and 200% text must match the 007 rules, and showing Now/Next must not slow down Discover, Home or opening a channel with 50,000 channels. Out of scope for this first version: a full schedule grid, reminders, recording, catch-up, and reading the guide address from a playlist's `url-tvg` header automatically (it may be offered as a suggestion the user confirms)."

## Clarifications

### Session 2026-12-23

- Q: When a channel has no guide ID, or its guide ID isn't in the guide, should StreamShelf also match it by channel name? → A: Yes, as a fallback: an exact name match ignoring case, spaces and punctuation, used only when exactly one guide channel in the guide has that name; the details show that the match was made by name.
- Q: Besides a channel's details, the player and the Home hero, should the programme on now also appear in channel lists (Discover cards, Home rows, Recently Played)? → A: No; this version shows the guide only in details, the player and the Home hero.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See what's on now and next (Priority: P1)

A user who has added a guide opens a channel's details, or plays it, and sees the programme on
air now, when it started and ends and how much is left, and the programme that comes next.

**Why this priority**: It is the reason for a guide. Without it, a user has to play a channel to
find out what is on.

**Independent Test**: With a guide that lists a channel's guide ID, open that channel's details:
**Now** shows the current programme's title, its time span in local time and the time left, and
**Next** shows the following programme's title and start time. The player shows the same. A
channel the guide doesn't list shows no guide section at all.

**Acceptance Scenarios**:

1. **Given** a channel whose guide ID a turned-on guide lists, **When** the user opens its
   details, **Then** a **Now** line shows the current programme's title, its start and end in
   local time and the minutes left, with a progress indicator, and a **Next** line shows the next
   programme's title and start time.
2. **Given** the same channel, **When** it plays, **Then** the player shows Now and Next in its
   top bar or info area, and they move on by themselves when a programme ends, without the user
   doing anything.
3. **Given** a programme with a short description, **When** the user opens the channel's details,
   **Then** the description is shown under the Now line (cut to a few lines, with the full text
   available).
4. **Given** a channel with no guide ID, or one no turned-on guide lists, **When** its details or
   the player open, **Then** no guide section is shown; nothing says "missing" or "error".
5. **Given** a guide whose programmes for that channel have run out (it was last refreshed long
   ago), **When** details open, **Then** the guide section says "No guide information right now"
   instead of an old programme.
6. **Given** Home's hero shows a channel the guide lists (Continue watching or Featured), **When**
   Home opens, **Then** the hero also shows what is on now on that channel.

---

### User Story 2 - Add and manage guide sources (Priority: P1)

The user adds a guide, from an XMLTV file on this computer or from a web address they enter,
sees how many channels it covers and how many of their channels it matched, and can refresh,
turn off or remove it.

**Why this priority**: Without a guide source nothing in User Story 1 can appear. StreamShelf
ships with none (constitution Principle I), so the user must be able to add their own.

**Independent Test**: In Settings → TV guide, add a guide from a file: a report shows the guide's
channel and programme counts, how many of the user's channels it matched, and what was skipped
and why. Add one from a web address the same way. **Refresh now**, the on/off switch and
**Remove** work as for catalog sources.

**Acceptance Scenarios**:

1. **Given** Settings → TV guide, **When** the user chooses **Add guide file…** and picks an XMLTV
   file (plain or gzip-compressed), **Then** the guide is read and a report shows: guide channels,
   programmes kept in the time window, channels of the user's matched, and entries skipped with
   reasons.
2. **Given** Settings → TV guide, **When** the user chooses **Add guide from web address…** and
   enters an http or https address, **Then** it is downloaded and read the same way; addresses on
   this computer or the local network are refused, as for catalogs.
3. **Given** a guide source, **When** it is listed, **Then** its row shows its name, its
   attribution (the provider credit in the file, or "Added by you"), the file name or the host
   and path of its address, when it was last read, its counts, and the last refresh error if any.
4. **Given** a web guide, **When** the user chooses **Refresh now**, **Then** it is downloaded
   again; if the server says it has not changed, nothing is read again. A file guide offers
   **Update from file…** instead.
5. **Given** a guide, **When** the user turns it off, **Then** its programmes stop showing at once
   and its data is kept; turning it on shows them again. **Remove** asks for confirmation and
   deletes the guide and its programmes; channels are not affected.
6. **Given** web guides, **When** a check starts and a guide was last refreshed more than 12 hours
   ago, **Then** it is refreshed as part of that check, like a catalog; a failure keeps the
   programmes already stored and shows "Last refresh failed: <reason>".
7. **Given** a file or address that is too large, not XMLTV, damaged, or unsafe, **When** it is
   added or refreshed, **Then** it is refused with a plain reason and nothing already stored
   changes.

---

### User Story 3 - Use the guide address a playlist names (Priority: P3)

Some playlists name their own guide. When a source does, StreamShelf offers to add that guide;
nothing is downloaded until the user confirms.

**Why this priority**: It saves typing an address, but the user can always add the guide by hand.

**Independent Test**: Add a playlist whose header names a guide address: the source row says
"This playlist names a TV guide" with **Add this guide**; choosing it opens the add-from-address
step for that address, showing its host and path (the full address stays in the app's backend, FR-020), and nothing is fetched before the user confirms.

**Acceptance Scenarios**:

1. **Given** a source whose playlist header names a guide address, **When** Settings → Sources
   shows it, **Then** its row offers **Add this guide**, showing only the address's host.
2. **Given** that offer, **When** the user chooses it, **Then** the add-guide step opens with the
   address's host and path shown, and the guide is downloaded only after the user confirms there.
3. **Given** a guide with the same address is already added, **When** the row is shown, **Then**
   the offer is not shown.

---

### Edge Cases

- **Several guides list the same guide ID**: the guide added first that has a programme at that
  moment wins; the others are used only to fill gaps.
- **Guide IDs differ only in letter case** (`BBC1.uk` and `bbc1.uk`): they match.
- **Name matching**: "BBC One" matches a guide channel named "bbc one" or "BBC-One"; "BBC One HD"
  does not match "BBC One"; two guide channels both named "News 24" in one guide match no channel
  by name.
- **A programme without an end time**: it ends when the next programme on that channel starts; a
  last programme without an end is shown as Now with no time left and no progress.
- **Overlapping or duplicate programmes** in one guide: the later-starting one wins from its start;
  exact duplicates are kept once.
- **Times with different offsets** in one file, and **daylight-saving changes** inside the window:
  every programme is placed at its true moment and shown in the computer's local time; an hour
  that repeats or is skipped at the change shows correctly.
- **Times without an offset**: treated as UTC, and counted in the report.
- **Programmes outside the window** (more than 6 hours ago or more than 3 days ahead): not kept,
  and counted.
- **A huge or hostile file**: a download over the size limit, a decompressed size over its limit,
  too many channels or programmes, deep nesting, entity expansion ("billion laughs"), external
  entities or a document type declaration: refused before memory or disk can run out.
- **Text in the file**: titles and descriptions are shown as plain text, never as markup; control
  characters are removed and lengths capped.
- **A guide turned off or removed while a channel plays**: the player's guide section disappears;
  playback continues.
- **The computer's clock or time zone changes**: Now and Next follow at the next minute.
- **No guide added at all**: no guide sections anywhere, and nothing about guides in the player.

## Requirements *(mandatory)*

### Functional Requirements

**Guide sources**

- **FR-001**: Settings MUST have a **TV guide** section where the user can add guide sources from
  an XMLTV file chosen in the system file dialog or from an http/https address they type. No
  guide source ships with the app or is added without the user's action.
- **FR-002**: Guide files MUST be accepted plain or gzip-compressed. A download larger than
  100 MB, a decompressed guide larger than 500 MB, more than 20,000 guide channels or more than
  1,000,000 programmes in the file MUST be refused with a plain reason, before reading
  completes, and leave stored data unchanged.
- **FR-003**: Reading a guide MUST refuse document type declarations that define anything
  (entities or other declarations inside the file), entity expansion and external entities, while
  accepting a plain reference to the XMLTV document type (most guides carry one, and it is never
  fetched), and MUST NOT fetch anything the file refers to (icons, other files, links).
- **FR-004**: Web guide addresses MUST follow the catalog rules: http or https only, no user
  name or password, no addresses on this computer or the local network (also after redirects),
  a time limit and a size limit, and logs that name the host only.
- **FR-005**: Each guide source MUST show its name (editable), attribution (from the file, else
  "Added by you"), origin (file name, or host and path), last successful read, counts (guide
  channels, programmes kept, the user's channels matched) and its last refresh error.
- **FR-006**: The user MUST be able to refresh a web guide now, update a file guide from a new
  file, turn a guide off and on (data kept), and remove it after confirming (its programmes
  deleted; channels untouched).
- **FR-007**: Web guides MUST be refreshed at the start of a check when last refreshed more than
  12 hours ago, using the server's "not modified" answer when given. A failed refresh MUST keep
  the programmes already stored and record the reason.
- **FR-008**: Each read MUST produce a report: guide channels read, programmes kept, programmes
  outside the window, the user's channels matched, and skipped entries grouped by reason.
- **FR-009**: A refresh or update MUST replace the guide's data completely or not at all.

**Programmes and matching**

- **FR-010**: Only programmes that end after 6 hours ago and start before 3 days ahead MUST be
  kept; older ones MUST be removed as time passes, at least each time the app starts and each
  time a guide is read.
- **FR-011**: A channel MUST be matched to guide data when its guide ID equals a guide channel's
  ID, ignoring letter case. When a channel has no guide ID, or no turned-on guide lists its ID, it
  MUST be matched by name instead, but only when its name equals exactly one guide channel's
  display name in that guide after ignoring letter case, spaces and punctuation; a name shared by
  two or more guide channels in a guide matches nothing there. When several turned-on guides cover
  a channel, the one added first that has a programme at that moment MUST be used, and an ID match
  in any guide comes before a name match.
- **FR-011a**: A channel's details MUST say when its guide was matched by name ("Guide matched by
  channel name"), so a wrong match can be noticed; ID matches show no such note.
- **FR-012**: Each kept programme MUST have a title (or "Untitled programme"), a start and an
  end. A missing end MUST be taken from the next programme's start on that channel. Titles MUST be
  capped at 200 characters and descriptions at 1,000, with control characters removed.
- **FR-013**: Programme times MUST be stored as absolute moments, respecting each time's own
  offset (no offset means UTC), and shown in the computer's local time and format.

**Showing the guide**

- **FR-014**: A matched channel's details MUST show **Now** (title, start–end, minutes left and a
  progress indicator) and **Next** (title, start), plus the Now programme's description when
  there is one.
- **FR-015**: The player MUST show Now and Next for the channel playing, updating by itself when a
  programme ends, at least once a minute.
- **FR-016**: Home's hero MUST show what is on now when its channel is matched.
- **FR-017**: When a matched channel has no programme at the current moment, the guide section
  MUST say "No guide information right now"; when a channel is not matched, no guide section
  MUST be shown.
- **FR-018**: Guide data MUST NOT change a channel's health, hide a channel, or affect
  Discover's results, filters or order.
- **FR-018a**: Channel lists (Discover's cards, Home's rows, Recently Played, playlists) MUST NOT
  show guide information in this version; only a channel's details, the player and the Home hero
  do.

**Playlist guide addresses**

- **FR-019**: When a source's playlist header names a guide address, its row in Settings →
  Sources MUST offer **Add this guide** (showing only the host), unless a guide with that address
  is already added. Nothing is fetched until the user confirms in the add-guide step.

**Privacy, accessibility, performance**

- **FR-020**: Guide addresses MUST stay in the backend like catalog addresses; only host and path
  reach the interface. Logs MUST NOT contain full addresses, programme titles or descriptions.
- **FR-021**: Guide sections MUST meet the 007 rules: text, not colour alone, for progress
  ("25 min left" besides the bar); names for screen readers ("Now: <title>, 20:00 to 21:00, 25
  minutes left"); visible focus; Windows contrast themes; text up to 200% without cut-off.
- **FR-022**: Help MUST describe the TV guide (adding a guide, matching by guide ID, the time
  window, privacy); the product spec §15 item 3 MUST be marked decided.

### Key Entities *(include if feature involves data)*

- **Guide source**: a guide the user added: name, origin (file name, or web address kept in the
  backend), attribution, on/off, added time, last read time, last report, last refresh error and,
  for web guides, the server's change markers.
- **Guide channel**: a channel listed in a guide: its guide ID and display name. Belongs to one
  guide source.
- **Programme**: a programme of a guide channel: title, optional description, start and end
  moments. Belongs to one guide channel; only programmes inside the time window are kept.
- **Guide match**: how a channel finds its guide channel: by guide ID (ignoring case) or, as a
  fallback, by a unique exact name (ignoring case, spaces and punctuation), in a turned-on guide.
  The match kind (ID or name) is shown in the channel's details.
- **Playlist guide address**: the guide address a source's playlist header names, if any, kept
  with the source for the **Add this guide** offer.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Opening a matched channel's details shows Now and Next within 1 second with 50,000
  channels and a guide of 20,000 guide channels.
- **SC-002**: Adding a 100 MB compressed guide on the development PC completes within 2 minutes
  and the app stays usable while it reads; Discover, Home and playback keep working.
- **SC-003**: With guides added, opening Discover, Home and a channel's details takes no more than
  10% longer than without guides (same library, median of 5 runs).
- **SC-004**: Every hostile test file (oversized download, oversized decompression, entity
  expansion, external entity, document type declaration, too many channels or programmes,
  malformed times) is refused with a plain reason and leaves stored data unchanged.
- **SC-005**: Programme times are shown correctly in local time for guides with mixed offsets and
  across a daylight-saving change in the window, checked by tests.
- **SC-006**: Adding, refreshing or reading guides contacts only the guide addresses the user
  added; no other request is made, checked by tests and the log.
- **SC-007**: Guide sections pass the same keyboard, focus, contrast, text-size and contrast-theme
  checks as the 007 audit, with no new findings left open.

## Assumptions

- The time window is 6 hours back and 3 days ahead: enough for Now and Next, small enough to keep
  storage bounded for large guides. A longer window can come with a schedule grid.
- Size limits (100 MB downloaded, 500 MB decompressed, 20,000 guide channels, 1,000,000
  programmes) are sized for large national guides; files over them are refused rather than read
  in part.
- Web guides refresh at most every 12 hours during checks (guides change daily); **Refresh now**
  is always available. Catalog refreshes keep their own rule.
- Matching is by guide ID first, then by an exact, unique channel name (see Clarifications).
  Fuzzy name matching ("BBC One HD" to "BBC One") is out of scope: it would show wrong programmes
  too often.
- When guides overlap, the one added first wins; letting the user reorder guides can come later.
- Programme icons, categories, ratings, credits and episode numbers in the file are ignored in
  this version.
- The guide is read only from local storage once read; showing Now and Next never goes online.
- Out of scope: a full schedule grid, guide lines on channel cards and list rows, reminders,
  recording, catch-up, fuzzy name matching, and
  adding a playlist's guide address without the user confirming.

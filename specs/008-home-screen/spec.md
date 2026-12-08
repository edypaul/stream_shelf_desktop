# Feature Specification: Home Screen

**Feature Branch**: `008-home-screen`

**Created**: 2026-12-08

**Status**: Draft

**Input**: User description: "Home screen (docs/StreamShelf_Product_Specification.md §7.2 "Home", §4.1 step 5, §4.2, §5 "Home — recently added, reliable channels, popular categories"). Replace the Phase 1 placeholder Home page, which still says "No channel sources loaded yet" and "Channel discovery arrives in a future update" whatever the app's state (deferred by 004 to Phases 5–6 and by 006 to Phase 7, then missed in 007 and shipped in 1.0.0). Home becomes the app's real start page: a hero panel with "Continue watching" (the most recently played channel that is still available) or, without history, a featured reliable channel; rows of channels: Recently Played, My Playlists, and genre rows such as News, Movies, Sports, Music and Kids built from working channels, plus recently added channels; and the scan status with when the channels were last checked. Each row links to the matching full page (Recently Played, My Playlists, Discover with that genre filter). Home must be honest and state-aware: with no sources it explains how to add one (Settings → Sources) instead of showing empty rows; rows with nothing to show are hidden; no row ever suggests a channel is guaranteed to work (constitution Principle III). It uses only data already stored locally (history, genres, health, playlists, scan status): no new network traffic and no new downloads beyond logos when that setting is on. Keyboard navigation, focus, screen-reader names, high contrast and 200% text size must match the rest of the app (007 rules), and Home must stay fast with 50,000 channels."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Pick up where I left off (Priority: P1)

A returning user opens StreamShelf. Home shows, at the top, the channel they watched last with a
**Continue watching** panel, and under it a **Recently Played** row. One action plays the last
channel again; one more opens any recent channel.

**Why this priority**: It is the most common reason to open the app again, and today Home offers
nothing: the user must go to Recently Played or search again. It also replaces the placeholder
text that is wrong in 1.0.0.

**Independent Test**: With playback history, open Home: the hero names the most recently played
channel that is still available, with its health and when it was last checked, and **Play**
starts it. The Recently Played row lists the latest channels, newest first, and **See all** opens
Recently Played.

**Acceptance Scenarios**:

1. **Given** the user has played channels, **When** Home opens, **Then** the hero shows "Continue
   watching" with the most recently played channel that a turned-on source still lists, its
   health label and last-checked time, and a **Play** action.
2. **Given** the most recently played channel is no longer in any turned-on source, **When** Home
   opens, **Then** the hero uses the newest history entry that is still available, and skips the
   others.
3. **Given** history, **When** Home opens, **Then** a **Recently Played** row shows the newest
   entries, each once, with "Played … ago", and unavailable ones marked "No longer available"
   as on the Recently Played page.
4. **Given** the hero or a row, **When** the user chooses **Play** in the hero, **Then** the player
   opens for that channel; **When** they choose a channel card, **Then** its details open, as in
   Discover.
5. **Given** **Keep playback history** is off or the history is empty, **When** Home opens, **Then**
   there is no Recently Played row and the hero falls back to a featured channel (User Story 2).

---

### User Story 2 - Find something to watch without searching (Priority: P2)

A user with sources but no particular channel in mind opens Home and sees rows of channels that
recently checked as working, grouped by genre (News, Movies, Sports, Music, Kids), plus the
channels most recently added. Without history, the hero features one reliable channel.

**Why this priority**: §7.2 and §5 describe Home as the place to browse by category; it makes the
library useful before the user learns Discover's filters.

**Independent Test**: With checked channels and no history, open Home: the hero features a
Working channel; each genre row lists only Working or Unstable channels of that genre, ordered by
reliability; **See all** on a genre row opens Discover filtered to that genre; a genre with no such
channels has no row.

**Acceptance Scenarios**:

1. **Given** no usable history, **When** Home opens, **Then** the hero shows "Featured" with one
   channel whose last check was Working, chosen by its record of successful checks, with its
   health label and last-checked time; never with words such as "guaranteed", "live" or "online".
2. **Given** checked channels, **When** Home opens, **Then** rows appear for News, Movies, Sports,
   Music and Kids, in that order, each listing only channels whose last check was Working or
   Unstable, most reliable first, each card showing its health label.
3. **Given** a genre row, **When** the user chooses **See all**, **Then** Discover opens with only
   that genre filter set and its default health filter.
4. **Given** channels were added from a source, **When** Home opens, **Then** a **Recently added** row
   lists the newest channels that are not Not working, with their health labels (Not checked yet
   included), and **See all** opens Discover sorted by Recently added.
5. **Given** a genre has no Working or Unstable channel, **When** Home opens, **Then** that row is not
   shown at all.
6. **Given** a check is running, **When** health results arrive, **Then** cards update their labels
   in place and rows do not reshuffle; the rows are rebuilt when the check ends or when the user
   comes back to Home.

---

### User Story 3 - My playlists and the state of my library at a glance (Priority: P3)

The user sees their playlists in a **My Playlists** row and a status line that says how many
channels they have and when they were last checked, with a way to check now.

**Why this priority**: Playlists already have their own page; the row and status line make Home a
complete overview but are not needed to start watching.

**Independent Test**: With playlists, open Home: the row lists them with their channel counts and
choosing one opens it; **See all** opens My Playlists. The status line shows the channel count,
the last check time, or the progress of a running check, matching the sidebar.

**Acceptance Scenarios**:

1. **Given** the user has playlists, **When** Home opens, **Then** a **My Playlists** row shows them,
   most recently changed first, each with its name and number of channels; choosing one opens that
   playlist.
2. **Given** no playlists, **When** Home opens, **Then** there is no My Playlists row.
3. **Given** sources, **When** Home opens, **Then** the status line reads, for example, "10,094
   channels from 11 sources · Last checked 2 hours ago", with **Check now**; while a check runs it
   shows the same progress as the sidebar, and **Stop**.
4. **Given** channels that were never checked, **When** Home opens, **Then** the status line says
   so ("Not checked yet") and offers **Check now**; the first check still shows the first-run
   notice, as everywhere else.

---

### User Story 4 - A first start that tells the truth (Priority: P1)

A new user, or one whose sources are all turned off, opens Home and is told plainly what to do
next instead of seeing empty rows or text that says discovery doesn't exist yet.

**Why this priority**: The 1.0.0 placeholder says "No channel sources loaded yet" and "Channel
discovery arrives in a future update" in every state, which is wrong for everyone with sources.
It is small and must ship with User Story 1.

**Independent Test**: With no sources, Home shows a welcome panel with **Add a source**, which opens
Settings → Sources; no rows. With sources all turned off, Home says so and links to Settings →
Sources. The two placeholder sentences never appear.

**Acceptance Scenarios**:

1. **Given** no sources, **When** Home opens, **Then** it shows a welcome panel that explains
   StreamShelf comes with no channels and that the user adds playlists they are allowed to use,
   with **Add a source** (opens Settings → Sources) and a link to Help → Getting started; no rows.
2. **Given** sources, all turned off, **When** Home opens, **Then** it says that every source is
   turned off and links to Settings → Sources; no channel rows (playlists may still show).
3. **Given** sources whose channels are all Not working, **When** Home opens, **Then** there is no
   genre row and no featured channel, and the status line explains that no channel worked at the
   last check, with **Check now** and a link to Discover's **All** health filter.
4. **Given** any state, **When** Home opens, **Then** the texts "No channel sources loaded yet" and
   "Channel discovery arrives in a future update" never appear.

---

### Edge Cases

- A channel in Continue watching is removed or its source turned off while Home is open: Play
  fails as it does elsewhere ("no longer available"), and the hero updates the next time Home
  opens.
- Very small libraries: a row with fewer channels than fit on a line shows what it has; a row of
  one channel is still shown.
- The same stream in several sources appears once per row, as in Discover.
- A channel can appear in more than one row (for example Recently Played and News); within one
  row it appears once.
- Channels without a genre, or with genre "General" or "Other", appear only in Recently added and
  Recently Played, not in genre rows.
- A user with 500 playlists or 50,000 channels: rows show a fixed number of items and **See all**
  for the rest; Home does not get slower with library size beyond the targets below.
- Show channel logos off: cards show initials, and Home requests no logo; on: only cards on
  screen request logos, as in Discover.
- History is cleared while Home is open: the Recently Played row and Continue watching disappear
  the next time Home is shown.
- A check that ends offline changes no health, so rows stay as they were.
- Window narrower than 900 px or text at 200%: rows wrap or scroll within themselves with
  keyboard-reachable controls; nothing is cut off and the page never scrolls sideways.

## Requirements *(mandatory)*

### Functional Requirements

**Layout and states**

- **FR-001**: Home MUST replace the placeholder and MUST never show the sentences "No channel
  sources loaded yet" or "Channel discovery arrives in a future update".
- **FR-002**: Home MUST choose its content from the library's state: no sources (welcome panel,
  User Story 4.1); every source off (User Story 4.2); otherwise the hero, the rows and the status
  line.
- **FR-003**: Home MUST show, top to bottom: the hero, the status line, then the rows in this order:
  Recently Played, My Playlists, News, Movies, Sports, Music, Kids, Recently added. A row with
  nothing to show MUST be hidden, not shown empty.
- **FR-004**: Each row MUST have a heading, show at most 12 items, and offer **See all** that opens
  the matching full page: Recently Played; My Playlists; Discover with only that genre filter;
  Discover sorted by Recently added.

**Hero**

- **FR-005**: The hero MUST show "Continue watching" with the most recently played history entry
  that is still available (a turned-on source lists its stream), when Keep playback history is on
  and such an entry exists.
- **FR-006**: Otherwise the hero MUST show "Featured" with one channel whose last check was Working,
  chosen by the same reliability order Discover's Reliability sort uses, so the choice is stable
  until health changes. Without any Working channel, the hero MUST be a short panel that points to
  Discover instead of featuring a channel.
- **FR-007**: The hero MUST show the channel's name, country, health label and last-checked time,
  and offer **Play** and **Details**. It MUST NOT use words that promise availability
  ("guaranteed", "live", "online"), per constitution Principle III.

**Rows**

- **FR-008**: The Recently Played row MUST show the newest history entries in the Recently Played
  page's order and form, including "No longer available" entries, and MUST be hidden when history
  is off or empty.
- **FR-009**: The My Playlists row MUST show playlists most recently changed first, each with its
  name and channel count; choosing one opens it.
- **FR-010**: Each genre row MUST list only channels from turned-on sources whose last check was
  Working or Unstable and that have that genre, most reliable first, each stream once.
- **FR-011**: The Recently added row MUST list the newest channels from turned-on sources by the
  time they were first added, excluding channels whose last check was Not working; channels not
  checked yet are included and labelled as such.
- **FR-012**: Channel cards on Home MUST be the same cards as in Discover: name, country, health
  label, logo or initials; choosing one opens the channel's details.
- **FR-013**: During a running check, health labels on Home MUST update in place without changing
  row membership or order; rows are rebuilt when the check ends or Home is shown again.

**Status line**

- **FR-014**: The status line MUST show the number of channels and turned-on sources and when
  channels were last checked; during a check, the same progress and **Stop** as the sidebar; when
  idle, **Check now**. It MUST say "Not checked yet" when no channel has been checked.
- **FR-015**: When sources exist but no channel's last check was Working or Unstable, Home MUST say
  so in plain words and link to Discover with the health filter set to All.

**Boundaries**

- **FR-016**: Home MUST use only data already stored on the device (sources, channels, health,
  history, playlists, scan state). It MUST NOT start a check by itself, contact any server, or
  download anything except channel logos for cards on screen while Show channel logos is on.
- **FR-017**: Home MUST NOT send stream addresses or stream keys to the interface, as for
  Recently Played since 007.

**Accessibility and keyboard**

- **FR-018**: Each row MUST be a named list (its heading); arrow keys MUST move between items in a
  row, Home and End to its ends, and Tab MUST move from a row to the next control; **See all** MUST
  be reachable by keyboard. Ctrl+1 MUST open Home with focus on its heading, as for other pages.
- **FR-019**: Home MUST meet the 007 rules: visible focus, names that include the visible text,
  contrast in the normal theme and in Windows contrast themes, text up to 200% and windows down to
  1024×640 without cut-off text or sideways page scrolling, and no motion when reduced motion is
  set.
- **FR-020**: Changes made while Home is open (a check ending, history cleared) MUST be announced
  politely at most once each, never per health update.

**Help and docs**

- **FR-021**: Help → Getting started and the README MUST describe Home.

### Key Entities *(include if feature involves data)*

- **Home view**: what Home shows for the current library: the state (no sources, all off, ready),
  the hero (continue watching, featured or none), and the rows in order with up to 12 items each
  and whether each has more. Computed from stored data each time Home is shown; nothing new is
  stored.
- **Hero item**: one channel (or history entry) with its kind (continue watching or featured),
  name, country, health label and last-checked time.
- **Home row**: a kind (recently played, playlists, a genre, recently added), a heading, its items
  and the page **See all** opens.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With 50,000 channels, Home shows its full content within 1 second of being opened,
  measured on the development PC with the app already running.
- **SC-002**: A returning user starts the channel they watched last in 1 action from Home (Play in
  the hero), and any of their 12 most recent channels in 2 actions.
- **SC-003**: In every library state (no sources; all sources off; never checked; nothing working;
  normal), Home shows no empty row and no text that contradicts the state, checked by tests for
  each state.
- **SC-004**: Every channel shown in a genre row or as Featured had Working or Unstable as its last
  check result, checked by tests; no text on Home uses the words "guaranteed", "live" or "online".
- **SC-005**: Opening Home causes no network request other than logo downloads while logos are
  on, checked by tests and the log.
- **SC-006**: Home passes the same keyboard, focus, contrast, text-size and contrast-theme checks
  as the 007 audit, with no new findings left open.

## Assumptions

- Rows hold up to 12 items, enough for one or two lines on a 1280-pixel-wide window; the rest is
  one **See all** away.
- The genre rows are fixed to the five §7.2 names (News, Movies, Sports, Music, Kids) in that
  order; Entertainment and Documentary stay reachable from Genres and Discover. Making rows
  configurable is out of scope.
- "Reliable" uses the order Discover's Reliability sort already defines (Working, then Unstable,
  then by recent success), so Home and Discover agree.
- "Recently added" means the time a channel was first added to the library, which is already
  stored; channels re-imported unchanged keep their original time.
- Featured is not personalised or random; it is the top Working channel by that order, so it
  changes only when health changes. Variety or rotation can come later.
- The Recently Played row reuses Recently Played's data (opaque IDs since 007); Home adds no new
  history and records nothing.
- The status line reuses the scan state the sidebar already shows; Home adds no new check
  behaviour, and the first-run notice still guards the first check.
- No new setting is added; Home cannot be turned off or rearranged.
- Out of scope: EPG ("what's on now"), personalised recommendations, favourites, and drag-to-
  reorder rows.

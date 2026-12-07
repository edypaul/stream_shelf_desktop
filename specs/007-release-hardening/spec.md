# Feature Specification: Release Hardening

**Feature Branch**: `007-release-hardening`

**Created**: 2026-12-07

**Status**: Draft

**Input**: User description: "Phase 7 — Polish and hardening (docs/StreamShelf_Product_Specification.md §13 Phase 7, §14 Definition of done, §7.3 Accessibility, §10 Security/privacy/robustness, §15 item 1). Make StreamShelf ready for a first Windows release. (1) Installer, signing and updates: a Windows installer that installs per user without admin rights, keeps the user's data on uninstall unless they choose to remove it, and upgrades in place keeping data; a documented code-signing strategy (the app may ship unsigned at first, with the SmartScreen effect explained); an update strategy decided (manual check against a published release feed, or none) that never runs without the user's consent. (2) Diagnostics: Settings → About can save a diagnostics report (app and schema version, OS, counts of sources, channels, playlists, recent scan summaries and recent log lines) that contains no stream addresses, file paths, channel or playlist names; log files rotate with a size cap; the user can open the log folder. (3) Reliability: the database is backed up automatically before a schema upgrade and the app recovers clearly from a damaged or newer database; scans tolerate sleep/resume and network changes; settings for scan concurrency and timeouts have safe bounds. (4) Accessibility and keyboard: a full keyboard-shortcut set with a shortcuts help dialog, visible focus everywhere, Windows high-contrast and text-scaling support up to 200%, and a final audit across all screens. (5) Hardening follow-ups from earlier phases: Recently Played stops sending stream keys to the webview and uses opaque IDs (006 research R2); a stream whose server name cannot be found gets its own "couldn't be reached" message instead of "didn't answer in time" (006 O3); the Discover timing tests stop being flaky in debug builds (006 O1). (6) Documentation: a user guide, source attribution and the legal/usage boundaries (§3, §14), privacy note, and troubleshooting. Decide whether more source adapters or a default enabled catalog are in scope (open decision §15 item 1); the default is to keep shipping with no catalog enabled. Everything stays local; nothing is sent anywhere without the user's action."

## Clarifications

### Session 2026-12-07

- Q: How does a user learn about and get a newer version? → A: No in-app updates for the first
  release; users download new installers themselves and About shows the version (the user asked
  for the recommended option). A user-started check can follow once releases are published.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Install, upgrade and uninstall safely (Priority: P1)

A person downloads the StreamShelf installer and installs it on their own Windows account without
being asked for an administrator password. Later they run the installer of a newer version over the
old one and everything they had (sources, channels, playlists, history, settings) is still there.
If they uninstall, their data stays on the computer unless they tick an option to remove it too.
Before installing they can read why Windows may warn about an unknown publisher.

**Why this priority**: Without a way to install and upgrade without losing data, there is no
release. Everything else in this feature is polish on top of it.

**Independent Test**: On a clean Windows user account, install, add a source and a playlist,
install a newer build over it, check the data, uninstall keeping data, reinstall, check the data
again, then uninstall with the remove option and confirm the data folder is gone.

**Acceptance Scenarios**:

1. **Given** a standard (non-administrator) Windows account, **When** the user runs the installer,
   **Then** it installs for that user only, without an elevation prompt, and adds a Start menu
   entry.
2. **Given** an installed earlier version with data, **When** the user installs a newer version,
   **Then** the app opens with all sources, channels, playlists, history and settings unchanged.
3. **Given** an installed app, **When** the user uninstalls and leaves the installer's remove-data
   option ("Delete the application data") unticked (the default), **Then** the app is removed and the data folder is kept; a later
   install finds the data.
4. **Given** an installed app, **When** the user uninstalls and ticks the remove-data option,
   **Then** the data folder, including logs and backups, is removed.
5. **Given** the installer is not signed by a trusted publisher, **When** Windows shows a
   SmartScreen warning, **Then** the release notes and the user guide explain the warning and how
   to check that the download is genuine.

---

### User Story 2 - Keep data safe across upgrades and recover from problems (Priority: P1)

Before the app changes its data to a newer layout, it makes a copy of the data. If the data is
damaged or was written by a newer version of StreamShelf, the app does not just stop: it explains
what happened in plain words and offers clear choices, without ever deleting the original file.

**Why this priority**: A first release will meet machines that sleep mid-write, disks that fill
up and users who go back to an older version. Losing someone's playlists is the worst outcome.

**Independent Test**: Start an older-layout data store and confirm a backup appears before the
upgrade; start with a damaged data file and with a newer-version file and follow each offered
choice to a working app.

**Acceptance Scenarios**:

1. **Given** data in an older layout, **When** the app upgrades it, **Then** a dated backup copy
   of the data is made first, and the upgrade does not start if the copy fails.
2. **Given** several upgrades over time, **When** backups pile up, **Then** only the most recent
   3 are kept.
3. **Given** a damaged data file, **When** the app starts, **Then** it shows "StreamShelf can't
   read its data" with the choices **Restore the latest backup** (when one exists), **Start with
   empty data** and **Open the data folder**; the damaged file is kept under a new name in every
   case.
4. **Given** data written by a newer StreamShelf, **When** this version starts, **Then** it says
   the data needs a newer version, offers **Open the data folder** and **Quit**, and changes
   nothing.
5. **Given** a scan is running, **When** the computer sleeps and wakes, or the network drops and
   returns, **Then** checks that failed during the gap are counted as temporary, not as confirmed
   failures, and the scan finishes or can be run again without leaving channels stuck in
   "checking".

---

### User Story 3 - Save a diagnostics report and find the logs (Priority: P2)

When something goes wrong, the user can save a diagnostics report from Settings → About to attach
to a support request, and open the folder with the log files. The report helps diagnose problems
without revealing what the user watches or where their files are.

**Why this priority**: After release, reports from users are the main way to find problems. It
matters less than not losing data.

**Independent Test**: Save a report through the save dialog, open it in a text editor and check
its sections; run an automated check over a report built from a library full of names and
addresses and confirm none appear.

**Acceptance Scenarios**:

1. **Given** Settings → About, **When** the user chooses **Save diagnostics report…** and a
   place, **Then** a text file is saved containing app and data versions, the Windows version,
   counts of sources, channels, playable channels and playlists, the last 5 scan summaries,
   current scan settings, and the last 200 log lines.
2. **Given** the user's library has channel names, playlist names, addresses and file locations,
   **When** a report is saved, **Then** it contains none of them; addresses are reduced to host
   names at most, and file locations to file names at most.
3. **Given** Settings → About, **When** the user chooses **Open log folder**, **Then** the folder
   with the log files opens in Windows Explorer.
4. **Given** long use, **When** logs grow, **Then** they never take more than about 5 MB on disk.

---

### User Story 4 - Use StreamShelf with the keyboard, high contrast and large text (Priority: P2)

A keyboard user can reach every function with documented shortcuts and see where focus is on
every screen. A user with Windows high contrast or text scaling at 200% can still read and use
every screen.

**Why this priority**: The product specification requires the app to be usable without a mouse
and with a screen reader (§7.3). Earlier phases covered each screen; this story checks the app as a
whole and adds what is missing.

**Independent Test**: Open the shortcuts help, use each listed shortcut, switch Windows to a high
contrast theme and to 200% text size, and walk every screen.

**Acceptance Scenarios**:

1. **Given** any screen, **When** the user presses the shortcuts key (F1 or `?` outside text
   fields), **Then** a dialog lists every shortcut, grouped by area, and closes with Esc.
2. **Given** the main window, **When** the user uses the navigation shortcuts (one per main
   section), **Then** the matching page opens and focus moves to its heading.
3. **Given** Windows high contrast is on, **When** the user walks every screen, **Then** every
   control, its focus outline, health states and selected items are visible, and no information
   is carried by colour alone.
4. **Given** Windows text size at 200%, **When** the user walks every screen at the smallest
   supported window size, **Then** no text is cut off or overlapped and nothing needs sideways
   scrolling except wide tables designed to scroll.
5. **Given** any interactive element, **When** it gets keyboard focus, **Then** a visible focus
   outline is shown.

---

### User Story 5 - Clearer messages and fewer details leaving the backend (Priority: P3)

When a stream's server name doesn't exist, the user is told the stream "couldn't be reached"
instead of being told the server is slow. Recently Played works as before but no longer passes
stream addresses to the screen layer.

**Why this priority**: Follow-ups from earlier phases that improve honesty and privacy but do not
block a release.

**Independent Test**: Play a stream whose host doesn't exist and read the message; play from
Recently Played and confirm it still works while the screen layer receives no stream addresses.

**Acceptance Scenarios**:

1. **Given** a stream whose server name cannot be found, **When** the user plays it, **Then** the
   message says the stream couldn't be reached and suggests checking the address or the
   connection, distinct from the message for a server that is slow to answer.
2. **Given** Recently Played entries, **When** the user plays them or clears the history, **Then**
   everything works as before, and the entries the screen receives carry no stream addresses or
   stream keys.

---

### User Story 6 - Read the guide, attribution and boundaries (Priority: P3)

A user can read, inside the app and without a network connection, how StreamShelf works, how to
add sources, what the health labels mean, how playlists and import/export work, what stays on
their computer, the legal and usage boundaries, where each source came from, and how to solve
common problems.

**Why this priority**: The definition of done (§14) requires the app to document source
attribution and the legal/usage boundaries. The guide also reduces support requests.

**Independent Test**: With the network off, open Help from the navigation and read each section;
check that every source's attribution is reachable from the app.

**Acceptance Scenarios**:

1. **Given** the app with no network, **When** the user opens **Help**, **Then** the user guide
   opens with sections for getting started, sources, health labels, playing, playlists and
   import/export, privacy, legal and usage boundaries, and troubleshooting.
2. **Given** configured sources, **When** the user looks for where channels came from, **Then**
   each source's name, address type and attribution or terms (when the source gave them) are
   shown in Settings → Sources, and the Help explains that user-added sources are the user's
   responsibility.
3. **Given** a common problem (a stream won't play, a source fails to load, the app warns about
   its data), **When** the user opens Troubleshooting, **Then** it explains the likely causes and
   the next steps in plain words.

---

### Edge Cases

- The backup before an upgrade fails because the disk is full: the upgrade does not run, the app
  says it needs free space and opens with nothing changed.
- The latest backup is itself damaged: Restore uses the newest backup that can be read; if none
  can be read, it says so and Start with empty data remains.
- The user chooses Start with empty data and later wants the old data: the damaged file is kept
  under a dated name in the data folder and the guide explains how to send it for help.
- A second copy of the app is started while the first is running: the second brings the first
  window to the front instead of opening the data twice.
- The installer runs while the app is open: it asks the user to close StreamShelf first.
- The user saves a diagnostics report to a folder they can't write to: the save fails with the
  usual "couldn't be saved" message and nothing is half-written.
- Log lines from before this feature might contain details later rules exclude: the report
  filters every line it includes, not only new ones.
- A shortcut is pressed while typing in a text field: single-key shortcuts are ignored there;
  shortcuts with Ctrl still work.
- High contrast is switched on while the app is open: the app follows without a restart.
- The computer sleeps during playback: on wake the player shows the usual reconnect or error
  behaviour from Phase 5, never a frozen picture with no message.

## Requirements *(mandatory)*

### Functional Requirements

**Installation, signing and updates**

- **FR-001**: The app MUST ship as a Windows installer that installs for the current user only,
  without administrator rights, and adds Start menu and uninstall entries.
- **FR-002**: Installing a newer version over an older one MUST keep all user data and settings;
  installing an older version over a newer one MUST be refused or warned about by the installer.
- **FR-003**: Uninstalling MUST keep the user's data by default and MUST offer an option, off by
  default, to remove the data folder including logs and backups.
- **FR-004**: The project MUST document its code-signing strategy: the first release may be
  unsigned; the release notes and user guide MUST explain the resulting SmartScreen warning and
  give a way to check the download (a published checksum).
- **FR-005**: The first release MUST have no in-app update check: users get newer versions by
  downloading the new installer themselves, and Settings → About shows the installed version. The
  app MUST NOT contact any server about updates and MUST NOT download or install anything by
  itself. A user-started "Check for updates" can be added once releases are published.
- **FR-006**: Only one copy of the app MUST run at a time; starting it again MUST bring the open
  window to the front.

**Data safety and recovery**

- **FR-007**: Before any upgrade of the data layout, the app MUST make a dated backup copy of the
  data; if the copy fails, the upgrade MUST NOT run and the user MUST be told why.
- **FR-008**: The app MUST keep at most the 3 most recent automatic backups.
- **FR-009**: When the data cannot be read because it is damaged, the app MUST show a recovery
  screen with **Restore the latest backup** (when a readable backup exists), **Start with empty
  data** and **Open the data folder**; whichever is chosen, the damaged file MUST be kept under a
  dated name.
- **FR-010**: When the data was written by a newer StreamShelf, the app MUST say a newer version
  is needed, offer **Open the data folder** and **Quit**, and MUST NOT change the data.
- **FR-011**: Checks that fail because the computer slept or the network was down MUST be recorded
  as temporary failures, never as confirmed ones; after sleep or a network change, no channel MUST
  stay in "checking", and a running scan MUST either continue or end with a result that says it
  was interrupted.
- **FR-012**: Existing bounds on scan settings (concurrent checks 1–32, network timeout 2–60 s,
  freshness 1–168 h) MUST stay enforced, and the settings screen MUST show the allowed range next
  to each.

**Diagnostics**

- **FR-013**: Settings → About MUST offer **Save diagnostics report…**, saved through the system
  save dialog, as a text file with: app version, data version, Windows version, counts of sources
  (on and off), channels, playable channels, playlists and playlist entries, the last 5 scan
  summaries, current scan and playback settings, and the last 200 log lines.
- **FR-014**: The report MUST NOT contain stream addresses, file or folder paths, channel names,
  playlist names, source names or user-entered text; addresses MAY appear as host names only and
  files as file names only. Every included log line MUST be filtered by the same rules.
- **FR-015**: Settings → About MUST offer **Open log folder**, which opens the log folder in the
  file manager.
- **FR-016**: Log files MUST stay within about 5 MB in total by rotating older files away.

**Accessibility and keyboard**

- **FR-017**: The app MUST provide keyboard shortcuts for: opening each main section, focusing
  search, opening the shortcuts help, playing/pausing and closing the player, and the existing
  playlist moves; single-key shortcuts MUST NOT fire while typing in a text field.
- **FR-018**: A shortcuts help dialog MUST list every shortcut, grouped by area, open with F1 or
  `?`, and be reachable from Help.
- **FR-019**: Every interactive element MUST show a visible focus outline when focused by
  keyboard.
- **FR-020**: In Windows high contrast mode, every control, focus outline, selection and health
  state MUST remain visible and distinguishable, using the system colours.
- **FR-021**: At 200% Windows text size and the smallest supported window size, no text MUST be
  cut off or overlap, and no page MUST need sideways scrolling except tables designed to scroll.
- **FR-022**: A final accessibility audit MUST cover every screen and dialog (contrast, names,
  focus order, announcements, reduced motion) and record its results.

**Hardening follow-ups**

- **FR-023**: A stream whose server name cannot be found, or whose server refuses the connection,
  MUST get its own message ("couldn't be reached", with a hint to check the address or the
  connection), separate from the message for a server that doesn't answer in time.
- **FR-024**: Recently Played MUST stop passing stream addresses or stream keys to the screen
  layer, identifying entries by opaque IDs, with no change in what the user can do.
- **FR-025**: The automated timing checks for Discover MUST give consistent results on the
  reference machine, so that the quality gate does not fail at random.

**Documentation and sources**

- **FR-026**: The app MUST include a Help section, available without a network connection, with a
  user guide covering getting started, sources, health labels, playing, playlists and
  import/export, privacy, legal and usage boundaries, and troubleshooting.
- **FR-027**: The legal and usage boundaries MUST state that StreamShelf does not host or provide
  streams, does not bypass access controls, and that user-added sources are the user's
  responsibility (§3).
- **FR-028**: Settings → Sources MUST show each source's attribution and terms link when the
  source provides them, so every channel's origin can be traced from the app.
- **FR-029**: The project README and release notes MUST describe installing, upgrading,
  uninstalling, the signing status and the privacy note.
- **FR-030**: The first release MUST ship with no catalog enabled by default and no new built-in
  source adapters; §15 item 1 is recorded as decided ("none enabled by default; users add their
  own").

**Privacy**

- **FR-031**: Nothing introduced by this feature MUST send data off the computer without the
  user's action; there MUST be no telemetry.

### Key Entities *(include if feature involves data)*

- **Data backup**: a dated copy of the user's data made before a layout upgrade; at most 3 kept;
  has a creation time and the data version it holds.
- **Kept damaged file**: the user's unreadable data file moved aside under a dated name when
  recovery starts; never deleted by the app.
- **Diagnostics report**: a text file the user saves; holds versions, counts, scan summaries,
  settings and filtered log lines; contains no personal content.
- **Shortcut**: a key combination, its area and what it does; listed in the shortcuts help.
- **Recently Played entry (revised)**: identified to the screen layer by an opaque ID instead of
  its stream key.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a standard Windows 10 or 11 user account, installation completes in under 2
  minutes with no administrator prompt.
- **SC-002**: Upgrading from the previous release keeps 100% of sources, channels, playlists and
  their order, history and settings.
- **SC-003**: Every data-layout upgrade is preceded by a backup; from a damaged data file, a user
  reaches a working app in at most 3 actions, and the damaged file is still on disk afterwards.
- **SC-004**: A user saves a diagnostics report in at most 3 actions from Settings; an automated
  check over a report built from a library with thousands of names and addresses finds none of
  them.
- **SC-005**: Every main task (browse, search, filter, play, manage playlists, import, export,
  change settings, save a report) can be done with the keyboard alone, and every shortcut is
  listed in the shortcuts help.
- **SC-006**: Every screen passes a walk-through in a Windows high contrast theme and at 200% text
  size with no hidden controls, cut-off text or unexpected sideways scrolling.
- **SC-007**: After the computer sleeps for 10 minutes during a scan, no channel is marked as a
  confirmed failure because of the sleep, and none stays in "checking".
- **SC-008**: On the reference machine, the full automated test suite passes 3 times in a row and
  the Discover timing tests pass 10 times in a row, with no random timing failures.
- **SC-009**: A first-time user finds the legal and usage boundaries and a source's attribution
  from the app in at most 2 actions each, with no network connection.
- **SC-010**: Logs on disk never exceed about 5 MB after a week of daily use.

## Assumptions

- Windows 10 (version 1809 or later) and Windows 11 are the supported platforms for the first
  release; macOS and Linux packages are out of scope.
- The installer is per-user, so the app and its data live in the user's own folders and no
  administrator is needed for install, upgrade or uninstall.
- A code-signing certificate is not available yet; signing is documented as a later step and the
  first release is published with a checksum.
- Log rotation (1 MB per file, 5 files) and the scan-setting bounds already exist from earlier
  phases; this feature keeps them and makes them visible rather than redesigning them.
- The diagnostics report is plain text the user can read before sending; the app never sends it.
- The Help content is written in English, like the rest of the app; translation is out of scope.
- "Smallest supported window size" stays as defined in Phase 1.
- No new built-in catalogs or source adapters are added (decided for §15 item 1); users keep
  adding their own sources by file or web address.
- EPG (§15 item 3) remains out of scope.
- There is no published release location yet, so the first release has no in-app update check
  (FR-005).

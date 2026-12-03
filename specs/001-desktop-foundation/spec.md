# Feature Specification: Desktop Foundation

**Feature Branch**: `001-desktop-foundation`

**Created**: 2026-12-03

**Status**: Draft

**Input**: User description: "Phase 1 — Desktop foundation, per docs/StreamShelf_Product_Specification.md §13 Phase 1: Tauri 2 desktop shell with dark Netflix-inspired layout and primary navigation (§5), SQLite database with migrations for the §8 tables, typed frontend/backend command bridge (get_app_status, get/update settings), basic Settings screen. Acceptance: app launches on Windows, persists local data, navigation works. Out of scope: catalog ingestion, scanning, playback, playlists."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Launch the app and move between sections (Priority: P1)

A Windows user starts StreamShelf from the Start menu or a shortcut. A dark, cinematic
application window opens showing the StreamShelf name and a primary navigation with the
sections Home, Discover, Countries, Languages, Genres, My Playlists, Recently Played, and
Settings. The user can open any section with the mouse or keyboard. Sections whose content
arrives in later phases show a friendly empty state explaining that nothing is available yet,
rather than a blank or broken screen.

**Why this priority**: Without a launching, navigable shell there is nothing to build on; every
later phase plugs its screens into this frame.

**Independent Test**: Install/run the app on a clean Windows machine, confirm the window opens,
and visit each of the eight sections by mouse and then by keyboard only.

**Acceptance Scenarios**:

1. **Given** the app has never been run on this machine, **When** the user launches it,
   **Then** the main window opens on the Home section with the dark visual style and all eight
   navigation entries visible.
2. **Given** the app is open, **When** the user selects any navigation entry, **Then** that
   section is displayed and the navigation clearly indicates which section is active.
3. **Given** the app is open, **When** the user navigates using only the keyboard (Tab,
   Shift+Tab, Enter, arrow keys), **Then** every navigation entry can be reached and activated,
   and the focused element always has a visible focus indicator.
4. **Given** a section with no content yet (e.g., Discover), **When** the user opens it,
   **Then** an empty state explains that content will appear once channel sources are available.
5. **Given** the app is open, **When** the user resizes the window down to its minimum size or
   changes Windows display scaling, **Then** the layout remains usable with no overlapping or
   clipped navigation.

---

### User Story 2 - Change settings and have them remembered (Priority: P2)

The user opens Settings and adjusts preferences that later phases will rely on: whether to scan
on startup, how long check results stay fresh, how many checks may run at once, the network
timeout, and whether to keep a local playback history. Changes are saved, confirmed visibly, and
are still in effect after the app is closed and reopened.

**Why this priority**: Proves that the app persists local data across restarts — the core
acceptance criterion of this phase — through a feature the user can see.

**Independent Test**: Change every setting, close the app, reopen it, and confirm each value is
retained; enter out-of-range values and confirm they are rejected with a clear message.

**Acceptance Scenarios**:

1. **Given** a first launch, **When** the user opens Settings, **Then** every setting shows its
   documented default value.
2. **Given** the Settings screen, **When** the user changes a setting to a valid value,
   **Then** the change is saved automatically and the user sees a visible "Saved"
   confirmation.
3. **Given** saved settings, **When** the user closes and reopens the app, **Then** all settings
   show the values last saved.
4. **Given** the Settings screen, **When** the user enters an out-of-range value (e.g., a
   timeout of 0 seconds), **Then** the value is not saved and an inline message explains the
   allowed range.
5. **Given** modified settings, **When** the user chooses "Restore defaults" and confirms,
   **Then** all settings return to their default values and are persisted.
6. **Given** settings that control features not yet built (scanning, history), **When** the user
   views them, **Then** the screen indicates they take effect in a future release.

---

### User Story 3 - See app status and data health (Priority: P3)

The user (or a reviewer diagnosing a problem) opens an "About & diagnostics" area in Settings
and sees the app version, whether the local data store is ready, the data store's schema
version, and where local data is kept. If the local data store cannot be opened, the app shows
a clear error screen instead of failing silently.

**Why this priority**: Gives reviewers a way to verify persistence and upgrades, and gives
users a recoverable path when local data is damaged; valuable but not needed for basic use.

**Independent Test**: Open About & diagnostics and verify the reported values; then simulate an
unreadable data store and confirm the error screen appears and no data is deleted.

**Acceptance Scenarios**:

1. **Given** a normal launch, **When** the user opens About & diagnostics, **Then** the app
   version, data store status "Ready", schema version, and the local data folder location are
   shown.
2. **Given** an app update that adds data store changes, **When** the user launches the new
   version, **Then** existing settings are preserved and the reported schema version increases.
3. **Given** the local data store is unreadable or corrupted, **When** the user launches the
   app, **Then** a clear error screen explains the problem, shows the data folder location, and
   the damaged data is left untouched (not overwritten or deleted).

---

### Edge Cases

- **First launch with no data folder**: the data folder and data store are created
  automatically; no prompt is needed.
- **Data store written by a newer app version**: the app refuses to modify it and shows a
  message asking the user to update, rather than downgrading or erasing data.
- **Data folder not writable** (permissions, full disk): an error screen explains the problem;
  the app does not crash.
- **Second instance launched while the app is open**: the existing window is brought to the
  front instead of opening a second copy that could write to the same data store.
- **Invalid settings value stored on disk** (e.g., edited by hand): the app falls back to the
  default for that setting and keeps the others.
- **App closed while a setting is being saved**: on next launch, settings are either the old or
  the new value, never a partially written or corrupted state.
- **Reduced-motion preference enabled in Windows**: hover/focus animations are minimized.

## Requirements *(mandatory)*

### Functional Requirements

**Application shell**

- **FR-001**: The app MUST run as a native desktop application on Windows 10 (version 1809 or
  later) and Windows 11.
- **FR-002**: The app MUST present a dark visual theme (near-black/charcoal background, strong
  typography, a sparingly used warm/red accent) that does not use Netflix names, logos, or
  assets.
- **FR-003**: The app MUST provide primary navigation to exactly these sections: Home, Discover,
  Countries, Languages, Genres, My Playlists, Recently Played, Settings.
- **FR-004**: The app MUST indicate the currently active section in the navigation in a way that
  does not rely on color alone.
- **FR-005**: Each section not delivered in this phase MUST show an empty state with a short
  explanation instead of a blank screen.
- **FR-006**: The Home section MUST show a hero area placeholder and a status line indicating
  that no channel sources have been loaded yet.
- **FR-007**: All interactive elements MUST be reachable and operable by keyboard, with a
  visible focus indicator; icon-only controls MUST have accessible labels.
- **FR-008**: Text and controls MUST meet a contrast ratio of at least 4.5:1 for normal text.
- **FR-009**: The layout MUST remain usable from a minimum window size of 1024×640 logical
  pixels up to full screen, at Windows display scaling from 100% to 200%.
- **FR-010**: The app MUST respect the operating system's reduced-motion preference.
- **FR-011**: Only one instance of the app MUST run at a time; launching again MUST focus the
  existing window.

**Local data**

- **FR-012**: The app MUST store all data locally in the user's application-data folder and
  MUST NOT require an account or network connection to start.
- **FR-013**: On first launch the app MUST create the local data store, including storage
  structures for all entities listed under Key Entities, even though most are unused in this
  phase.
- **FR-014**: The data store structure MUST be versioned; on each launch the app MUST apply any
  pending upgrades in order and record the resulting version.
- **FR-015**: Upgrades MUST preserve existing data; if an upgrade fails, the app MUST leave the
  data store in its previous state and show an error screen.
- **FR-016**: The app MUST NOT open a data store whose version is newer than it supports, and
  MUST tell the user to update the app.
- **FR-017**: The app MUST NOT delete or overwrite an unreadable data store automatically.

**Settings**

- **FR-018**: The Settings screen MUST let users view and change these settings, with these
  defaults and allowed ranges:

  | Setting | Default | Allowed values |
  |---|---|---|
  | Scan on startup | On | On / Off |
  | Check freshness (cache time-to-live) | 24 hours | 1–168 hours |
  | Maximum concurrent checks | 8 | 1–32 |
  | Network timeout | 10 seconds | 2–60 seconds |
  | Keep playback history | On | On / Off |

- **FR-019**: Settings changes MUST be validated before saving; invalid values MUST be rejected
  with an inline message stating the allowed range.
- **FR-020**: Saved settings MUST persist across app restarts and app upgrades.
- **FR-021**: Users MUST be able to restore all settings to defaults after confirming.
- **FR-022**: Settings that only take effect in later phases MUST be labeled as such.
- **FR-023**: Settings writes MUST be atomic: an interrupted save MUST leave either the previous
  or the new values, never a mix that fails validation.

**App status**

- **FR-024**: The app MUST provide an About & diagnostics area showing app version, data store
  status (Ready / Error), data store schema version, and the local data folder location.
- **FR-025**: The user interface MUST obtain app status and settings only through a defined,
  typed set of operations offered by the app's background layer, so later phases can extend the
  same contract.
- **FR-026**: Errors shown to users MUST be readable plain-language messages and MUST NOT expose
  internal stack traces.

**Out of scope for this feature**

- Catalog/source ingestion, channel scanning and validation, search, playback, and playlist
  management. Navigation entries for these exist but show empty states.
- Source catalog management, import/export, and appearance settings beyond the default dark
  theme.
- Installer signing and auto-update.

### Key Entities *(include if feature involves data)*

- **Settings**: User preferences listed in FR-018; one value per setting, each with a default
  and an allowed range. Fully used in this phase.
- **App Status**: Read-only snapshot of app version, data store readiness, schema version, and
  data folder location. Computed at runtime, not edited by users.
- **Source** *(structure only)*: A configured catalog provider — identity, display name,
  location, format, attribution and terms link, enabled flag.
- **Channel** *(structure only)*: A normalized TV channel — clean and original names, stream
  address, logo, country, source reference, health status, timestamps.
- **Channel Language / Channel Genre** *(structure only)*: Zero or more languages and genres
  associated with a channel.
- **Playlist** *(structure only)*: A named, user-created collection with optional description
  and timestamps.
- **Playlist Entry** *(structure only)*: An ordered reference from a playlist to a channel that
  survives the channel becoming unavailable.
- **Health Check** *(structure only)*: A record of one validation attempt for a channel —
  time, outcome, and a safe error description.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a typical Windows 10/11 PC, the main window with navigation is visible within
  3 seconds of launching the app (warm start).
- **SC-002**: 100% of the eight navigation sections can be opened using only the keyboard, and
  focus is visible at every step.
- **SC-003**: 100% of settings changes made in a session are present after closing and
  reopening the app (verified across all five settings).
- **SC-004**: After upgrading from a build with an earlier data store version, 100% of
  previously saved settings are retained.
- **SC-005**: 100% of out-of-range settings entries are rejected with a message naming the
  allowed range.
- **SC-006**: The layout shows no clipped or overlapping navigation at 100%, 125%, 150%, and
  200% display scaling and at the minimum window size.
- **SC-007**: When the data store is unreadable, the app shows an explanatory error screen in
  100% of attempts and the damaged file remains byte-for-byte unchanged.

## Assumptions

- Target users are Windows desktop users; Windows 10 1809+ is the oldest supported version
  because it is the oldest that supports the required embedded web runtime.
- A single local user profile is assumed; no multi-user or roaming sync is required.
- Settings auto-save on change (with visible confirmation) is the default interaction; this is
  a UX detail that may be revisited in planning.
- The default values in FR-018 are reasonable starting points drawn from the product spec's
  scan settings (§6.5) and are configurable later.
- Storage structures for future entities are created now so later phases add data, not
  reshape the foundation; their fields follow product spec §6.2 and may be refined by later
  phases through versioned upgrades.
- Running the app in a development build is sufficient to meet "launches on Windows" for this
  phase; a signed installer is deferred to Phase 7.
- Product specification: `docs/StreamShelf_Product_Specification.md` (§5, §7, §8, §13 Phase 1).

# Feature Specification: Discovery Experience

**Feature Branch**: `004-discovery-experience`

**Created**: 2026-12-04

**Status**: Draft

**Input**: User description: "Phase 4" (docs/StreamShelf_Product_Specification.md §13 Phase 4 — Discovery experience: search; country, language, genre, and health filters; channel cards and detail view; sorting and pagination/virtualization as needed. Acceptance: users can find a validated channel using search and filters.)

## Clarifications

### Session 2026-12-04

- Q: Should search find a word inside another word ("news" finds "Euronews"), or only at the start of words? → A: Anywhere in the text; every typed word must still appear, in any order (no typo tolerance).
- Q: Should channel details open in a side panel over the Discover grid, or on a separate page? → A: A side panel over the grid, the same pattern as the Phase 3 per-source list; Escape or Close returns focus to the card.
- Q: When a background scan finishes while browsing Discover, should the grid reload by itself or keep its place and offer an update? → A: Keep the results as they are and show a notice "Channel health changed — Update results"; the results reload when it is chosen or when the search, filters, or sort change.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Search across all channels (Priority: P1)

A user opens **Discover** and sees every channel from all their turned-on sources as a grid of channel cards. Each card shows the channel's logo or a neutral placeholder, its clean name, its country, and its health (label and icon). As the user types in the search box ("euronews", "deportes", "france"), the grid narrows to matching channels within a moment. Search matches the clean name, the original name from the catalog, and the channel's country, languages, and genres. By default only Working and Unstable channels are shown, with a visible count of how many matches are hidden by the health filter.

**Why this priority**: It is the phase's acceptance criterion ("find a validated channel using search") and the first place where channels from all sources come together. Filters (Story 2) and details (Story 3) build on this grid.

**Independent Test**: Import two sources that share some channels, check them, open Discover, and search for a known channel by part of its clean name, by its original catalog name, and by its country name; each search shows that channel, shows a stream that appears in both sources only once, and hides Not working channels unless the health filter is changed.

**Acceptance Scenarios**:

1. **Given** sources with checked channels, **When** the user opens Discover, **Then** a grid of channel cards from all turned-on sources appears, showing only Working and Unstable channels, with the total shown and a count of channels hidden by the health filter.
2. **Given** the Discover grid, **When** the user types part of a channel's name, in any case and with or without accents ("telefe" finds "Telefé"), **Then** the grid shows matching channels and updates as the user keeps typing.
3. **Given** a channel whose catalog name was cleaned ("US| CNN HD [Geo-blocked]" shown as "CNN"), **When** the user searches for text found only in the original name, **Then** the channel is found.
4. **Given** a search with no matches, **When** results are shown, **Then** the page says no channels match, shows the search text, and offers to clear the search and filters.
5. **Given** the same stream listed in two sources, **When** it appears in Discover, **Then** it is shown once.
6. **Given** a source that is turned off, **When** the user browses Discover, **Then** none of its channels appear.
7. **Given** no sources yet, **When** the user opens Discover, **Then** the page explains that channels come from sources and links to Settings → Sources.

---

### User Story 2 - Filter and sort (Priority: P2)

The user narrows Discover with filters for **Country**, **Language**, **Genre**, **Health**, and **Source**. Each filter lists the values that exist in the user's channels, with how many channels each has, and allows choosing more than one value ("Spain" and "Mexico"). Filters combine with the search text. The user can sort by **Name**, **Country**, **Recently added**, or **Reliability**. Active filters appear as removable chips above the grid, and **Clear all** resets everything except the sort.

**Why this priority**: Filters by country, language, genre, and health are named in the phase scope and in the MVP definition of done. They make large catalogs usable, but searching (Story 1) alone already lets a user find a known channel.

**Independent Test**: With a fixture catalog whose channels have known countries, languages, genres, and health, apply each filter alone and in combination with a search, and compare the shown channels, counts, and order for each sort with the expected lists.

**Acceptance Scenarios**:

1. **Given** Discover, **When** the user picks Country "Spain", **Then** only channels whose country is Spain are shown, and a removable "Spain" chip appears.
2. **Given** Country "Spain" is active, **When** the user also picks "Mexico", **Then** channels from either country are shown.
3. **Given** Country "Spain" and Genre "News" are active, **When** results are shown, **Then** only Spanish news channels are shown (different filters must all match).
4. **Given** channels with no known country (or language), **When** the user opens that filter, **Then** an "Unknown" value is listed and can be chosen.
5. **Given** the Health filter, **When** the user chooses All, Working & unstable (default), Not working, or Not checked yet, **Then** the grid follows that choice, as in the per-source list.
6. **Given** any filter or search, **When** the counts beside filter values are shown, **Then** they reflect the other active filters and the search, so a value never promises results it cannot show.
7. **Given** sort Reliability, **When** results are shown, **Then** Working channels come before Unstable ones, then Not checked yet, then Not working, and within each group channels whose recent checks succeeded more often come first.
8. **Given** active filters, **When** the user chooses Clear all, **Then** the search and every filter return to their defaults and the grid shows all Working and Unstable channels.
9. **Given** a search, filters, and sort, **When** the user opens a channel and comes back, or visits another page and returns to Discover in the same session, **Then** the same search, filters, sort, and scroll position are restored.

---

### User Story 3 - Channel details (Priority: P2)

From any card, the user opens a channel's detail view, a side panel over the grid (the same pattern as the Phase 3 per-source list), so the grid, search, and scroll position stay in place underneath. It shows the logo or placeholder, the clean name, the original catalog name, country, languages, genres, quality badge (for example "HD"), the catalog group, health with its last-checked time and plain reason, recent checks, and every source that lists this stream with its attribution (user-provided sources are labelled so). The user can run **Check again** from here. Play is not offered yet; it arrives with playback in Phase 5.

**Why this priority**: The detail view is named in the phase scope and lets the user confirm a channel is the right one and whether it works. It reuses the health details and Check again from Phase 3.

**Independent Test**: Open the detail view of a fixture channel that appears in two sources and has a cleaned name, languages, genres, and a check history; compare every shown field with the stored values, run Check again, and confirm focus returns to the card when the view closes.

**Acceptance Scenarios**:

1. **Given** a card, **When** the user opens it with a click, Enter, or Space, **Then** the detail view shows all fields listed above, with "Unknown" for missing country or language.
2. **Given** a stream that appears in two sources, **When** its details are shown, **Then** both sources are listed with their names and attribution.
3. **Given** the detail view, **When** the user chooses Check again, **Then** the channel is checked and the new health shows in the view and on its card.
4. **Given** the detail view, **When** the user closes it (Escape or the close button), **Then** focus returns to the card it was opened from.
5. **Given** a channel's health, **When** it is shown anywhere in Discover, **Then** it uses a label and icon, a last-checked time, and never claims the stream is guaranteed to work.

---

### User Story 4 - Browse by country, language, and genre (Priority: P3)

The **Countries**, **Languages**, and **Genres** pages in the navigation list each country, language, or genre found in the user's channels, with the number of Working and Unstable channels for each. Choosing one opens Discover filtered to it ("Countries → Spain" shows Discover with Country "Spain").

**Why this priority**: These pages already exist as placeholders in the navigation and make browsing without typing possible. They are entry points into the Discover filters from Story 2, so they add little new behavior.

**Independent Test**: With a fixture catalog of known countries, languages, and genres, open each page, compare the listed entries and counts with the expected values, choose one, and confirm Discover opens with exactly that filter.

**Acceptance Scenarios**:

1. **Given** channels from several countries, **When** the user opens Countries, **Then** each country with at least one channel is listed with its name and number of Working and Unstable channels, sorted by name, plus "Unknown" when some channels have no country.
2. **Given** the Languages or Genres page, **When** it is opened, **Then** it lists languages or genres the same way.
3. **Given** any entry, **When** the user chooses it, **Then** Discover opens with that single filter active, the search empty, and the other filters at their defaults.

---

### Edge Cases

- **Large catalogs**: with tens of thousands of channels, the grid scrolls smoothly and results arrive in pages as the user scrolls.
- **Scan running**: while a scan changes health, cards update their health label in place. The set of shown channels is never reshuffled under the user; when a scan ends with health changes, a notice "Channel health changed — Update results" appears, and the results reload only when the user chooses it or changes the search, filters, or sort.
- **Channel removed meanwhile**: if a source is updated, refreshed, turned off, or removed while Discover is shown (for example, a web catalog refreshed by a background scan), the same "Update results" notice appears instead of reshuffling the grid; a card or an open detail view for a channel that no longer exists says so instead of showing stale data.
- **Missing metadata**: channels without logo, country, language, or genre show a neutral placeholder or "Unknown" and are still found by name.
- **Long or unusual names**: very long names wrap or truncate with the full name available to assistive technology and on hover; right-to-left and non-Latin names display correctly and are searchable.
- **Search text**: only plain text is searched; characters such as `%`, `_`, `*`, quotes, and very long input (more than 200 characters) are handled as ordinary text and never cause errors.
- **Same channel, different streams**: two different stream addresses for the same named channel are separate cards; channels are never merged by name alone (product spec §6.3).
- **Unknown health**: channels never checked appear only when the Health filter includes Not checked yet.

## Requirements *(mandatory)*

### Functional Requirements

**Discover grid and search**

- **FR-001**: Discover MUST show channels from all turned-on sources as a grid of cards, each showing a logo or placeholder, the clean name, the country, a quality badge when known, and the health label with icon.
- **FR-002**: A stream address that appears in more than one turned-on source MUST appear once in Discover.
- **FR-003**: Discover MUST show the number of matching channels and the number hidden by the health filter; the hidden count MUST let the user show them.
- **FR-004**: Search MUST match, as the user types, the clean name, original name, country name, language names, and genre labels, ignoring case and accents. Every word typed MUST appear somewhere in that text, in any order ("24 france" finds "France 24"), and may be part of a longer word ("euro" and "news" both find "Euronews").
- **FR-005**: Search input MUST be treated as plain text, limited to 200 characters, and MUST never cause an error.
- **FR-006**: When nothing matches, Discover MUST say so, repeat the search text, and offer to clear the search and filters.
- **FR-007**: With no sources, Discover MUST explain where channels come from and link to Settings → Sources.

**Filters and sorting**

- **FR-008**: Discover MUST offer filters for Country, Language, Genre, Health, and Source. Country, Language, Genre, and Source MUST allow several values; a channel matches a filter when it has any chosen value, and MUST match every active filter.
- **FR-009**: Each filter MUST list only values present in the user's channels, plus "Unknown" when some channels lack that value, each with the number of matching channels given the search and the other active filters. A chosen value stays listed, with its count (possibly 0), until it is removed.
- **FR-010**: The Health filter MUST offer All, Working & unstable (default), Not working, and Not checked yet, with the same meaning as the per-source list (Phase 3 FR-022).
- **FR-011**: Active filters MUST be shown as removable chips, and **Clear all** MUST reset the search and all filters to their defaults.
- **FR-012**: Discover MUST sort by Name (default, A–Z, ignoring case and accents), Country (then name), Recently added (newest first), or Reliability (Working, Unstable, Not checked yet, Not working; then share of successful recent checks; then name).
- **FR-013**: The search, filters, sort, and scroll position MUST be kept for the rest of the session when the user opens a channel or visits another page.

**Channel details**

- **FR-014**: The detail view MUST open as a side panel over the Discover grid, leaving the grid, search, filters, and scroll position unchanged underneath, and MUST show the logo or placeholder, clean name, original name, country, languages, genres, quality, catalog group, health with last-checked time and reason, the most recent checks, and every turned-on source listing the stream with its attribution, labelling user-provided sources.
- **FR-015**: The detail view MUST offer Check again with the same behavior as Phase 3 (FR-025).
- **FR-016**: Closing the detail view MUST return focus to the card it was opened from.
- **FR-017**: If the channel no longer exists, the detail view MUST say so instead of showing stale data.

**Browsing pages**

- **FR-018**: The Countries, Languages, and Genres pages MUST list each value found in the user's channels (plus "Unknown" where some channels lack it) with its number of Working and Unstable channels, sorted by name. Home stays a placeholder in this phase.
- **FR-019**: Choosing an entry on a browse page MUST open Discover with only that filter active.

**Logos**

- **FR-020**: Settings MUST offer **Show channel logos**, off by default. Its description MUST say that logos are downloaded from the servers named in the catalogs, which can see the user's IP address. While it is off, the app MUST NOT request any logo, and cards and details show a neutral placeholder with the channel's initials.
- **FR-020a**: While Show channel logos is on, the app MUST download a logo only for a card or detail view being shown, and only from public `http`/`https` addresses, with the same address-safety rules as stream checks (local and private addresses blocked, redirects checked again), a time limit, and a size limit of 1 MB per image. Only common still-image formats (PNG, JPEG, WebP, GIF, ICO) are accepted; anything else, including SVG, MUST be refused.
- **FR-020b**: Downloaded logos MUST be kept in a local cache of at most 100 MB, removing the least recently shown first, and reused without downloading again for at least 7 days. A logo that fails MUST show the placeholder and MUST NOT be requested again for 24 hours.
- **FR-020c**: Turning Show channel logos off MUST stop all logo downloads at once and MUST delete the cached logos.
- **FR-020d**: Logo requests MUST respect per-server politeness (no more than 2 at a time per server) and MUST NOT log full image addresses, only server names.

**Live updates, performance, and accessibility**

- **FR-021**: During a scan, health changes MUST update visible cards and an open detail view without reloading. The set of shown channels MUST change only when the user changes the search, filters, or sort, or chooses **Update results**. When a scan ends having changed any health, Discover MUST show the notice "Channel health changed — Update results", announced politely; the notice disappears when the results are reloaded.
- **FR-022**: When a source is added, updated, refreshed, turned off, or removed, Discover and the browse pages MUST reflect the change the next time they show results.
- **FR-023**: The grid MUST stay smooth with at least 50,000 channels, and results MUST arrive in pages as the user scrolls rather than all at once (constitution Principle V: large collections are paginated).
- **FR-024**: Everything in Discover, the detail view, and the browse pages MUST be usable with the keyboard alone: the search box is reachable by a shortcut (Ctrl+F), arrow keys move between cards, Enter or Space opens a card, and Escape closes the detail view. Cards, filters, chips, and the sort control MUST have accessible names; result counts MUST be announced politely after typing pauses, not on every keystroke.
- **FR-025**: Health MUST never be conveyed by color alone, and wording MUST never claim a channel is guaranteed to work.

### Key Entities *(include if feature involves data)*

- **Channel listing**: one entry per distinct stream across turned-on sources. It shows one representative name, logo, country, languages, genres, and quality, and links to every source that lists the stream. Health belongs to the stream, so all copies share it.
- **Discovery query**: the search text, the chosen values for each filter, the health choice, and the sort. It lives for the session only.
- **Filter value**: a country, language, genre, source, or "Unknown", with the number of channels that would match if chosen.
- **Browse entry**: a country, language, or genre with its number of Working and Unstable channels.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a usability check, a user finds a named, Working channel in a 10,000-channel library using search, filters, or both, in under 30 seconds.
- **SC-002**: With 50,000 channels stored, Discover shows its first cards within 1 second of opening, and the cards update within 300 milliseconds after the user stops typing or changes a filter; the counts beside filter values follow within a further 300 milliseconds.
- **SC-003**: Scrolling a 50,000-channel result grid from top to bottom never freezes the window for more than 100 milliseconds at a time.
- **SC-004**: For a fixture catalog with known metadata, 100% of search and filter combinations in the test set return exactly the expected channels and counts, and every sort returns the expected order.
- **SC-005**: Every control in Discover, the detail view, and the browse pages can be reached and used with the keyboard alone and is announced with a meaningful name by a screen reader.
- **SC-006**: A stream listed in several sources appears exactly once in Discover, and 0 channels of turned-off sources appear.
- **SC-007**: Not working and Not checked yet channels never appear under the default Health filter.
- **SC-008**: With Show channel logos off (the default), browsing Discover, the details, and the browse pages makes 0 network requests.
- **SC-009**: With Show channel logos on, no logo larger than 1 MB, in a refused format, or at a local or private address is ever shown, and the logo cache never exceeds 100 MB.

## Assumptions

- **Health default:** the Discover default is Working & unstable, matching the per-source list from Phase 3, rather than Working only. Product spec §6.6 says "healthy by default"; Unstable channels are still validated and labelled with their reason.
- **No playback yet:** Discover helps the user find channels; Play and Add to playlist arrive with playback (Phase 5) and playlists (Phase 6). The detail view shows neither action yet.
- **Representative values:** when one stream appears in several sources with different names or metadata, the listing uses the values from the source that was added first; the detail view lists every source.
- **Aliases and stream format:** product spec §6.6 mentions optional aliases and a stream-format filter. Catalogs give no aliases, and format is not known before a channel is checked, so neither is part of this phase.
- **Country, language, and genre values:** the normalized values stored by catalog import (Phase 2) are used as they are; this phase adds no new metadata sources. Genres are the fixed set from Phase 2 (News, Sports, Movies, Entertainment, Kids, Music, Documentary, General, Other).
- **Session memory:** the Discover query is kept until the app closes; it is not saved between launches.
- **Search behaviour:** every word typed must appear somewhere in the channel's searchable text, in any order, including inside longer words; there is no fuzzy or misspelling-tolerant search in this phase.
- **Reliability:** "share of successful recent checks" uses the check history already kept by Phase 3 (up to the last 20 checks per channel).
- **Browse pages (Q1 = A):** Countries, Languages, and Genres are index pages into Discover. Home keeps its placeholder until it has meaningful content ("Continue watching", Recently Played, playlists) in Phases 5–6.
- **Logos (Q2 = C):** logos are opt-in (Show channel logos, off by default), because downloading them reveals the user's IP address to third-party image servers. This fulfils the Phase 2 note that logos stay hidden until safe image loading exists; product spec §13 Phase 7 "Logo caching" is brought forward in this limited form. Turning logos on is the user's consent to those requests (constitution Principle II).
- **Tests:** all automated tests use local fixtures, never live third-party catalogs, streams, or images (constitution Principle IV).
- **Product spec reference:** this feature follows docs/StreamShelf_Product_Specification.md §§4.3, 5, 6.6, 7.1–7.3, 11 and §13 Phase 4, and constitution Principles III, V, and VII.

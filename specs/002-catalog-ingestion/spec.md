# Feature Specification: Catalog Ingestion

**Feature Branch**: `002-catalog-ingestion`

**Created**: 2026-12-03

**Status**: Draft

**Input**: User description: "Phase 2 — Catalog ingestion" (docs/StreamShelf_Product_Specification.md §13 Phase 2: one approved M3U source adapter; parse and normalize channels; sanitize names; store channel metadata; deduplicate entries. Acceptance: a fixture catalog imports correctly, with malformed entries safely skipped and reported.)

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Import a playlist file as a source (Priority: P1)

A user has an M3U/M3U8 playlist file of free TV channels on their computer. In Settings → Sources they choose **Add playlist file…**, pick the file in the standard Windows file picker, and optionally adjust the source name. The app reads the file, imports the valid channels, and shows a short report: how many channels were imported, how many entries were skipped and why, and how many duplicates were combined. The new source then appears in the source list with its channel count and import time. Nothing is downloaded or played; every imported channel is marked "Not checked yet".

**Why this priority**: It is the phase's acceptance criterion and the first point where the app holds real channel data. Every later phase (validation, browsing, playback, playlists) depends on it.

**Independent Test**: Import the provided fixture playlist file and compare the report and the stored channels with the fixture's documented expected results.

**Acceptance Scenarios**:

1. **Given** no sources exist, **When** the user imports the fixture file, **Then** the report shows the expected numbers of imported, skipped (by reason), and combined duplicate entries, and the source appears in the list with the matching channel count.
2. **Given** a file containing some malformed entries, **When** it is imported, **Then** the valid entries are imported, each malformed entry is skipped, and the report lists each skipped entry's line number and reason.
3. **Given** a file that is not a playlist, is empty, or exceeds the size or entry limits, **When** the user imports it, **Then** the import is rejected with a clear message and no source or channel is created.
4. **Given** the user cancels the file picker, **When** it closes, **Then** nothing changes and no message is shown.
5. **Given** an import has finished, **When** the user looks at any imported channel, **Then** its health is shown as "Not checked yet" and no play action is offered.

---

### User Story 2 - See clean, organized channel data (Priority: P2)

After importing, the user opens a source and sees its channels with tidy names. Quality labels such as "HD" or "1080p" appear as small badges instead of cluttering the name. Country, languages, and genres are shown in a consistent form. The name exactly as the file supplied it is still available in the channel's details.

**Why this priority**: Catalog names are noisy. Clean, consistent metadata is what makes later browsing, search, and filtering useful, and this view lets the user and reviewers confirm the import is correct.

**Independent Test**: Import the fixture file, open its source, and check every fixture channel's displayed name, badges, country, languages, and genres against the fixture's expected values.

**Acceptance Scenarios**:

1. **Given** an entry named `  US| CNN HD  [Geo-blocked]`, with country US in its metadata, **When** it is imported, **Then** it is shown as "CNN" with an "HD" quality badge and a "Geo-blocked" note, and its original name is kept unchanged.
2. **Given** an entry whose cleaned name would be empty (for example `HD`), **When** it is imported, **Then** the original name is shown instead.
3. **Given** entries with country `us`, languages `English;spa`, and group `News;Sports`, **When** imported, **Then** they show country United States (US), languages English and Spanish, and genres News and Sports.
4. **Given** an entry whose group title is not a recognized genre, **When** imported, **Then** its genre is "Other" and the original group title is kept.
5. **Given** a source with tens of thousands of channels, **When** the user opens its channel list, **Then** the list appears promptly and scrolls smoothly.

---

### User Story 3 - Keep sources up to date and under control (Priority: P3)

When the user gets a newer version of a playlist file, they choose **Update from file…** on the existing source. The catalog updates in place: new channels are added, changed ones are updated, and channels no longer in the file are removed. Channels that didn't change keep their identity, so nothing that refers to them breaks. The user can also turn a source off without deleting it, or remove it entirely after a confirmation.

**Why this priority**: Catalogs change often. Without stable updates, re-importing would create duplicates and break references from playlists in later phases. It builds on Stories 1 and 2.

**Independent Test**: Import the fixture, then update from a modified copy and check the added, updated, removed, and unchanged counts and that unchanged channels keep their identity. Turn the source off and on, then remove it.

**Acceptance Scenarios**:

1. **Given** an imported source, **When** the user updates it from the identical file, **Then** the report shows 0 added, 0 updated, 0 removed, and every channel keeps its identity.
2. **Given** an imported source, **When** the user updates it from a file with 2 entries added, 1 renamed, and 1 deleted, **Then** the report shows 2 added, 1 updated, 1 removed, and the other channels are unchanged.
3. **Given** a channel that is referenced by a playlist entry, **When** an update or source removal takes that channel out of the catalog, **Then** the playlist entry is kept, as an unresolved item.
4. **Given** an enabled source, **When** the user turns it off, **Then** its channels are excluded from channel lists and channel counts but stay stored, and turning it back on restores them without re-importing.
5. **Given** a source, **When** the user chooses Remove and confirms, **Then** the source and its channels are deleted. **When** the user cancels instead, **Then** nothing changes.
6. **Given** an update file that is rejected (too large, not a playlist), **When** the update is attempted, **Then** the source and its channels are left exactly as before.

---

### Edge Cases

- A file starts with a byte-order mark, uses Windows or Unix line endings, or mixes both. It imports the same either way.
- A file lacks the `#EXTM3U` header but contains URL lines. It is accepted as a plain playlist, and each name falls back to the stream's host name.
- An info line (`#EXTINF`) is followed by blank lines or comments before its URL. The entry is still paired with its URL.
- An info line has no URL before the next info line or the end of the file. It is skipped with the reason "missing stream URL".
- A URL line has no preceding info line. It is imported as a plain entry, named after the host.
- A URL has a scheme other than http/https (`rtmp:`, `file:`, `javascript:`, a Windows path), contains embedded credentials (`user:pass@host`), or is malformed. It is skipped with a specific reason.
- An attribute value contains quotes, commas, or `=` inside quotes. Quoted values are read correctly, and a comma inside a quoted attribute does not end the attribute list.
- The text contains control characters, invisible formatting characters, or invalid byte sequences. Control and invisible characters are removed. Invalid bytes are replaced with a placeholder character, and the entry is still imported.
- A logo value is not an http/https URL. The logo is dropped and the channel is still imported.
- A country code is unknown (`XX`, `UK`, `int`). The common alias `UK` maps to GB. Other unknown codes are dropped, and the channel has no country.
- Player directives (`#EXTVLCOPT`, `#KODIPROP`, `#EXTGRP` and similar) appear in the file. They are never acted on. `#EXTGRP` is read as a group title, and the others are ignored.
- The same stream URL appears twice in one file, differing only in letter case of the host or a trailing `#fragment`. It is combined into one channel.
- The same stream URL appears in two different sources. Each source keeps its own channel for attribution, and the two are recognized as the same stream.
- Two different streams share the same cleaned name. They stay two separate channels.
- The user imports a second file with the same name as an existing source. A new, separate source is created, with a distinct default name such as "news (2)".
- The data store becomes unavailable or full mid-import. The import fails as a whole, and the catalog is unchanged.
- The user navigates elsewhere during a long import. The import finishes in the background, and the report is still available in the Sources section.

## Requirements *(mandatory)*

### Functional Requirements

#### Import

- **FR-001**: Users MUST be able to add a source by choosing a local `.m3u` or `.m3u8` file in the standard system file picker. The app MUST NOT gain any other file access as a result.
- **FR-002**: The import MUST accept extended playlists (`#EXTM3U` header with `#EXTINF` info lines carrying the attributes `tvg-id`, `tvg-name`, `tvg-logo`, `tvg-country`, `tvg-language`, `group-title` and a display title) and plain playlists (URL lines only).
- **FR-003**: The import MUST reject, as a whole and with a clear message, a file that:
  - is larger than 20 MB
  - contains more than 50,000 entries
  - contains no valid entries
  - is clearly not a text playlist, such as binary content

  A rejected import MUST NOT create or change any source or channel.
- **FR-004**: The import MUST skip individual malformed entries and keep importing the rest. Each skip MUST be recorded with its line number and one of these reasons:
  - missing stream URL
  - unsupported URL scheme
  - invalid URL
  - URL contains credentials
  - field too long (a URL over 2,048 characters, or a name or attribute over 512 characters)
- **FR-005**: Only `http` and `https` stream URLs MUST be accepted. Directives and comments in the file MUST never be executed or acted on, apart from reading the documented metadata.
- **FR-006**: An import or update MUST be all-or-nothing: either every change is stored, or, after any failure, the catalog is left exactly as it was.
- **FR-007**: After every import or update, the user MUST see a report with these counts:
  - channels added, updated, unchanged and removed
  - duplicates combined
  - entries skipped, by reason

  The report MUST also list up to the first 200 skipped entries with line number and reason. The most recent report for each source MUST stay viewable until the next update.
- **FR-008**: Importing MUST NOT make any network request. It MUST NOT download logos, fetch streams, or follow URLs.
- **FR-009**: Every imported channel MUST start with health "unknown", shown as "Not checked yet". No channel may be presented as playable in this phase.
- **FR-010**: The app MUST remain responsive (navigation and scrolling keep working) while an import runs.

#### Normalization

- **FR-011**: Channel display names MUST come from a deterministic cleaning process, where the same input always gives the same output:
  1. Normalize Unicode, and remove control and invisible formatting characters.
  2. Trim, and collapse repeated whitespace.
  3. Remove known playlist artifacts: leading country or prefix tags such as `US|`, `|US|`, `US:`, `[US]` when they match the entry's country; and decorative separators.
  4. Move quality labels (SD, HD, FHD, UHD, 4K, 480p, 576p, 720p, 1080p, 2160p) into a quality badge.
  5. Move availability notes in brackets (for example `[Geo-blocked]`, `[Not 24/7]`) into notes.
  6. Remove a country or language label only when the entry's metadata already states that country or language.
  7. Otherwise preserve brand names, regional identifiers, and language distinctions (for example "BBC One Scotland", "TV5Monde Asie").
  8. Fall back to the trimmed original name if the result is empty or consists only of punctuation or digits.
- **FR-012**: Each channel MUST keep its original name exactly as supplied, apart from removing invalid bytes, for traceability.
- **FR-013**: A country MUST be stored as an ISO 3166-1 alpha-2 code with its English display name. Codes MUST be case-insensitive, the alias "UK" MUST map to GB, and unknown codes MUST be dropped. When several countries are given, the first valid one MUST be used.
- **FR-014**: Languages MUST be normalized to ISO 639 codes, accepting two-letter codes, three-letter codes, or English language names. A channel MAY have several languages. Unrecognized values MUST be dropped.
- **FR-015**: Genres MUST be mapped from the group title (and `#EXTGRP`) into this fixed set: News, Sports, Movies, Entertainment, Kids, Music, Documentary, General, Other. A channel MAY have several genres, and unrecognized groups MUST map to Other. The original group title MUST be kept.
- **FR-016**: A logo URL MUST be kept only if it is a valid http/https URL. The EPG identifier MUST be kept as given, within the length limit.

#### Identity and duplicates

- **FR-017**: Each channel MUST have a stable identity derived from its source and its normalized stream URL. Normalization follows the WHATWG URL standard: it lowercases the scheme and host, removes default ports, normalizes the path and percent-encoding, and drops the fragment. The stored stream URL stays exactly as given; only the identity uses the normalized form. Re-importing the same entry MUST give the same identity.
- **FR-018**: Entries in one source with the same normalized stream URL MUST be combined into one channel:
  - The first entry's name, logo, and country are kept.
  - Languages and genres are merged.
  - The combination is counted in the report.
- **FR-019**: Channels in different sources with the same normalized stream URL MUST be stored separately, keeping each source's attribution, and MUST be recognizable as the same stream.
- **FR-020**: Channels MUST NOT be combined because their names match. Only the stream identity determines duplicates.

#### Source management

- **FR-021**: The Sources section in Settings MUST list every source with:
  - its name
  - its file name
  - its format
  - its channel count
  - its last import time
  - an on/off control
  - **Update from file…**, **View channels**, and **Remove** actions

  When no sources exist, it MUST show an empty state that explains how to add one.
- **FR-022**: Users MUST be able to set a source's display name when adding it (default: the file name without extension, made unique) and rename it later. Names MUST be 1–80 characters after trimming.
- **FR-023**: **Update from file…** MUST apply the new file to that source:
  - Add new channels.
  - Update changed metadata, refreshing the last-updated time only when something changed.
  - Leave unchanged channels untouched.
  - Remove channels no longer present.

  First-seen times and existing health information MUST be preserved for channels that remain.
- **FR-024**: Turning a source off MUST hide its channels from channel lists and counts, and exclude them from future checks, without deleting them. Turning it on MUST restore them.
- **FR-025**: Removing a source MUST require confirmation, and then delete the source and its channels.
- **FR-026**: Playlist entries MUST survive the removal of their channel, whether by update or by source removal, and remain as unresolved items.
- **FR-027**: Each source MUST record:
  - its display name
  - the original file name only, never the full folder path
  - its format (user-imported playlist)
  - when it was added and last imported

  Every channel MUST record its source.

#### Channel list

- **FR-028**: **View channels** MUST show the source's channels, sorted by cleaned name, with:
  - the cleaned name
  - quality badge and notes
  - country
  - languages
  - genres
  - health "Not checked yet"

  Selecting a channel MUST show its original name, group title, EPG identifier, and stream host. The full stream URL MUST NOT be displayed.
- **FR-029**: The channel list MUST stay smooth with 50,000 channels, loading results in pages rather than all at once.

#### Safety and accessibility

- **FR-030**: Logs MUST record import counts and skip reasons, but never:
  - full stream or logo URLs (query strings and credentials MUST be redacted)
  - file contents
  - the user's folder paths
- **FR-031**: All new controls MUST be fully keyboard operable and labelled for screen readers, and the import result MUST be announced to assistive technology. They MUST follow the Phase 1 theme and contrast rules.

### Key Entities

- **Source**: a catalog the app reads channels from. In this phase it is always a user-imported playlist file. It has an identity, display name, original file name, format, enabled flag, attribution, added and last-imported times, and the latest import report.
- **Channel**: one stream entry from a source. It has a stable identity, cleaned name, original name, stream URL, optional logo, country, languages, genres, original group title, EPG identifier, quality badge, notes, health status ("unknown" in this phase), first-seen and last-updated times, and its source.
- **Stream identity**: the normalized stream URL shared by channels from different sources that point to the same stream.
- **Import report**: the outcome of one import or update. It holds the added, updated, unchanged, removed, and combined counts, the skipped counts per reason, and up to 200 skipped-entry details (line number and reason).
- **Playlist entry** (existing): a reference to a channel that survives that channel's removal as an unresolved item.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Importing the reference fixture file, which covers every supported attribute and every skip reason, gives exactly the documented expected channels. 100% of malformed entries are skipped and reported with the correct line number and reason, and no valid entry is lost.
- **SC-002**: A playlist with 10,000 entries imports in under 5 seconds on a typical Windows PC. During the import, navigating between sections still responds within half a second.
- **SC-003**: Updating a source from an identical file reports 0 added, 0 updated, and 0 removed, and 100% of channel identities are unchanged.
- **SC-004**: For a documented reference set of at least 50 real-world-style channel names, 100% of cleaned names match the expected results. No channel ever shows an empty name.
- **SC-005**: After any rejected or failed import or update, the stored catalog is unchanged, so a comparison before and after shows no difference.
- **SC-006**: After importing the fixture, no full stream URL, query string, credential, or user folder path appears in the application log.
- **SC-007**: After removing a source whose channels are in playlists, the number of playlist entries is unchanged.
- **SC-008**: A source's channel list with 50,000 channels opens in under 1 second and scrolls without visible stutter.

## Assumptions

- **Scope:** this phase imports local files only. Downloading catalogs from the internet arrives with the scan lifecycle in Phase 3, which reuses the same playlist reader. No default catalog ships in this phase. Which public catalogs ship enabled by default (product spec §15.1) is decided before Phase 3.
- **JSON catalogs:** JSON catalog feeds (product spec §6.1) are out of scope. The source format already allows them for a later phase.
- **Re-reading files:** the app does not remember folder paths or re-read files on its own. Each update is an explicit user choice through the file picker, which keeps file access minimal.
- **Encoding:** playlist files are expected to be UTF-8, with or without a byte-order mark. Other encodings are read as UTF-8 with invalid bytes replaced.
- **Size limits:** 20 MB per file, 50,000 entries, 2,048-character URLs, and 512-character names and attributes. These cover large public catalogs (tens of thousands of entries) with headroom.
- **Health, browsing and playback:** health checks, browsing across sources (Discover, Countries, Languages, Genres), search, and playback are out of scope. The per-source channel list exists so the user and reviewers can verify the import.
- **Genre set:** the fixed genre set comes from the product spec §5.
- **Existing schema:** the existing data store tables for sources, channels, languages, genres, and playlist entries are reused. New fields such as quality badge, notes, last import report, and stream identity are added through a data store migration that preserves existing data.
- **Product spec reference:** this feature follows docs/StreamShelf_Product_Specification.md §§6.1–6.3, §10, §12 and §13 Phase 2, and constitution Principles I–IV.

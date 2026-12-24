# Free TV Stream Browser — Product & Technical Specification

> Working name: **StreamShelf**  
> Target platform: Windows desktop  
> Framework: **Tauri 2**  
> Status: Product brief for implementation with Claude Code

## 1. Product summary

Build a Windows desktop application that discovers, checks, organizes, searches, and plays **legally accessible free-to-watch live TV streams**.

The experience should feel like a polished streaming service: a Netflix-inspired dark interface, prominent artwork, clear categories, fast search, and personal playlists. The app should favor reliability over quantity: streams that fail validation should not appear as playable channels.

The application should not attempt to index literally every page on the internet. Instead, it should discover streams from configurable, reputable public catalogs and user-provided sources, then normalize and validate the results. This is more achievable, maintainable, and safer than indiscriminate web scraping.

## 2. Goals

- Discover free, publicly accessible TV streams from supported catalogs.
- Organize channels by language, genre, country, and other useful metadata.
- Validate streams and prioritize channels that work reliably.
- Recheck sources when the application starts, without making startup unusably slow.
- Provide search, filtering, and browsing.
- Let users create multiple named playlists of favorite channels.
- Import and export playlists in a documented portable format.
- Present a polished, Netflix-inspired desktop interface.
- Run on Windows through Tauri.

## 3. Non-goals and important boundaries

- Do not bypass DRM, authentication, subscriptions, paywalls, or geographic restrictions.
- Do not extract streams from services in ways that violate their terms or access controls.
- Do not redistribute stream content. The app stores and opens stream URLs; users are responsible for ensuring they are entitled to access them.
- Do not promise that every stream on the internet can be found. Discovery is limited to configured catalogs and sources.
- Do not treat a URL as valid merely because it responds to an HTTP request. A stream must pass media-aware checks where possible.

Prefer official broadcaster feeds, public-domain channels, openly licensed streams, and catalogs whose licensing and usage terms permit indexing. Keep source attribution and source URLs in the channel record.

## 4. Core user journeys

### 4.1 First launch

1. Show a short welcome screen explaining that the app checks supported public catalogs.
2. Load bundled default source definitions.
3. Run an initial discovery and validation scan.
4. Show scan progress and allow the user to browse already-validated results as they become available.
5. Open the home screen with featured categories and a search field.

### 4.2 Returning launch

1. Load the last known channel database immediately.
2. Display cached working channels without waiting for a full scan.
3. Start a background refresh of catalogs and stream health.
4. Update channel status as checks complete.
5. Keep playlists intact even if a channel is temporarily unavailable; mark it unavailable and offer alternatives rather than deleting it.

### 4.3 Browse and play

1. Browse categories or search for a channel.
2. Open a channel detail view showing name, country, language, genre, source, and current availability.
3. Select Play.
4. Launch the stream in the built-in player if supported, otherwise show a clear unsupported-format message.
5. Add the channel to one or more named playlists.

### 4.4 Manage playlists

- Create, rename, and delete playlists.
- Add or remove channels.
- Reorder channels.
- Keep playlist order stable across scans.
- Export one playlist or all playlists.
- Import a previously exported file, with duplicate detection and a preview before applying changes.

## 5. Information architecture

Recommended primary navigation:

- **Home** — recently added, reliable channels, popular categories.
- **Discover** — all validated channels and filters.
- **Countries** — channels grouped by country.
- **Languages** — channels grouped by language.
- **Genres** — news, sports, movies, entertainment, kids, music, documentary, general, and other.
- **My Playlists** — user-created collections.
- **Recently Played** — local playback history, optionally disabled.
- **Settings** — scan behavior, sources, player, privacy, and appearance.

## 6. Functional requirements

### 6.1 Discovery sources

Create a source-provider abstraction so catalogs can be added or removed without rewriting the scanner.

Each provider should define:
- A stable provider ID and display name.
- Catalog URL or local source location.
- Format/parser type (for example, M3U, JSON, or a provider-specific adapter).
- Refresh policy and optional cache headers.
- Attribution and terms/license URL.
- Whether the provider is enabled.

Initial implementation should support:
- M3U/M3U8 playlist files from approved public catalogs.
- JSON catalog feeds.
- User-imported M3U/M3U8 files.

Do not build a general-purpose crawler that follows arbitrary links across the web. Use known catalog endpoints and explicit source configuration. Add new providers through reviewed adapters.

> **Phase 3 refinement (specs/003-stream-validation-scan):** catalogs are added by the user, as a playlist file or as an M3U web address ("User-provided" attribution). No default catalog ships yet (see §15.1). Web catalogs are refreshed with conditional requests when older than the cache TTL, and only their host and path are shown.

### 6.2 Metadata normalization

Normalize each discovered entry into a common channel model.

Suggested fields:

| Field | Purpose |
|---|---|
| `id` | Stable internal identifier |
| `name` | Clean display name |
| `original_name` | Name as supplied by source |
| `stream_url` | Playback URL |
| `logo_url` | Optional channel logo |
| `country_code` | ISO 3166-1 alpha-2 where known |
| `country_name` | Display country |
| `languages` | Zero or more normalized language codes/names |
| `genres` | Zero or more normalized genre labels |
| `group_title` | Original catalog grouping |
| `source_id` | Provider that supplied the entry |
| `source_url` | Catalog/source attribution |
| `epg_id` | Optional TV guide identifier |
| `last_checked_at` | Last health-check timestamp |
| `health_status` | Unknown, checking, healthy, degraded, unavailable |
| `last_error` | Safe, user-readable failure reason |
| `created_at` | First-seen timestamp |
| `updated_at` | Last metadata update |

Use a stable ID derived from a normalized stream URL plus provider identity, while accounting for URL changes and duplicate channels. Do not expose secrets or tokens in logs.

### 6.3 Channel name sanitization

Channel names from public catalogs may contain inconsistent prefixes, suffixes, quality labels, country codes, and noisy punctuation.

Implement a deterministic name-cleaning pipeline:
1. Trim whitespace and normalize Unicode.
2. Remove known playlist artifacts and redundant separators.
3. Normalize common quality labels into optional badges/metadata rather than leaving them in the title.
4. Remove duplicated country/language labels only when the metadata already represents them.
5. Preserve meaningful brand names, regional identifiers, and language distinctions.
6. Fall back to the original name if cleaning would produce an empty or ambiguous result.

Keep `original_name` for debugging and source traceability. Never silently merge two channels solely because their cleaned names match.

### 6.4 Stream validation and reliability

A stream should only be presented as **Playable** after it passes a validation policy.

Validation stages:
1. **URL validation** — supported scheme, valid host, no malformed URL.
2. **Reachability** — DNS and connection checks with strict timeouts.
3. **HTTP response** — status code, redirects, content type, and response headers.
4. **Media probe** — inspect HLS/DASH or container metadata where feasible.
5. **Playback smoke test** — attempt a short bounded read or player probe without downloading the full stream.
6. **Optional playback feedback** — record whether playback starts and whether it fails shortly afterward.

Suggested health states:
- `unknown` — not checked yet.
- `checking` — validation in progress.
- `healthy` — passed recent validation.
- `degraded` — reachable but intermittent, slow, or partially unsupported.
- `unavailable` — failed validation.

Reliability rules:
- Use configurable timeouts and retry limits.
- Apply exponential backoff to repeated failures.
- Avoid hammering the same host; enforce per-host concurrency limits and request spacing.
- Cache results with a timestamp and configurable time-to-live.
- Recheck failed streams less frequently than healthy or newly discovered streams.
- Do not permanently delete failed channels. Keep them out of default playable views and allow an optional “Show unavailable” filter.
- Distinguish temporary network failure from a confirmed dead stream.
- Treat HTTP 200 as insufficient proof of a playable video stream.
- Do not claim a stream is guaranteed to work; show “Last checked” and a health indicator.

> **Phase 3 refinement:** the health states are shown to users as **Working** (`healthy`), **Unstable** (`degraded`: slow to respond or recently unreachable), **Not working** (`unavailable`, with a reason and “May be temporary” for temporary failures) and **Not checked yet** (`unknown`); `checking` is shown only while a check runs and is never stored. Each label has an icon, so meaning never depends on colour. Stages 1–4 plus a bounded media read are implemented; playback feedback (stage 6) waits for Phase 5.

### 6.5 Startup scan strategy

A full internet-wide scan is neither practical nor appropriate. Use a staged background refresh:

1. Load the local database immediately.
2. Show cached healthy channels.
3. Refresh source catalogs in the background.
4. Validate new and stale channels first.
5. Revalidate previously healthy channels according to their TTL.
6. Recheck unavailable channels on a slower schedule.
7. Update the UI incrementally.

Provide settings for:
- Scan on startup (default: on).
- Scan interval / cache TTL.
- Maximum concurrent checks.
- Network timeout.
- Pause scan. *(Phase 3: replaced by **Stop**, which ends the scan within 5 seconds and keeps its results; the next scan checks only what is still due, so a separate pause is not needed.)*
- Manual “Refresh now”. *(Phase 3: **Check now** for channels; **Refresh now** per web catalog.)*

The scan must be cancellable and should not block browsing or playback. On metered or limited connections, users should be able to disable automatic scanning.

### 6.6 Search and filtering

Search should match:
- Clean channel name.
- Original channel name.
- Country.
- Language.
- Genre.
- Optional aliases. *(Phase 4: not stored yet, so not searched.)*

*(Phase 4: search ignores case and accents and treats input as plain text, up to 200 characters. Every typed word must appear somewhere in those fields, in any order, and may be part of a longer word: "24 france" finds "France 24", "news" finds "Euronews". There is no typo tolerance.)*

Filters:
- Country.
- Language.
- Genre.
- Health status (healthy by default). *(Phase 4: the default is **Working & unstable**; All, Not working and Not checked yet are the other choices, and Discover shows how many channels the health filter hides.)*
- Source/provider.
- Stream format, if known. *(Phase 4: not offered; the quality label is shown on cards instead.)*

*(Phase 4: several values may be chosen in Country, Language, Genre and Source; a channel matches a filter when it has any chosen value and must match every active filter. Each value shows its count given the search and the other filters, with "Unknown" for channels lacking it. A stream listed by several turned-on sources appears once.)*

Support sorting by name, country, recently added, and reliability. Search should be fast against the local database and update as results arrive.

*(Phase 4: Name A–Z ignoring accents is the default; Country puts Unknown last; Reliability orders Working, Unstable, Not checked yet, Not working, then by recent success. When a scan changes health while Discover is open, the results stay put and a notice offers **Update results**.)*

### 6.7 Playlists

Users can create multiple named playlists.

Playlist features:
- Create, rename, delete.
- Add/remove channels.
- Reorder channels with drag-and-drop.
- Add a channel to multiple playlists.
- Preserve references to channels across scans.
- Indicate when a playlist channel is currently unavailable.
- Optional playlist description and creation/update timestamps.

Deleting a playlist must not delete channel records. If a channel disappears from all sources, preserve its playlist entry as an unresolved item so the user can repair or remove it.

### 6.8 Import/export

Define a versioned JSON format for complete-fidelity backup and restore. Optionally support M3U export for compatibility with other players.

Suggested JSON shape:

```json
{
  "format": "streamshelf-playlists",
  "version": 1,
  "exportedAt": "2026-01-01T12:00:00Z",
  "playlists": [
    {
      "id": "playlist-id",
      "name": "My News",
      "description": "",
      "channels": [
        {
          "channelId": "channel-id",
          "name": "Example News",
          "streamUrl": "https://example.org/live.m3u8",
          "logoUrl": null,
          "countryCode": "GB",
          "languages": ["en"],
          "genres": ["News"],
          "sourceName": "Example public catalog"
        }
      ]
    }
  ]
}
```

Import behavior:
- Validate file size, schema version, URLs, and required fields.
- Show a preview with playlist names and channel counts.
- Detect duplicates by stable ID and normalized URL.
- Offer merge or create-new behavior.
- Never fetch or play imported URLs automatically.
- Do not execute content from imported files.
- Warn that imported stream URLs may be unsafe, unavailable, or unauthorized.

Export behavior:
- Use a native save-file dialog.
- Export only the selected playlist or all playlists.
- Do not include scan logs or private application settings unless explicitly requested.

### 6.9 Playback

Use a player strategy compatible with Tauri and Windows.

- Evaluate an HTML5 video player for HLS support and a maintained HLS playback library where required.
- Confirm codec/container support on target Windows versions.
- Consider an external-player fallback for formats the embedded player cannot handle.
- Clearly report unsupported formats and playback errors.
- Do not attempt DRM circumvention.
- Keep playback separate from scanning so a scan cannot interrupt a playing channel.

*(Built in specs/005-channel-playback with HLS and MP4/WebM, and extended in
specs/010-mpegts-playback to live MPEG-TS over HTTP and internet radio (MP3, AAC), repackaged
on the fly through the local gateway. Formats the web engine can't decode are named rather than
guessed; there is still no external-player fallback.)*

## 7. User interface and visual direction

### 7.1 Visual language

Use a Netflix-inspired visual direction, not a direct copy of Netflix branding or assets.

- Dark charcoal/near-black background.
- Large cinematic hero area for featured or recently played channels.
- Horizontal content rows for genres, countries, and playlists.
- Poster/card-style channel tiles with logos or generated neutral placeholders.
- Strong typography and clear hierarchy.
- Subtle hover/focus animations.
- Red or warm accent color used sparingly.
- Responsive layout for common desktop window sizes.
- Keyboard navigation and visible focus states.

### 7.2 Main screens

**Home**
- Hero panel with a featured channel or “Continue watching”.
- Rows: Recently Played, Reliable News, Movies, Sports, Music, Kids, and My Playlists.
- Scan status and last-updated indicator.

*(Built in specs/008-home-screen, after 1.0.0 shipped with the Phase 1 placeholder.)*

**Discover**
- Search bar at the top.
- Filter sidebar or collapsible filter panel.
- Grid of channel cards.
- Sort control.
- Empty, loading, and error states.

**Channel detail**
- Logo/artwork.
- Clean channel name.
- Country, language, genres.
- Health status and last checked time.
- Play button.
- Add to playlist action.
- Source attribution.

*(Phase 4: channel detail opens as a side panel over Discover (and over the per-source list), leaving the grid, search, filters and scroll position unchanged; Escape or Close returns focus to the card. It shows the logo or initials, the original name when different, health with recent checks and **Check again**, and every turned-on source listing the stream. Play and Add to playlist arrive with Phases 5 and 6.)*

**Playlist detail**
- Playlist name and description.
- Ordered channel list.
- Availability indicator.
- Play and remove actions.
- Export action.

**Settings**
- Source catalog management.
- Scan settings.
- Playback preferences.
- Import/export.
- Privacy and diagnostics.

### 7.3 Accessibility

- Full keyboard navigation.
- Accessible labels for icon-only controls.
- Sufficient contrast.
- Do not communicate health state using color alone.
- Respect reduced-motion preferences where practical.
- Support Windows display scaling.

## 8. Recommended architecture

Use a clear separation between the Tauri backend and frontend.

### Frontend

Suggested stack:
- React
- TypeScript
- Vite
- Tailwind CSS
- A small accessible component library (choose one and keep it consistent)
- Zustand or another lightweight state store
- TanStack Query only if it adds value for asynchronous state management

Frontend responsibilities:
- Navigation and UI state.
- Search/filter interaction.
- Playlist editing UI.
- Scan progress and channel health display.
- Player surface.
- Calling typed Tauri commands.

### Tauri / Rust backend

Backend responsibilities:
- Source-provider adapters.
- Catalog fetching and parsing.
- URL normalization and deduplication.
- Stream validation and scheduling.
- SQLite persistence.
- Import/export validation.
- Secure file and network operations.
- Structured logging and diagnostics.

Use Tauri commands for request/response operations and events for long-running scan progress and channel-status updates.

### Local persistence

Use SQLite for:
- Channels.
- Sources.
- Playlists.
- Playlist-channel ordering.
- Scan history / health checks.
- Application settings.

Suggested tables:

- `sources`
- `channels`
- `channel_languages`
- `channel_genres`
- `playlists`
- `playlist_channels`
- `health_checks`
- `settings`

Add indexes for channel name, country, health status, source ID, and playlist ordering. Use migrations from the beginning.

### Suggested Rust modules

```text
src-tauri/src/
  main.rs
  lib.rs
  commands/
    channels.rs
    playlists.rs
    scan.rs
    settings.rs
    import_export.rs
  discovery/
    mod.rs
    provider.rs
    m3u.rs
    json_catalog.rs
    normalize.rs
  validation/
    mod.rs
    url.rs
    http.rs
    media_probe.rs
    scheduler.rs
  db/
    mod.rs
    migrations/
    channels.rs
    playlists.rs
  player/
    mod.rs
  models/
    channel.rs
    playlist.rs
    source.rs
  errors.rs
```

### Suggested frontend structure

```text
src/
  app/
    App.tsx
    router.tsx
  components/
    ChannelCard.tsx
    ChannelGrid.tsx
    SearchBar.tsx
    FilterPanel.tsx
    ScanStatus.tsx
    HealthIndicator.tsx
    VideoPlayer.tsx
  features/
    home/
    discover/
    channel/
    playlists/
    settings/
  hooks/
  lib/
    tauri.ts
    formatters.ts
  stores/
  styles/
```

## 9. Tauri command and event contract

Define typed command interfaces early. Suggested commands:

- `get_app_status()`
- `list_channels(filters, sort, page)`
- `get_channel(channel_id)`
- `search_channels(query, filters)`
- `start_scan(options)`
- `cancel_scan()`
- `get_scan_status()`
- `list_sources()`
- `set_source_enabled(source_id, enabled)`
- `create_playlist(name, description)`
- `rename_playlist(playlist_id, name)`
- `delete_playlist(playlist_id)`
- `list_playlists()`
- `get_playlist(playlist_id)`
- `add_channel_to_playlist(playlist_id, channel_id)`
- `remove_channel_from_playlist(playlist_id, channel_id)`
- `reorder_playlist(playlist_id, ordered_channel_ids)`
- `export_playlists(path, playlist_ids)`
- `preview_playlist_import(path)`
- `import_playlists(path, mode)`
- `update_settings(settings)`

Suggested events:
- `scan-started`
- `scan-progress`
- `source-scan-completed`
- `channel-discovered`
- `channel-health-updated`
- `scan-completed`
- `scan-error`

Keep payloads versionable and avoid sending large catalogs in a single event. Prefer paginated queries for channel lists.

## 10. Security, privacy, and robustness

Treat catalog data and imported playlists as untrusted input.

- Restrict Tauri capabilities to the minimum needed.
- Do not enable broad filesystem or shell access.
- Use native file dialogs for import/export.
- Validate URL schemes; normally allow only `http` and `https`.
- Block local/private-network targets where appropriate to reduce SSRF risk, while documenting any legitimate local-stream exception as an explicit user setting.
- Revalidate redirects and DNS results to reduce DNS-rebinding and redirect-to-private-network risks.
- Apply response-size limits and request timeouts.
- Never execute scripts or binaries supplied by a catalog.
- Avoid logging full URLs if they may contain tokens or personal data.
- Store data locally by default; no account or telemetry is required for the MVP.
- If telemetry is ever added, make it opt-in and document exactly what is collected.

## 11. Performance expectations

Initial targets (to be validated on typical Windows PCs):
- App shell appears quickly using cached data.
- Browsing and playlist navigation remain responsive during scans.
- Search over a few thousand local channel records feels immediate.
- Scan concurrency is bounded and configurable.
- Database writes are batched where appropriate.
- Logos are cached with size limits and safe image handling.
- Failed sources do not block other providers.

Do not make unsupported promises about scan completion time; it depends on source count, network conditions, and provider responsiveness.

## 12. Testing strategy

### Unit tests
- M3U parsing, including malformed entries.
- Metadata normalization.
- Channel-name sanitization.
- Stable ID and duplicate detection.
- URL validation and redirect policy.
- Health-state transitions.
- Playlist ordering and import merge rules.
- JSON schema/version validation.

### Integration tests
- SQLite migrations and repository operations.
- Source adapters against local fixture files.
- Validation against controlled local HTTP test servers.
- Import/export round trips.
- Scan cancellation and retry behavior.

### UI tests
- Search and filter combinations.
- Playlist create/edit/reorder/delete.
- Import preview and error states.
- Scan progress display.
- Playback error handling.
- Keyboard navigation.

### Manual Windows checks
- Fresh install and upgrade.
- Windows 10/11 if both are supported.
- High-DPI scaling.
- Firewall/network interruption.
- Sleep/resume during a scan.
- App close while scanning.
- Unsupported media codecs.

## 13. MVP scope and delivery phases

### Phase 1 — Desktop foundation
- Tauri 2 + React + TypeScript + Vite project.
- Dark Netflix-inspired layout.
- SQLite database and migrations.
- Typed frontend/backend command bridge.
- Basic settings screen.

**Acceptance:** App launches on Windows, persists local data, and has working navigation.

### Phase 2 — Catalog ingestion
- One approved M3U source adapter.
- Parse and normalize channels.
- Sanitize names.
- Store channel metadata.
- Deduplicate entries.

**Acceptance:** A fixture catalog imports correctly, with malformed entries safely skipped and reported.

### Phase 3 — Validation and scan lifecycle
- HTTP checks and media-aware probes where feasible.
- Health states and timestamps.
- Background startup scan.
- Manual refresh and cancellation.
- Cached results shown immediately.

**Acceptance:** Unhealthy streams are excluded from the default playable view, and scans do not freeze the UI.

### Phase 4 — Discovery experience
- Search.
- Country, language, genre, and health filters.
- Channel cards and detail view.
- Sorting and pagination/virtualization as needed.

**Acceptance:** Users can find a validated channel using search and filters.

*(Phase 4 decisions, specs/004-discovery-experience: Countries, Languages and Genres become index pages into Discover; Home stays a placeholder until Phases 5–6. Channel logos are opt-in ("Show channel logos", off by default) with safe downloads and a 100 MB cache, bringing a limited form of Phase 7 "Logo caching" forward.)*

### Phase 5 — Playback
- Embedded player for supported formats.
- Playback error reporting.
- Optional external-player fallback.

**Acceptance:** A known-good test stream plays on the target Windows environment, and unsupported formats fail gracefully.

*(Phase 5 decisions, specs/005-channel-playback: the built-in player only, with no external-player fallback: HLS through hls.js and MP4/WebM files with byte ranges, every request going through a local gateway with the same safety rules as checks. DASH, raw MPEG-TS and DRM-protected streams get a clear message instead. Playback never changes a channel's health; only checks do. The player is a full-window view with keyboard control, one automatic reconnect and eight plain failure reasons. Recently Played arrives with this phase: history is keyed by stream (not by channel), so it survives source changes, keeps the latest 200 entries, and is recorded only while Keep playback history is on.)*

### Phase 6 — Playlists and portability
- Multiple named playlists.
- Add/remove/reorder.
- JSON import/export.
- Optional M3U export.
- Import preview and duplicate handling.

**Acceptance:** A playlist can be exported and re-imported without losing its name, order, or channel metadata.

*(Phase 6 decisions, specs/006-playlists-portability: up to 500 playlists of up to 5,000 channels, names unique ignoring case, listed A to Z. A playlist holds streams, not channel rows, so a channel is in it once whichever source lists it, and the order survives scans, source updates and restarts. A channel no turned-on source lists stays in place as "Not in your sources" with the details saved when it was last seen, can still be played from its saved address, and reconnects when a source lists the stream again; channels that failed their last check stay with a warning. Reordering by drag, Alt+arrow keys or a menu, with announcements. Export writes the versioned StreamShelf playlist file (`streamshelf-playlists`, version 1) for one or all playlists, without health, history or settings; M3U export of one playlist is included (export only). Import shows a preview with counts, skip reasons and Merge or Import as new for matching names, applies completely or not at all, and never contacts the imported addresses. Dialogs open from the Rust side, so the webview gets no file-system or dialog permission.)*

*(Follow-up for Phase 7, from specs/006 research.md R2: Recently Played still sends each entry's stream key, which is an address, to the webview. It is never shown, but it should be replaced by an opaque ID like playlist entries use. Done in Phase 7: entries carry an opaque `re_` ID instead.)*

### Phase 7 — Polish and hardening
- More approved source adapters.
- Reliability tuning.
- Logo caching.
- Accessibility and keyboard support.
- Installer/signing/update strategy.
- Diagnostics and documentation.

*(Phase 7 decisions, specs/007-release-hardening: no new source adapters and no catalog enabled by default (§15 item 1). A per-user NSIS installer with no administrator prompt; upgrades keep the data, and uninstall keeps it unless the user ticks "Delete the application data". The first release is unsigned, with the SmartScreen steps and a SHA-256 checksum in the release notes and in Help; signing can be added later without a code change. There is no update check: users run the newer installer. The database is backed up and checked before every schema upgrade (the 3 newest kept), and a damaged database opens a recovery screen (restore the latest backup or start empty, deleting nothing). Settings → About & diagnostics saves a diagnostics report with no addresses, paths or names and opens the log folder; logs rotate at 1 MB and stay within about 5 MB. Scans survive sleep and network changes and end as offline without changing any health. A shortcut set with a help dialog (F1 or ?), Ctrl+1 to Ctrl+9 for the sidebar pages, visible focus, Windows high contrast and text size up to 200%. An offline Help page covers getting started, sources, health labels, playing, playlists, shortcuts, privacy, the legal and usage boundaries (§3), troubleshooting and the version. Source rows show attribution, or "Added by you", and a Terms button when the provider has terms. A server that can't be found or refuses the connection gets "The stream couldn't be reached." Logo caching came earlier, in Phase 4.)*

*(008 decisions, specs/008-home-screen: Home replaces the Phase 1 placeholder, whose "No channel sources loaded yet" and "Channel discovery arrives in a future update" were wrong in 1.0.0. The hero shows Continue watching (the newest Recently Played entry still in a turned-on source) or else Featured (the most reliable Working channel, by Discover's Reliability order; Unstable is never featured), or a note pointing to Discover. A status line gives channel and source counts, the last check, and Check now or Stop. Rows of up to 12 with See all: Recently Played, My Playlists (most recently changed), News, Movies, Sports, Music, Kids (Working and Unstable only) and Recently added (Not working left out); empty rows are hidden, and rows wrap instead of scrolling sideways. Everything is read from local data in one command with no schema change; with 50,000 channels it stays within a Discover page's budget. With no source, or every source turned off, Home says so and links to Settings. Found while building it: byte-range HLS segments were fetched whole (fixed in the gateway), and Recently Played's query scanned every primary channel per entry on large libraries (fixed).)*

*(009 decisions, specs/009-tv-guide: a small TV guide (§15 item 3). Settings → TV guide adds XMLTV guides from a file or a web address, plain or gzip; nothing ships built in or is enabled by default. Web guides follow the catalog rules and refresh with catalogs or on demand, keeping their programmes when a refresh fails. Guides are untrusted input: 100 MB downloaded, 500 MB unpacked, 20,000 channels and 1,000,000 programmes at most, read as a stream with no DTDs or external entities, and only programmes from 6 hours ago to 3 days ahead are kept (schema 7). Channels match by `tvg-id` (ignoring case), or else by a name exactly one guide channel has; the guide added first wins. Matched channels show Now (title, times, progress, description) and Next in their details and the player, and Home's hero shows what is on now; times are local. A playlist whose header names a guide (`url-tvg`, else `x-tvg-url`) offers it on its source row, and nothing is fetched until the user confirms. A guide never hides channels or changes their health, and logs never hold guide addresses or programme titles. Out of scope: a schedule grid, reminders, recording and catch-up.)*

*(010 decisions, specs/010-mpegts-playback: live MPEG-TS over HTTP plays in the built-in player. The first bytes decide (packet sync, never the address or Content-Type); one connection feeds the start and the whole session. The gateway reads the transport stream, chooses a program, and cuts it into a rolling live playlist of five ~2 s segments (at most about 36 MB held), stopping on Close, a channel switch, a 10 s stall or 20 s without the player asking. H.264 video with AAC or MPEG sound plays; H.265, MPEG-2 and MPEG-4 video get a message naming the format; sound the engine can't play (AC-3, E-AC-3, LATM) is left out with a note while the picture plays; scrambled streams are Protected. Internet radio (endless MP3 or ADTS-AAC) plays as sound only through the same path. Checks now read a transport stream until its program table and record why a passing stream can't play (schema 8): such channels read "Working · Can't be played here", are left out of the default filter and Home, and have their own filter choice; health is computed as before. Out of scope: UDP/RTP/multicast, RTMP/RTSP, DASH, DRM, recording and transcoding.)*

## 14. Definition of done

The MVP is ready when:
- It installs and runs on Windows.
- It loads at least one configured, permitted public catalog.
- It stores normalized channels locally.
- It sanitizes names without losing the original value.
- It validates streams and distinguishes healthy, degraded, and unavailable.
- It shows cached data immediately and scans in the background on launch.
- It supports search and country/language/genre filters.
- It plays supported streams and explains playback failures.
- It supports multiple named playlists.
- It imports and exports playlists through a versioned format.
- It remains responsive and can cancel scans.
- It documents source attribution and the legal/usage boundaries.

## 15. Open product decisions

Use sensible defaults for the first implementation, but keep these decisions configurable:

1. **Default catalogs:** Which specific public catalogs are permitted and reliable enough to ship enabled? *(Decided in Phase 7: none ships enabled, and no new source adapters are added. Users add their own catalogs by file or web address; each source shows its attribution, or "Added by you".)*
2. **Player strategy:** Is an embedded player sufficient, or is an external-player fallback required? *(Decided in Phase 5: the built-in player only. No external-player fallback.)*
3. **EPG:** Should electronic program guide data be part of the MVP or a later release? *(Decided in 009, after 1.1.1: a later release, as a small TV guide. Users add their own XMLTV guides by file or web address; none ships built in. Channels show Now and Next; there is no schedule grid, reminders or recording.)*
4. **M3U export:** Include it in the first release or only JSON import/export? *(Decided in Phase 6: included, for one playlist at a time, export only. M3U files are imported as sources, not as playlists.)*
5. **Unavailable channels:** Keep them visible in playlists with a warning (recommended), rather than deleting them. *(Decided in Phase 6: kept. Channels that failed their last check show a "Not working" warning; channels no source lists any more stay as "Not in your sources".)*
6. **Privacy:** Keep all scanning, history, and playlists local by default (recommended). *(Decided in Phase 6: local. Playlists live in the local database and leave the device only in files the user exports.)*

## 16. Claude Code implementation instructions

Work incrementally. Do not attempt to implement the entire product in one pass.

Before coding:
1. Inspect the repository and report its current structure.
2. Confirm the installed Rust, Node, package manager, and Tauri versions.
3. Propose a short implementation plan and identify any platform-specific risks.
4. Create or update `README.md` with setup and development commands.
5. Keep decisions and assumptions documented.

Implementation rules:
- Use Tauri 2 and current stable dependencies compatible with it.
- Prefer small, typed modules over a monolithic file.
- Keep Rust backend logic independent from UI components.
- Add tests alongside each parser, normalizer, validator, and persistence feature.
- Use migrations for database changes.
- Never hardcode a stream as “working” without validation.
- Do not scrape arbitrary websites or bypass access controls.
- Use fixture catalogs and controlled test streams in automated tests.
- Keep secrets and tokenized URLs out of logs.
- Run formatting, linting, type checks, and tests after each phase.
- Update this specification when a deliberate product decision changes.

**First task:** implement Phase 1 only. Once it is working and tested, summarize the files created, commands run, test results, and the recommended next phase. Do not proceed to Phase 2 until the foundation is reviewed.

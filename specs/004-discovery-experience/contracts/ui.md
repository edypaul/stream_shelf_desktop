# Contract: UI (Phase 4)

Extends [003 contracts/ui.md](../../003-stream-validation-scan/contracts/ui.md). Uses the existing
theme tokens; health is always shown with `HealthChip` (label + icon + checked time).

## Discover (`/discover`)

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ Discover                                                                      │
│ [🔍 Search channels, countries, languages…        ] (Ctrl+F)   Sort: [Name ▾] │
│ [Country ▾] [Language ▾] [Genre ▾] [Health: Working & unstable ▾] [Source ▾]  │
│ Spain ✕   News ✕   Clear all                                                  │
│ 1,240 channels · 312 hidden by health filter                                  │
│ ⓘ Channel health changed — [Update results]          (only when stale)        │
│ ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐                       │
│ │  logo  │ │   EN   │ │  logo  │ │   TV   │ │  logo  │   ← virtual grid       │
│ │Euronews│ │ El Tiem│ │ RTVE 24│ │ Telefé │ │ CNN    │                       │
│ │Spain HD│ │ Spain  │ │ Spain  │ │Argentin│ │ US     │                       │
│ │✓Working│ │⚠Unstab.│ │✓Working│ │✓Working│ │✓Working│                       │
│ └────────┘ └────────┘ └────────┘ └────────┘ └────────┘                       │
└──────────────────────────────────────────────────────────────────────────────┘
```

- **Search box**: `type="search"`, label "Search channels", placeholder "Search channels,
  countries, languages…", `maxLength` 200. Results are requested 150 ms after typing stops; filter counts follow the cards. Escape clears
  it. Ctrl+F focuses it while Discover is shown.
- **Filter buttons**: each opens a popover listbox (`role="listbox"`, `aria-multiselectable`) of
  values with counts ("Spain 120"), a filter box when there are more than 12 values, and checkboxes
  semantics (`aria-selected`). Health is single choice: All, Working & unstable (default), Not
  working, Not checked yet — same wording as Phase 3.
- **Sort**: a select labelled "Sort by": Name, Country, Recently added, Reliability.
- **Chips**: one per chosen value, "Remove filter: Spain" as the accessible name. **Clear all**
  resets search and filters (not sort).
- **Counts line**: "1,240 channels" and, when > 0, a button "312 hidden by health filter" that
  switches Health to All.
- **Live region** (polite): "1,240 channels found" after each debounced result; "No channels
  found" when empty.
- **Update notice**: `role="status"` text "Channel health changed" and a button "Update results"
  (FR-021).
- **Empty states**:
  - no sources: "No channels yet" / "Channels come from the sources you add." / link "Go to
    Settings → Sources".
  - no matches: "No channels match "‹text›"" / buttons "Clear search" and "Clear all filters".
  - all matches hidden: "No working channels match" / button "Show all N channels".
- **Loading**: skeleton cards on first load only; later reloads keep old cards dimmed until new
  ones arrive.
- **Error**: inline alert with the safe message and "Try again".

## Channel card

- A `gridcell` containing one button (roving tabindex). Accessible name:
  "‹name›, ‹country or Unknown country›, ‹health label›, checked ‹time›" (plus "HD" when known).
- **Logo area** (square, 112 px): `ChannelLogo` — the logo when Show channel logos is on and the
  channel has one, else initials on a neutral tile (decorative, `aria-hidden`).
- Name: two lines, then ellipsis; full name in `title`; `dir="auto"` so right-to-left names display
  correctly (also on the detail panel title).
- Country line with quality badge; `HealthChip` (compact) under it.
- Focus ring: the existing 2 px white outline; hover/focus lift is `motion-safe:` only.

## Grid keyboard (FR-024)

| Key | Action |
|---|---|
| Tab | Into the grid at the last focused card (or the first); Tab again leaves the grid |
| ← → | Previous / next card (wraps across rows) |
| ↑ ↓ | Same column, previous / next row |
| Home / End | First / last card of the row |
| Ctrl+Home / Ctrl+End | First / last channel |
| Page Up / Page Down | One screen of rows |
| Enter / Space | Open the detail panel |

## Channel detail panel

The Phase 3 side panel (Radix dialog) extracted into `ChannelDetailPanel`, used by Discover and the
per-source page:
- Title: the clean name; logo or placeholder; "Originally: ‹original name›" when different.
- Fields: Country, Languages, Genres, Quality, Catalog group (or "Unknown"/"—").
- Health region (Phase 3): chip, reason, next check, recent checks, **Check again**.
- **Sources** list: "‹source name› · ‹attribution›" with a "User-provided" tag where applicable.
- No Play or Add to playlist (Phases 5–6).
- Missing channel: "This channel is no longer in your sources." and Close.
- Escape or Close returns focus to the opening card.

## Browse pages (`/countries`, `/languages`, `/genres`)

- Heading (Countries / Languages / Genres) and a list of links: "Spain — 120 working channels"
  ("1 working channel" singular; "No working channels" for 0). Sorted by name; Unknown last.
- Choosing one sets Discover's query to only that filter (search empty, health default, sort kept)
  and navigates to `/discover`.
- Empty: "No channels yet" with the same Settings link as Discover.

## Settings → Show channel logos

- A new boolean field in the existing Settings field list (`SETTING_FIELDS`, the "Scanning &
  playback" section, renamed "Scanning, playback & privacy"), label "Show channel logos", off by
  default. **Restore defaults** turns it off, which also deletes downloaded logos.
- Description: "Logos are downloaded from the servers listed in your catalogs. Those servers can
  see your IP address. Turning this off deletes downloaded logos."
- Turning it off removes every logo from the screen at once (cards re-render with placeholders).

## Home

Unchanged placeholder (spec Q1 = A).

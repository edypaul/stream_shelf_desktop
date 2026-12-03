# Contract: UI Routes & Shell (Phase 1)

Hash routing (`#/path`). Navigation order is fixed and matches spec FR-003.

| Order | Label | Route | Phase 1 content |
|---|---|---|---|
| 1 | Home | `#/` | Hero placeholder + status line "No channel sources loaded yet" |
| 2 | Discover | `#/discover` | Empty state |
| 3 | Countries | `#/countries` | Empty state |
| 4 | Languages | `#/languages` | Empty state |
| 5 | Genres | `#/genres` | Empty state |
| 6 | My Playlists | `#/playlists` | Empty state |
| 7 | Recently Played | `#/recent` | Empty state |
| 8 | Settings | `#/settings` | Settings form + About & diagnostics |

Unknown routes redirect to `#/`.

## Shell behavior

- Navigation is a `<nav aria-label="Primary">` list of links; the active link has
  `aria-current="page"` **and** a non-color indicator (bar + bold weight).
- Tab order: skip-to-content link → navigation → main content.
- Arrow Up/Down moves focus between navigation links; Enter/Space activates.
- Main region is `<main id="content" tabindex="-1">` and receives focus after navigation.
- If `getAppStatus().dataStore.state === "error"`, the shell renders the full-window
  **ErrorScreen** (title, plain-language message, data folder path, "Copy path" button)
  instead of the navigation.

## Settings screen

- One control per setting (Switch for booleans, number input with unit label for integers).
- Changes auto-save on commit (toggle, or blur/Enter for numbers); a polite live region
  announces "Saved" or the validation message.
- Out-of-range input shows an inline message linked via `aria-describedby`; value not saved.
- "Scan on startup", "Check freshness", "Maximum concurrent checks", "Network timeout",
  "Keep playback history" are marked "Takes effect in a future update".
- "Restore defaults" opens a confirmation dialog (AlertDialog) before calling `reset_settings`.
- **About & diagnostics** section shows app version, data store status, schema version
  (`schemaVersion` / `supportedSchemaVersion`), and data folder path.

# Contract: UI (Phase 2 additions)

Extends [001 contracts/ui-routes.md](../../001-desktop-foundation/contracts/ui-routes.md).
Navigation order and existing routes are unchanged.

## Routes

| Route | Content | Nav item marked active |
|---|---|---|
| `#/settings` | Existing settings, plus a new **Sources** section placed above "About & diagnostics" | Settings |
| `#/settings/sources/:sourceId` | Channel list for one source (FR-028). An unknown ID shows "Source not found" with a link back | Settings |

Other pages (Home, Discover, Countries, Languages, Genres) keep their Phase 1 empty states.
Browsing across sources is Phase 4.

## Sources section (Settings)

- **Heading**: "Sources", followed by a short explanation: "Add M3U playlist files of free,
  legally available channels. Channels are not checked or played yet."
- **Add playlist file…**: a primary button that opens the **Add source** dialog.
  - The dialog has an optional "Name" text field (max 80 characters) with the hint "Leave empty to
    use the file name".
  - **Choose file…** calls `add_source_from_file`. **Cancel** closes the dialog.
  - While the import runs, the buttons are disabled and a spinner shows with the text
    "Importing…". The import continues if the dialog is closed or the user leaves the page.
- **Empty state** (no sources): "No sources yet. Add a playlist file to get started."
- **Source row**, one per source. Each row shows:
  - display name, which can be renamed inline (Enter saves, Escape cancels, and the validation
    message is linked with `aria-describedby`)
  - file name
  - "N channels"
  - "Imported <relative time>", with the absolute time in a tooltip and `title`
  - an on/off Switch labelled "Use this source"
  - a summary of the last import result: "1,204 added · 3 skipped"

  Its actions are:
  - **View channels**: links to `#/settings/sources/:id`. It is disabled when the source is off,
    and the row then shows "Off: channels kept".
  - **Update from file…**: calls `update_source_from_file`.
  - **Remove**: opens an AlertDialog: "Remove <name>? Its N channels will be deleted from
    StreamShelf. Playlist entries that refer to them are kept." The buttons are Remove (danger)
    and Cancel, with focus on Cancel.
- **Import report** (shown after each import or update, and through a "Last import details"
  disclosure on the row):
  - The counts added, updated, unchanged, removed, duplicates combined and skipped (by reason in
    plain words), and invalid characters replaced when that count is greater than 0.
  - A list of skipped entries ("Line 42: missing stream URL") inside a scroll region with at most
    200 items. When there are more, it adds "…and N more".
- **Announcements**: a polite live region says "Imported N channels from <file>. M entries
  skipped." or the rejection message.
- **Rejection**: an inline alert (`role="alert"`) with the `AppError.message`, for example "This
  file is larger than 20 MB." No source is added.
- **Busy**: while any import runs, all **Add** and **Update** buttons are disabled.

### Skip reason wording

| Reason | Text |
|---|---|
| `missing_stream_url` | Missing stream URL |
| `unsupported_scheme` | Not an http/https link |
| `invalid_url` | Invalid link |
| `url_has_credentials` | Link contains a username or password |
| `field_too_long` | Text too long |

## Channel list page (`#/settings/sources/:sourceId`)

- **Header**: a back link "← Sources", the source name, and "N channels · Not checked yet".
- **List**: virtualized (`@tanstack/react-virtual`). Rows are `role="listitem"` inside a
  `role="list"` labelled "Channels in <source>", and pages of 200 load as the user scrolls.
- **Row**: the cleaned name, a quality badge (outlined pill, text such as "HD"), note chips such
  as "Geo-blocked", the country name, languages (comma list), genres (comma list), and a health
  chip "Not checked yet" in a neutral style. Nothing suggests the channel is playable.
- **Detail**: selecting a row (click or Enter) opens a side panel (dialog semantics, focus moves
  in, and Escape closes) that shows:
  - original name
  - group title
  - EPG ID
  - stream host
  - source
  - "Also in N other sources", shown when N is greater than 0
  - first seen
  - last updated

  The full URL is never shown.
- **Empty or loading**: a skeleton row while loading. "This source has no channels." appears only
  if the total is 0.
- **Keyboard**: Tab reaches the list, Arrow Up and Down move between rows, Home and End jump to
  the first and last row, and Enter opens the detail panel.

## Visual rules

These reuse the Phase 1 theme tokens and contrast rules. Badges and chips use text plus a border,
never color alone. Motion follows the `prefers-reduced-motion` rules already in place.

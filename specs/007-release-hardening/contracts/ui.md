# UI Contract: Release Hardening (007)

Wording follows the earlier phases: plain, no blame, and no "guaranteed", "broken" or "dead".

## Recovery screen (replaces the Phase 1 error screen)

Shown instead of the app when `dataStore.state == "error"`.

- **Heading**: "StreamShelf can't read its data". It is focused on load.
- **Body**: the plain message for the code ([data-model.md](../data-model.md)), then "Nothing has
  been deleted." where true.
- **Buttons**, in this order and only those that apply:
  - **Restore the latest backup** (primary). Its hint reads "From <date and time>."
  - **Start with empty data**. Opens a confirm alert: "Your current data file will be kept in the
    data folder under a new name. StreamShelf will start with no sources, channels or
    playlists." The buttons are Start with empty data and Cancel.
  - **Open the data folder**.
  - **Save diagnostics report…**, whenever the app status could be read. After a save, the status
    line shows the same text as the About toast (this screen has no toast area).
  - **Quit**.
- **Busy**: while a restore runs, the buttons are disabled and a status line reads "Restoring…".
  On success the app restarts. Errors appear in a `role="alert"` line under the buttons.

## Settings → About & diagnostics (changed)

- The existing rows stay (version, data store, data version, data folder).
- New buttons: **Save diagnostics report…** and **Open log folder**.
- After a save, a toast reads "Diagnostics report saved. It has no names or addresses; read it
  before you send it."

## Settings → Scanning (changed)

Each number setting shows "Allowed: <min>–<max> <unit>" under its description, linked to the input
through `aria-describedby`.

## Settings → Sources (changed)

- Each source row shows its attribution under the name, when there is one. User-added sources
  show "Added by you".
- When the source has a terms page, the row has a **Terms** button (accessible name "Terms for
  <source name> (<host>)") that opens it in the browser.

## Help (new, `#/help`)

- Last sidebar item, "Help", with a question-mark icon. Ctrl+9 opens it.
- The page has a heading, a contents list of links, and one section per topic (research.md R15).
  Each section has an `h2` and an anchor.
- The Keyboard shortcuts section renders the same list as the dialog.
- Works offline. Links to outside pages are plain text, not live links.

## Keyboard shortcuts dialog (new)

- Opens with F1 anywhere, or with ? outside text fields. Also opens from Help → Keyboard
  shortcuts → "Show as a dialog".
- Title "Keyboard shortcuts". One table per area, with columns Keys and Action. Keys are shown as
  `<kbd>` elements.
- Esc or Close closes it, and focus returns to where it was.

## Navigation shortcuts

Ctrl+1 … Ctrl+9 open the sidebar pages in order. Focus moves to the page's `h1`, and the page
title is announced the same way as a click. While a dialog, menu or the player is open, the
global shortcuts are off and keys stay with it.

## Player failure (changed)

`unreachable`: the message is "The stream couldn't be reached." and the hint is "Check the
address in the source, or your internet connection." The actions are the same as for `no_answer`
(Try again, Check again, Close; Check again is left out for a playlist entry no source lists).

## High contrast (forced colours)

- Focus outline: 2 px `Highlight`.
- Chips, pills, cards, toasts, dialogs and the selected sidebar item get a 1 px `CanvasText`
  border. The selected item also gets a 4 px left marker.
- Icons use `currentColor`. The drop line and the progress bar use `Highlight`. Disabled controls
  use `GrayText`.
- No information relies on a background colour alone.

## Text size and narrow widths

- Rust sets the webview zoom to the Windows Text size (100–225%).
- At widths below 900 CSS px:
  - the sidebar is a 56 px icon rail; each item keeps its accessible name and gets a tooltip;
  - the channel checks section moves from the sidebar to a strip under the page;
  - the Discover grid drops to fewer columns;
  - the details panel overlays the content instead of sitting beside it.
- Dialogs are at most 90% of the window in each direction and scroll inside.
- At 512 CSS px wide (1024 px window at 200%), nothing is cut off and pages scroll only
  vertically, except tables marked as scrolling.

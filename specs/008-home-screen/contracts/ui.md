# UI Contract: Home Screen (008)

`#/` (first sidebar item, Ctrl+1). Replaces the Phase 1 placeholder. Texts are fixed below;
counts use the app's number format and "… ago" uses the existing relative time.

## Page

- `h1` "Home", visually hidden (the hero and the state panels carry the visible titles); Ctrl+1 focuses it, as on other pages.
- Order, top to bottom: hero, status line, rows (FR-003). The sentences "No channel sources loaded
  yet" and "Channel discovery arrives in a future update" are removed for good (FR-001).

## States

| `state` | What Home shows |
|---|---|
| `no_sources` | Welcome panel: title "Welcome to StreamShelf"; text "StreamShelf comes with no channels. Add playlists of free channels you're allowed to watch, from a file or a web address."; button **Add a source** (opens `#/settings`, scrolled to Sources); link "How it works" (Help → Getting started). No status line, no rows. |
| `all_off` | Panel: "All your sources are turned off, so no channels are shown." with **Manage sources** (opens Settings → Sources). The My Playlists row may follow. |
| `ready` | Hero, status line and rows. |

## Hero

| Kind | Content |
|---|---|
| `continue_watching` | Label "Continue watching"; the channel's logo or initials, name, country, health chip and "checked … ago"; "Played … ago"; **Play** (starts the player, focus returns here on close) and **Details** (opens the detail panel). |
| `featured` | Label "Featured"; the same channel content; **Play** and **Details**. |
| `none` | "No channel worked at the last check." (when `checked > 0`) or "Your channels haven't been checked yet." (when `checked == 0`), with **Browse all channels** (Discover, health filter All). |

No hero text uses "guaranteed", "live" or "online" (SC-004).

## Status line

| Situation | Text and actions |
|---|---|
| Idle, some checked | "10,094 channels from 11 sources · Last checked 2 hours ago" · **Check now** |
| Idle, none checked | "10,094 channels from 11 sources · Not checked yet" · **Check now** |
| Check running | The sidebar's progress text · **Stop** |
| `playable == 0` and `checked > 0`, hero not `none` | Adds: "No channel worked at the last check." with link **Show all channels** (Discover, health All) (FR-015). When the hero is `none` it already says this, so the status line keeps only the counts and **Check now**. |

**Check now** and **Stop** call the scan store, so the first-run notice still guards the first
check. Source count is turned-on sources.

## Rows

- Each row: `section` with an `h2` (the row title) and a list named by it; **See all** link after
  the heading, named "See all <row title>" (visible text "See all").
- Titles: "Recently Played", "My Playlists", "News", "Movies", "Sports", "Music", "Kids",
  "Recently added".
- At most 12 items; items wrap onto more lines; the page never scrolls sideways (R9).
- Channel items are the Discover card (logo or initials, name, country, quality, health chip,
  "checked … ago"); choosing one opens the detail panel, and closing it returns focus to the card.
- Recently Played items show "Played … ago" and, for unavailable entries, "No longer available";
  choosing an available one opens its details.
- Playlist items show the name and "N channels"; choosing one opens the playlist.
- **See all** targets: Recently Played → `#/recent`; My Playlists → `#/playlists`; a genre → Discover
  with only that genre filter (`showOnly`); Recently added → Discover with default filters, sorted
  by Recently added.

## Keyboard and focus

- One tab stop per row (roving `tabIndex`): Tab enters the row at its last focused item, arrow
  keys move left, right, up and down across wrapped lines, Home/End go to the row's ends, Enter or
  Space opens the item. **See all** is a separate tab stop before the list.
- The hero's **Play** and **Details**, the status line's actions and every row are reachable in
  reading order. The Keyboard shortcuts registry gains no new key.

## Announcements

- When a check ends or history is cleared while Home is open, the rows reload once and a polite
  announcement says "Home updated." No announcement per health change (FR-020).

## Contrast themes, text size, motion

- Cards, chips and buttons reuse existing components, so the 007 forced-colours rules apply.
  The hero's decorative background is hidden in forced colours, and its text stays readable.
- At 200% text and 1024×640, the hero stacks its parts vertically and rows wrap; nothing is cut
  off.
- No new animation; card hover motion is already behind `motion-safe:`.

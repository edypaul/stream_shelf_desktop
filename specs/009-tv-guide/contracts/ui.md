# UI Contract: TV Guide (009)

Times are shown in the computer's local time and format (`Intl.DateTimeFormat`, hour and
minute). Programme text is plain text only.

## Settings → TV guide (new, after Sources)

- Heading "TV guide"; text: "Add an XMLTV guide from a file or a web address to see what's on now
  and next. StreamShelf comes with no guides."
- Buttons **Add guide file…** and **Add guide from web address…** (dialog like the catalog one:
  address, optional name, **Add**).
- Empty: "No guides yet."
- One row per guide, in precedence order: name (rename like sources), attribution or "Added by
  you", "File" or "Web" badge with the file name or host + path, "Read <time ago>", counts
  ("1,240 guide channels · 38,900 programmes · 860 of your channels matched when read"; the match count is taken when the guide is read), "Last refresh
  failed: <reason> (<time ago>)" when set, **Use this guide** switch, **Refresh now** (web) or
  **Update from file…** (file), **Remove** (confirm: "Remove <name>? Its programmes will be
  deleted. Channels are not affected."), and "Last read details" with the report.
- While a guide reads, its button shows "Reading…" and other add/refresh buttons are disabled.

## Settings → Sources (changed)

A source whose playlist names a guide shows "This playlist names a TV guide: <host + path>" and
**Add this guide**, which asks "Add the TV guide from <host + path>? StreamShelf will download it
now." with **Add** and **Cancel**.

## Channel details (changed)

Under the channel's facts, when `match ≠ none`:

- **Now**: "<title>" · "20:00–21:00" · a progress bar and "25 min left" (no bar and no time left
  when the end is unknown). Description below, up to 3 lines, with **More** / **Less**.
- **Next**: "<title>" · "21:00".
- "No guide information right now" when neither exists.
- "Guide: <guide name>" in small text, plus "Matched by channel name" for name matches.

## Player (changed)

In the top bar, after the channel's health: "Now: <title> · 25 min left" (truncated to one line,
full text in its accessible name and tooltip). Next appears at the right of the bottom control bar, before **Close** ("Next: <title> · 21:00"). Updates by
itself at the programme's end. Nothing when `match = none`. Both lines are hidden when the player is narrower than 768 CSS px (for example 200% text on the
smallest window), where they left no room for the channel's name; the channel's details still show
the full guide (found in G6).

## Home hero (changed)

Under the channel's facts: "Now: <title> · 20:00–21:00" when matched.

## Accessibility

- The progress bar is `role="progressbar"` named "Programme progress" with `aria-valuetext`
  "25 minutes left"; the Now block's accessible text reads "Now: <title>, 20:00 to 21:00, 25
  minutes left".
- No new keyboard shortcuts. Updates are not announced (they would interrupt playback).
- Contrast themes: progress bar border and fill use `CanvasText` / `Highlight`, as the scan bar.
- At 200% text the Now/Next block wraps; nothing is cut off.

# Contract: UI (Phase 3 additions)

Extends [002 contracts/ui.md](../../002-catalog-ingestion/contracts/ui.md). The routes are
unchanged.

## Health display (everywhere health appears)

Each health state has an icon and a text label (FR-024). Color only reinforces the text; it never
carries meaning on its own.

| Health | Label | Icon (lucide) | Style |
|---|---|---|---|
| `unknown` | Not checked yet | `CircleDashed` | neutral (muted) |
| `checking` | Checking… | `Loader2` (spins only when motion is allowed) | neutral |
| `healthy` | Working | `CircleCheck` | success token |
| `degraded` | Unstable | `TriangleAlert` | text token with an outlined pill |
| `unavailable` | Not working | `CircleX` | danger token |

- **Checked time**: shown next to the chip as "Checked 12 minutes ago", using the Phase 2
  relative-time helper, with the absolute time in `title`.
- **Unstable**: adds its reason, "Slow to respond" or "Recently unreachable".
- **Not working**: adds the reason text from research R4, plus "May be temporary" when the failure
  kind is `temporary`.
- **Wording**: never "guaranteed", "live" or "online" (constitution Principle III).

## Scan status indicator (NavSidebar, bottom; every screen)

| Scan state | Indicator shows |
|---|---|
| Idle, never scanned | "Not checked yet" and a **Check now** button |
| Idle | "Last checked <relative time>". A tooltip or popover shows the last scan's counts and outcome |
| Running, refreshing catalogs | "Updating catalogs…" and **Stop** |
| Running, checking | "Checking channels — 340 of 2,100", a progress bar (`role="progressbar"`) and **Stop** |
| Stopping | "Stopping…", with Stop disabled |
| After stopped, offline or failed | The `notice` text until the next scan starts |

- **Announcements**: a polite live region announces the start, the end with counts ("Check
  finished: 1,820 working, 90 unstable, 190 not working"), and notices. It never announces
  per-second progress.
- **Keyboard**: the indicator is reachable after the navigation items. Each button has an
  accessible name, such as "Stop checking channels".

## First-scan notice (FR-026)

An AlertDialog appears before the first scan is started, whether at startup or by Check now:

- **Title**: "Check your channels?"
- **Body**: "StreamShelf checks each channel by contacting its stream server for a few seconds.
  This uses your internet connection and shows your IP address to those servers. You can turn
  automatic checks off at any time in Settings."
- **Buttons**: **Continue** (primary) and **Turn off automatic checks**. Focus starts on
  Continue.
- **Escape**: dismisses the dialog without starting a scan or saving anything. It is shown again
  next time.

## Settings → Scanning & playback

- **Check now / Stop**: the button reads Check now when idle and Stop while running. It uses the
  same store as the indicator.
- **Up to date**: if a scan finds nothing due, the status shows "All channels were checked
  recently." with a **Check all anyway** button (force).
- **Future hints**: the "Takes effect in a future update" hint is removed from Scan on startup,
  Check freshness, Maximum concurrent checks and Network timeout. Keep playback history keeps
  it until Phase 5.

## Settings → Sources (changes)

- **Add buttons**: **Add playlist file…** (Phase 2) and **Add catalog from web address…**.
  - The web dialog has an "Address" field (required) and a "Name" field (optional), with the hint
    "Only add catalogs you are allowed to use."
  - **Add** calls `add_source_from_url`. While it runs, a spinner with "Downloading…" shows and
    the buttons are disabled.
  - Errors show inline as `role="alert"`, and the dialog stays open on error.
- **Source row**:
  - A **File** or **Web** pill.
  - For web sources: `catalogDisplay` instead of the file name, "Refreshed <relative time>", and
    a **Refresh now** button instead of **Update from file…**.
  - After a failed refresh: "Last refresh failed: <reason> (<relative time>)", using the danger
    token with an icon.
  - After a refresh with no changes: "No changes · Refreshed just now".
  - **Health totals**: "1,204 working · 31 unstable · 88 not working · 12 not checked". Zero
    counts are left out.

## Channel list page (changes)

- **Filter**: a radio group labelled "Show", with **Working & unstable** (default), **All**,
  **Not working** and **Not checked yet**. Arrow keys move between options. The current choice
  is kept for the session.
- **Header**: "N channels shown · M hidden by filter". **M hidden by filter** is a button that
  switches the filter to All.
- **Empty states**:
  - Default filter, with nothing working yet: "No working channels yet." It adds "Check now to
    test them." when there are unchecked channels, or "Show Not working to see what failed."
    otherwise.
  - Other filters: "No channels match this filter."
- **Rows**: the health chip with its icon and label, plus "Checked … ago", replace "Not checked
  yet". A row updates live from `channel-health-updated` (research R8).
- **Detail panel additions**:
  - Health with its reason and "May be temporary" where applicable.
  - Last checked, and next check ("Next check in about 3 hours", or "Source is off").
  - "Recent checks": up to 5 rows showing time, result and reason.
  - A **Check again** button. While it runs, the button shows "Checking…" and is disabled. The
    result is announced politely and the panel updates.
- **Wording**: no Play control is added in this phase.

## Visual rules

Phase 1 and 2 tokens and contrast rules apply. The success token (`--color-success`, ≥ 10:1) is
used for Working, and `--color-danger` (≥ 7:1) for Not working. Unstable uses `--color-text` with
an outlined pill, so meaning never depends on hue. Spinners and the progress bar respect
`prefers-reduced-motion`.

# Validation: Home Screen (008)

Results of the checks in [quickstart.md](quickstart.md). Completed in T029; H6 and H7 are run with the user.

## Accessibility check of Home (FR-018, FR-019)

Done on 2026-12-08 by reading Home's components against the 007 rules, with the Vitest role and
name queries and `eslint-plugin-jsx-a11y`. Contrast themes and text size are checked by hand in H6.

| Check | Result |
|---|---|
| Contrast | Only existing theme tokens: text 17.58:1 and muted text 7.66:1 on the surface, the health chips and Discover cards unchanged, Play as white on `accent-button` (5.09:1), "See all" and the panel links in the app's link style (text colour, underlined) |
| Names | Play and Details include the channel ("Play Euronews", "Details for Euronews"); each "See all" names its row ("See all News"); each row's list is named by its heading; cards keep Discover's full label (name, country, health, last check); unavailable Recently Played entries are `aria-disabled`; the status line is a region named "Library status" |
| Headings and focus | One `h1` "Home" (visually hidden; Ctrl+1 focuses it), an `h2` per panel, hero and row. Reading order: hero, status line, rows. One tab stop per row (roving `tabIndex`); arrow keys across wrapped lines, Home and End (Vitest). Links from Home to Settings and Help move focus to the named section heading (Vitest) |
| Announcements | "Home updated." once in a polite region when a check ends or a play is recorded; none per health change |
| Reduced motion | No new animation; card hover movement is behind `motion-safe:` as in Discover |
| Forced colours | The hero's and panels' decorative gradient and glow are removed (`forced-colors:bg-none`, `forced-colors:hidden`); everything else is text, borders and standard buttons. Checked by hand in H6 |
| Text size | Rows wrap instead of scrolling sideways; the hero wraps its logo and text, and long channel names break onto more lines. Checked by hand in H6 |

## Quality gate (2026-12-08)

| Check | Result |
|---|---|
| `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` | Clean |
| `cargo test` | 646 passed (the user's `tauri dev` was building at the same time; nothing failed) |
| `home_with_50000_channels_is_fast` | `get_home` with 50,000 channels, 200 history entries, 5 playlists and all 8 rows: median 206 ms in a debug build, under the 300 ms debug budget (150 ms release). **Found**: before the fix in `db::history` it took 6.8 s, because Recently Played's join looked channels up through the `is_primary` index for every history row; `+c.is_primary` makes SQLite use the stream-key index, as the 006 playlist queries already do. This also speeds up the Recently Played page on large libraries |
| Leftover temp folders | 0 |
| `npx prettier --check src`, `npm run lint`, `npm run typecheck` | Clean |
| `npm test` (Vitest) | 34 files, 326 tests passed |
| `npm run build` | Built |
| Bindings | Clean after the runs |
| Capabilities | Unchanged: `core:default` and `log:default` only |
| Schema | Unchanged at version 6 |
| Line endings and control characters | LF only; none |

## Manual scenarios

| ID | Result | Notes |
|---|---|---|
| H1 | Pass | With the test source removed, Home showed the welcome panel ("Welcome to StreamShelf", the no-channels text), no rows and no status line; Add a source opened Settings with focus on the Sources heading; How it works opened Help at Getting started. The old placeholder sentences appeared nowhere |
| H2 | Pass | With the only source turned off, Home showed "All your sources are turned off, so no channels are shown." and Manage sources, which opened Settings with focus on the Sources heading. Turning it back on brought back Continue watching and the Recently Played row: history is kept per stream (005), so re-added channels resume, shown as Not checked yet until a check runs. **Found**: the sidebar still said "All channels were checked recently." from the previous check while the channels were Not checked yet; that message is the last check's result and is not cleared when sources change (from 003, not Home). Follow-up, not fixed in 008 |
| H3 | Pass (after fixes) | Dev build, a fresh library with a two-channel test playlist of Apple's public HLS examples (the earlier real-data backup was no longer available). After playing both: Continue watching showed the last one played with its health and "Played … ago"; Play started it and focus came back to Play; Details opened the panel; the Recently Played row listed both, newest first; See all opened Recently Played; Tab reached the row once and the arrow keys and Home/End moved inside it. **Found while testing**: (1) both Apple streams failed with "This stream's format isn't supported." because HLS segments given as byte ranges of one large file (`#EXT-X-BYTERANGE`) were fetched whole and refused over the 32 MB segment cap; the gateway now forwards the player's `Range` for segments (a 005 bug, fixed in its own commit with an integration test). (2) The sidebar's focus ring lost its left edge under the active-page bar; the ring is now drawn inside the item and the bar moved 4 px in (an earlier-phase bug, fixed in its own commit). |
| H4 | Pass | Dev build with the test playlist plus `docs/samples/discover_samples.m3u` and `health_samples.m3u`, after a full check, with Keep playback history off: the hero showed Featured with a Working channel; genre rows appeared only for genres with Working or Unstable channels and held only those; Recently added listed new channels and none Not working; See all on a genre row opened Discover with only that genre; See all on Recently added opened Discover sorted by Recently added |
| H5 | Pass | Dev build: a new playlist with one channel appeared in a My Playlists row with "1 channel". Check now from Home's status line switched it to "Checking channels — x of y" with Stop, matching the sidebar; health labels on cards changed in place and rows did not move; at the end Home reloaded once and the status line showed "Last checked just now". (Stop from Home is covered by the Vitest tests; the optional manual step was not reported) |
| H6 | Pass | Windows 10: Ctrl+1, then Tab and the arrow keys through Home: focus visible and in reading order (hero, status line, rows). High Contrast Black: Home readable, with no gradient behind the hero. Text at 200% with the window at about 1024×640: rows wrapped, nothing cut off, no sideways scrolling |
| H7 | Pass | Dev build with the test library: Home appeared within a second each time it was opened from another page. The 50,000-channel case is `home_with_50000_channels_is_fast` (median 206 ms in debug) |

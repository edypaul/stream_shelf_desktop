# Validation: Home Screen (008)

Results of the checks in [quickstart.md](quickstart.md). Completed in T029.

## Manual scenarios

| ID | Result | Notes |
|---|---|---|
| H1 | Pass | With the test source removed, Home showed the welcome panel ("Welcome to StreamShelf", the no-channels text), no rows and no status line; Add a source opened Settings with focus on the Sources heading; How it works opened Help at Getting started. The old placeholder sentences appeared nowhere |
| H2 | Pass | With the only source turned off, Home showed "All your sources are turned off, so no channels are shown." and Manage sources, which opened Settings with focus on the Sources heading. Turning it back on brought back Continue watching and the Recently Played row: history is kept per stream (005), so re-added channels resume, shown as Not checked yet until a check runs. **Found**: the sidebar still said "All channels were checked recently." from the previous check while the channels were Not checked yet; that message is the last check's result and is not cleared when sources change (from 003, not Home). Follow-up, not fixed in 008 |
| H3 | Pass (after fixes) | Dev build, a fresh library with a two-channel test playlist of Apple's public HLS examples (the earlier real-data backup was no longer available). After playing both: Continue watching showed the last one played with its health and "Played … ago"; Play started it and focus came back to Play; Details opened the panel; the Recently Played row listed both, newest first; See all opened Recently Played; Tab reached the row once and the arrow keys and Home/End moved inside it. **Found while testing**: (1) both Apple streams failed with "This stream's format isn't supported." because HLS segments given as byte ranges of one large file (`#EXT-X-BYTERANGE`) were fetched whole and refused over the 32 MB segment cap; the gateway now forwards the player's `Range` for segments (a 005 bug, fixed in its own commit with an integration test). (2) The sidebar's focus ring lost its left edge under the active-page bar; the ring is now drawn inside the item and the bar moved 4 px in (an earlier-phase bug, fixed in its own commit). |

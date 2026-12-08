# Command Contract: Home Screen (008)

One new command. Types are in [../data-model.md](../data-model.md).

## `get_home() → HomeView`

- Reads under one database lock: the library counts, the hero, and every row (research.md R1).
  Writes nothing, starts no check, contacts no server.
- Works only while the data store is ready; otherwise it returns the usual
  `data_store_unavailable` error, like every library command.
- With 50,000 channels: under 150 ms in release builds and 300 ms in debug builds, median of 5
  runs after a warm-up (R11).
- **Returns no** stream address, stream key, file path or source location. Channels are
  identified by channel ID, history entries by their opaque `re_` ID, playlists by playlist ID
  (FR-017).
- **Log**: `home loaded state=<state> rows=<n> ms=<n>` at debug level. No names.

## Frontend wrapper

`getHome(): Promise<HomeView>` in `src/lib/tauri.ts`.

## Unchanged

- Playing from the hero uses the existing player start (`start_playback` through the player
  store); details use the existing detail panel and its commands.
- **See all** uses the existing Discover store and routes (R10); no command is added for it.
- Capabilities stay `core:default` and `log:default`.

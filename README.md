# StreamShelf

A Windows desktop app (Tauri 2 + React) for discovering, checking, organizing, and playing
legally accessible free-to-watch live TV streams.

- Product specification: [docs/StreamShelf_Product_Specification.md](docs/StreamShelf_Product_Specification.md)
- Project principles: [.specify/memory/constitution.md](.specify/memory/constitution.md)
- Feature specs, plans, and tasks: [specs/](specs/) (Spec Kit, spec-driven development)

## Prerequisites (Windows 10 1809+ / 11)

- Node.js 20+ and npm
- Rust stable with the MSVC toolchain: `rustup default stable-msvc`, plus
  `rustup component add clippy rustfmt`
- Visual Studio 2022 Build Tools with the "Desktop development with C++" workload
- WebView2 runtime (preinstalled on Windows 11)

## Development

```powershell
npm install
npm run tauri dev      # run the desktop app with hot reload
npm run tauri build    # build a release bundle
```

## Quality gate

Run all of these before a phase is considered done:

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run check          # = npm run lint && npm run typecheck && npm test
```

`cargo test` regenerates the TypeScript bindings in `src/lib/bindings/`; afterwards
`git status` must show no changes there.

## Sources

Channels come from M3U or M3U8 playlists that you choose: a file on this computer or a catalog
at a web address. Use playlists of free, legally available channels only.

1. Open **Settings → Sources** and choose **Add playlist file…**.
2. Optionally type a name (otherwise the file name is used), then **Choose file…**.
3. The import report shows how many channels were added and which entries were skipped and why.

Each source row has **View channels**, **Update from file…** (re-reads a newer copy of the file
and shows what was added, updated and removed; **Refresh now** for web catalogs), an on/off
switch (off hides the channels but keeps them) and **Remove**. The row also shows how many of its
channels are working, unstable, not working and not checked.

Limits and behaviour:

- Files can be up to 20 MB and 50,000 entries. Larger files are rejected and nothing is changed.
- Only `http`/`https` links are kept. Links containing a username or password are skipped.
- An import either completes fully or changes nothing.
- Only the stream's host (never the full link) is shown or logged. Nothing is played yet.

Sample files for trying this out are in [docs/samples/](docs/samples/):
`catalog_reference.m3u` (11 channels, 10 skipped entries), `catalog_reference_v2.m3u` (an updated
copy of it) and `not_a_playlist.bin` (rejected).

## Web catalogs

**Settings → Sources → Add catalog from web address…** downloads an M3U catalog and imports it
exactly like a file. Only add catalogs you are allowed to use; StreamShelf ships with none.

- Catalogs follow the same limits as files (20 MB, 50,000 entries) and must be `http`/`https`
  addresses without a user name or password. Addresses on your own computer or local network are
  refused.
- A catalog is refreshed at the start of a check when it is older than **Check freshness**, or at
  any time with **Refresh now**. If the server says nothing changed, nothing is downloaded again.
- If a refresh fails, the channels you already have are kept and the row shows
  "Last refresh failed: <reason>".
- The app shows only the catalog's host and path. The full address (which may contain a key) is
  stored locally and used only to download it; logs show the host only.

## Checking channels

StreamShelf checks whether each channel's stream actually delivers video. A check contacts the
stream server for a few seconds: it reads the playlist or the first bytes of the stream and looks
for real video data. A server that answers "OK" with an error page is not counted as working.

| Label | Meaning |
|---|---|
| Working | The last check received video data. |
| Unstable | It worked, but slowly or after recent failures. |
| Not working | The last check failed. "May be temporary" means a network or server error that may pass. |
| Not checked yet | Never checked, or its source was just added. |

A working result is not a guarantee: streams change. Every channel shows when it was last checked.

- **When checks run**: with **Scan on startup** on, a check starts in the background each time the
  app starts. Only channels that are due are checked: never-checked ones first, working ones after
  **Check freshness**, failing ones less and less often. **Check now** in the sidebar or in Settings
  starts one by hand; **Stop** ends it within a few seconds and keeps the results so far.
- **Settings**: **Maximum concurrent checks** and **Network timeout** apply to the next check.
  Each server gets at most 2 requests at a time, at least half a second apart. Time a check
  spends waiting for its turn on a busy server does not count as the stream being slow.
- **Channel list**: shows Working & unstable channels by default; choose **All**, **Not working**
  or **Not checked yet** to see the rest. Open a channel to see why it failed, its recent checks
  and **Check again**.
- **Offline**: if every early check fails as if there were no internet connection, the check stops
  and no channel's health is changed.
- **Privacy**: checks reveal your IP address to the stream servers, which is why the app asks
  before the first check and why automatic checks can be turned off. Proxies are not used.
  Addresses on your own computer or local network are never contacted. No logos or other files
  are downloaded during checks.

## Finding channels

**Discover** shows every channel from your turned-on sources as a grid of cards. A stream listed by
several sources appears once.

- **Search** (Ctrl+F) looks in the channel name, the original name, the country, the languages and
  the genres. Case and accents are ignored, and every word you type must appear somewhere, in any
  order and possibly inside a longer word: "24 france" finds "France 24" and "news" finds
  "Euronews". There is no typo tolerance.
- **Filters**: Country, Language, Genre and Source accept several values (a channel matches when it
  has any of them); different filters must all match. Each value shows how many channels it would
  give, and "Unknown" covers channels without that information. **Health** shows Working & unstable
  by default; the count of hidden channels is a button that shows them. Active filters appear as
  chips; **Clear all** resets the search and filters but keeps the sort.
- **Sort**: Name (A–Z, ignoring accents), Country (Unknown last), Recently added, or Reliability
  (Working, Unstable, Not checked yet, Not working, then by recent success).
- **Details**: choose a card to open a side panel with the channel's details, recent checks,
  **Check again** and every source that lists it. Escape closes it and returns to the card.
- **Browse pages**: Countries, Languages and Genres list each value with its number of working
  channels; choosing one opens Discover with only that filter.
- **During a check**, cards update their health in place but the list does not reshuffle. When the
  check ends, "Channel health changed — Update results" offers to reload the results.
- Your search, filters, sort and scroll position are kept until the app closes.
- Keyboard: arrow keys, Home, End, Page Up and Page Down move between cards; Enter or Space opens
  one.

## Channel logos

Logos are **off by default**. Turn on **Settings → Show channel logos** to see them; until then
cards show the channel's initials and StreamShelf requests no logo at all.

- Logos are downloaded from the servers listed in your catalogs, which can then see your IP
  address. Only logos for cards on screen are requested.
- The same safety rules as stream checks apply: no addresses on your computer or local network, at
  most 2 requests at a time per server, and the logo's address is never logged (only its host).
- A logo must be a PNG, JPEG, GIF, WebP or ICO image of at most 1 MB and 4,096 pixels per side.
  Anything else, including SVG, is refused and the initials are shown; a failed logo is not asked
  for again for 24 hours.
- Logos are kept for 7 days in a cache of at most 100 MB in the app's local cache folder.
- Turning the setting off (or **Restore defaults**) stops downloads and deletes the cache at once.

## Playing channels

Choose **Play** in a channel's details (from Discover, a source's channel list or Recently
Played). Play is offered for every channel of a turned-on source, whatever its health; a channel
that is Not working or Not checked yet says it may not play.

- **What plays**: HLS live streams (`.m3u8`, including AES-128 encrypted ones) and MP4 or WebM
  video files served with byte ranges. One channel plays at a time; choosing another stops the
  first.
- **What can't play**, each with its own message: DASH and raw MPEG-TS streams and other formats;
  DRM-protected streams; streams the server refuses (often limited to some countries); streams no
  longer at their address; streams on your computer or local network; servers that don't answer
  within 15 seconds; and no internet connection. **Try again** starts over; **Check again** checks
  the channel and shows the result. Playing never changes a channel's health: only checks do.
- **Interruptions**: if the picture stops for 8 seconds, StreamShelf reconnects once. If that
  doesn't help, it says the stream stopped.
- **Player**: the player fills the window with the channel name, its health, and a LIVE badge for
  live streams. The controls hide after 3 seconds without mouse movement while playing. Volume and
  mute are remembered between channels and launches. Escape leaves full screen, then closes the
  player, and focus returns to the Play button.

| Key | Action |
|---|---|
| Space or K | Pause / play |
| M | Mute / unmute |
| Up / Down | Volume up / down by 10 % |
| F | Full screen on / off |
| Escape | Leave full screen, then close the player |

- **Privacy**: playing contacts the stream's server, which sees your IP address, as any player
  would. All of the stream's requests go through StreamShelf, which applies the same safety rules
  as checks (no local addresses, sizes capped). Stream addresses are never logged; logs name the
  server's host only.

## Recently Played

**Recently Played** lists the channels you played on this device, newest first, each once (the
latest 200). Choose one to open its details and play it again. A channel whose stream is no longer
in a turned-on source stays listed as "No longer available" and cannot be played. **Clear
history** empties the list; channels are not affected.

History is kept while **Settings → Keep playback history** is on (the default). Turning it off
stops recording and asks whether to delete the existing history too.

## Spec Kit scripts

The Spec Kit commands run PowerShell scripts in `.specify/scripts/powershell/`. If Windows blocks
them with an execution-policy error, run them as
`powershell -NoProfile -ExecutionPolicy Bypass -File .specify/scripts/powershell/<script>.ps1`,
which affects only that one process.

## Local data

All data is stored locally:

- Database: `%APPDATA%\dev.streamshelf.desktop\streamshelf.db` (schema version 5, which adds
  playback history; older databases are upgraded at launch and keep their data)
- Logs: `%LOCALAPPDATA%\dev.streamshelf.desktop\logs\`. `StreamShelf.log` is the current file;
  when it reaches 1 MB it is renamed with the date and a new one starts. The 5 most recent older
  files are kept (about 6 MB in all). Logs name servers by host only, never full addresses.

The exact data folder is shown in **Settings → About & diagnostics**.

To reset all local data, quit the app and delete the `%APPDATA%\dev.streamshelf.desktop\`
folder. The app recreates it on the next launch.

## Troubleshooting

- **"Your data could not be opened" screen**: the database file is damaged or was written by a
  newer version of StreamShelf. The app never modifies or deletes it automatically. Update the
  app, or move the file out of the data folder to start fresh.
- **`link.exe` not found when building**: install the Visual Studio Build Tools C++ workload and
  open a new terminal.
- **Port 1420 in use**: another `tauri dev`/Vite instance is running; stop it first.

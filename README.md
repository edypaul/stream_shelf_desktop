# StreamShelf

A Windows desktop app (Tauri 2 + React) for discovering, checking, organizing, and playing
legally accessible free-to-watch live TV streams.

- Product specification: [docs/StreamShelf_Product_Specification.md](docs/StreamShelf_Product_Specification.md)
- Project principles: [.specify/memory/constitution.md](.specify/memory/constitution.md)
- Feature specs, plans, and tasks: [specs/](specs/) (Spec Kit, spec-driven development)
- Download: [Releases](https://github.com/edypaul/stream_shelf_desktop/releases) (installer and checksum for each version)
- Release notes: [RELEASE_NOTES.md](RELEASE_NOTES.md); how to make a release: [docs/RELEASE.md](docs/RELEASE.md)

StreamShelf ships with **no channels and no catalog turned on**: you add your own sources, by file
or web address (product spec §15 item 1, decided in Phase 7). The app has a built-in **Help** page
(last item in the sidebar, Ctrl+9) that covers using it, privacy, the legal and usage boundaries,
and troubleshooting, and works offline.

## Installing, upgrading and uninstalling

- **Install**: run `StreamShelf_<version>_x64-setup.exe`. It installs for the current user only,
  with no administrator prompt, and asks you to close StreamShelf if it is running.
- **Upgrade**: run the newer installer over the old version. Your sources, channels, playlists and
  settings are kept. Before the database is upgraded, the app copies it to a `backups` folder.
- **Older version over a newer one**: the installer says a newer version is installed and goes on
  only by uninstalling it first. Your data is kept, and the older app refuses data too new for it
  without changing it.
- **Uninstall**: from Windows Settings → Apps. Your data is kept unless you tick **Delete the
  application data**, which removes the data and log folders.

### Signing and checksum

The first release is **not code-signed**. Windows SmartScreen may show "Windows protected your PC":
select **More info**, check the file, then **Run anyway**. Each installer is published with a
`.sha256` file; check your download with

```powershell
Get-FileHash -Algorithm SHA256 .\StreamShelf_<version>_x64-setup.exe
```

and compare the `Hash` with the text in the `.sha256` file (case doesn't matter). If they differ,
don't run the installer.

### Updates

StreamShelf doesn't check for updates and never contacts anything to do so. Releases are
published on this repository's [Releases page](https://github.com/edypaul/stream_shelf_desktop/releases) on GitHub, each with its installer, its `.sha256`
file and its release notes. To update, download the newer installer from there and run it.

## Privacy

Everything stays on your computer: sources, channels, playlists, history and settings. There is no
account and no telemetry. StreamShelf goes online only to read the web catalogs and TV guides you
added, check and play their channels (after the first-run notice; start-up checks can be turned
off), and download logos while **Show channel logos** is on. Those servers can see your IP address. Logs and
diagnostics reports never hold stream addresses, file paths or channel, playlist or source names.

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
- Only the stream's host (never the full link) is shown or logged.
- Each source row shows who provides it, or **Added by you** for sources you added. When a
  provider publishes terms of use, a **Terms** button opens them in your browser.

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

## TV guide

**Settings → TV guide** reads XMLTV guides so channels can show what is on **Now** and **Next**
in their details and in the player, and Home shows what is on now. StreamShelf ships with no
guides: use **Add guide file…** or **Add guide from web address…** with a guide you are allowed
to use. Plain and gzip-compressed (`.xml.gz`) guides both work.

- A channel matches a guide channel by its guide ID (the playlist's `tvg-id`), or else by its name
  when exactly one guide channel has that name. If two guides list a channel, the one added first
  wins. Channels without a match show no guide.
- Only programmes from 6 hours ago to 3 days ahead are kept. Times are shown in your computer's
  time zone.
- Web guides follow the catalog rules (`http`/`https`, no user name or password, nothing on your
  own computer or network) and are refreshed together with catalogs, or with **Refresh now**. A
  failed refresh keeps the programmes you have.
- Limits: 100 MB downloaded, 500 MB unpacked, 20,000 guide channels and 1,000,000 programmes.
  Larger guides are refused and nothing changes. A guide is only read, never run.
- When a playlist's first line names a guide (`url-tvg` or `x-tvg-url`), its source row offers
  **Add this guide**. Nothing is downloaded until you choose it.
- A guide never hides channels or changes their health. Turning it off hides its programmes;
  **Remove** deletes them. Logs show the guide's host only, never its address or programme titles.

To try it, add [docs/samples/catalog_reference.m3u](docs/samples/catalog_reference.m3u) and then
[docs/samples/guide_sample.xml](docs/samples/guide_sample.xml) (made-up programmes for four
channels; three of them match). Its times are dated 24 and 25 December 2026 (UTC). To move them to
today, run this in PowerShell from `docs/samples` and add `guide_today.xml` instead:

```powershell
$d = (Get-Date).ToUniversalTime().Date
$map = @{ '20261224' = $d; '20261225' = $d.AddDays(1); '20261226' = $d.AddDays(2) }
[regex]::Replace((Get-Content guide_sample.xml -Raw), '2026122[456]',
  { param($m) $map[$m.Value].ToString('yyyyMMdd') }) | Set-Content guide_today.xml -Encoding utf8
```

## Home

**Home** (Ctrl+1) is the start page. What it shows depends on your library:

- **No sources**: a welcome panel with **Add a source** (opens Settings at Sources) and **How it
  works** (opens Help). **All sources turned off**: a note with **Manage sources**.
- **Hero**: **Continue watching** with the last channel you played that a turned-on source still
  lists, or else **Featured**, the most reliable channel that was Working at its last check. With
  neither, a note says no channel worked (or none was checked yet) with **Browse all channels**.
  **Play** starts it; **Details** opens its panel.
- **Status line**: how many channels from how many sources, and when they were last checked, with
  **Check now**; during a check, its progress and **Stop**.
- **Rows** of up to 12, each with **See all**: Recently Played, My Playlists (most recently
  changed first), News, Movies, Sports, Music, Kids (only Working and Unstable channels, most
  reliable first) and Recently added (newest first, without Not working channels). A row with
  nothing to show is not shown. Rows wrap instead of scrolling sideways; Tab reaches each row once
  and the arrow keys move inside it.
- Home reads only what is stored on this computer. During a check, health labels update in place;
  the rows are rebuilt when the check ends ("Home updated." is announced).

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
| Working · Can't be played here | The stream answered, but the built-in player can't play its format (H.265, MPEG-2 or MPEG-4 video, a protected transport stream, DASH or FLV). Details give the reason. |

A working result is not a guarantee: streams change. Every channel shows when it was last checked.

- **When checks run**: with **Scan on startup** on, a check starts in the background each time the
  app starts. Only channels that are due are checked: never-checked ones first, working ones after
  **Check freshness**, failing ones less and less often. **Check now** in the sidebar or in Settings
  starts one by hand; **Stop** ends it within a few seconds and keeps the results so far.
- **Settings**: **Maximum concurrent checks** and **Network timeout** apply to the next check.
  Each server gets at most 2 requests at a time, at least half a second apart. Time a check
  spends waiting for its turn on a busy server does not count as the stream being slow.
- **Channel list**: shows Working & unstable channels that can be played by default; choose
  **All**, **Not working**, **Not checked yet** or **Can't be played here** to see the rest.
  Discover's health filter has the same choices, and Home leaves out channels that can't be
  played here. Open a channel to see why it failed, its recent checks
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

- **What plays**: HLS live streams (`.m3u8`, including AES-128 encrypted ones); MPEG-TS streams
  sent over HTTP (often an address with no file name) with H.264 video and AAC or MP3 sound;
  internet radio sent as MP3 or AAC; and MP4 or WebM video files served with byte ranges. The
  format is recognised from the stream's first bytes, never from the address. Transport streams
  and radio are live: a pause continues from the live point. One channel plays at a time;
  choosing another stops the first and closes its connection.
- **Formats it can't decode**: a transport stream with H.265, MPEG-2 or MPEG-4 video says which
  format it uses. If only the sound can't be played (for example AC-3), the picture plays and a
  note names the sound format.
- **What can't play**, each with its own message: DASH and FLV streams and other formats;
  DRM-protected streams; streams the server refuses (often limited to some countries); streams no
  longer at their address; streams on your computer or local network; servers that can't be
  found or refuse the connection ("The stream couldn't be reached."); servers that don't answer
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

## Playlists

**My Playlists** holds your own lists of channels, up to 500 playlists of up to 5,000 channels
each, listed A to Z. Playlist names are unique, ignoring case.

- **Making**: **New playlist** creates one with a name and an optional description. To add a
  channel, choose **Add to playlist** in its details or in the player; the menu shows which
  playlists already hold it and offers **New playlist…**. A channel is in a playlist once, even
  when two sources list the same stream. **Rename**, **Delete…** and the other actions are in
  each playlist's **More actions** menu. Deleting a playlist never deletes channels.
- **Playing and removing**: choose a channel in a playlist to open its details and play it.
  **Remove from playlist** shows a toast with **Undo**.
- **Reordering**: drag a channel by its handle, or press **Alt** with **Up**, **Down**, **Home** or
  **End**, or use the row's **More actions** menu (Move up, Move down, Move to top, Move to
  bottom). The new place is announced ("Moved to 3 of 24"). The order stays as you left it
  through scans, source updates and restarts.
- **Not in your sources**: when no turned-on source lists a channel any more (its source was
  turned off or removed, or the channel left it), the channel stays in place, marked **Not in
  your sources**, with the details saved when it was last seen. It can still be played from its
  saved address and removed. It reconnects by itself when a source lists the stream again.
  Channels that failed their last check stay too, with a "Not working" warning.
- **Export**: **Export…** (one playlist) and **Export all…** save a StreamShelf playlist file
  (`.streamshelf.json`): names, descriptions, order and each channel's details, without health
  results, history or settings. **Export as M3U…** saves one playlist as an M3U file that other
  players, and StreamShelf itself as a source, can read; channels without a usable address are
  left out. Files are written completely or not at all.
- **Import**: **Import playlists…** (on My Playlists or in **Settings → Playlists**) reads a
  StreamShelf playlist file of up to 10 MB and shows a preview before changing anything: each
  playlist's channels, how many are in your sources, and what was skipped and why. A playlist
  with the same name as one of yours can be **merged** into it (only missing channels are added,
  at the end) or **imported as a new playlist** ("Name (2)"). The import happens completely or
  not at all.
- **Privacy**: playlist files contain the channels' stream addresses, so share them only with
  people you trust. Addresses in a file you import may be unsafe, unavailable or not allowed for
  you to use: importing never contacts them, checks them or plays them until you ask. Logs
  record counts and file names only, never playlist names, channel names, addresses or folders.

## Keyboard shortcuts

Press **F1** anywhere, or **?** outside a text field, to see every shortcut. **Ctrl+1** to
**Ctrl+9** open the sidebar pages in order (Home … Help) and move focus to the page heading;
**Ctrl+F** searches channels. Single-letter keys don't work while you type in a text field. Focus
is always visible, and the app follows Windows high contrast and text size up to 200%.

## Diagnostics

**Settings → About & diagnostics → Save diagnostics report…** saves a text file with the app,
schema and Windows versions, counts of sources, channels and playlists, the last check summaries
and recent log lines. It has no stream addresses, file paths, or channel, playlist or source
names; read it before you send it to anyone. **Open log folder** shows the log files. The
recovery screen offers the same report when the data can't be read.

## Spec Kit scripts

The Spec Kit commands run PowerShell scripts in `.specify/scripts/powershell/`. If Windows blocks
them with an execution-policy error, run them as
`powershell -NoProfile -ExecutionPolicy Bypass -File .specify/scripts/powershell/<script>.ps1`,
which affects only that one process.

## Local data

All data is stored locally:

- Database: `%APPDATA%\dev.streamshelf.desktop\streamshelf.db` (schema version 6, which adds
  playlists; older databases are upgraded at launch and keep their data)
- Backups: `%APPDATA%\dev.streamshelf.desktop\backups\`. Before a schema upgrade the database
  is copied there and checked; the 3 newest copies are kept.
- Logs: `%LOCALAPPDATA%\dev.streamshelf.desktop\logs\`. `StreamShelf.log` is the current file;
  when it reaches 1 MB it is renamed with the date and a new one starts. The 4 most recent older
  files are kept (about 5 MB in all). Logs name servers by host only, never full addresses.

The exact data folder is shown in **Settings → About & diagnostics**.

To reset all local data, quit the app and delete the `%APPDATA%\dev.streamshelf.desktop\`
folder, or uninstall with **Delete the application data** ticked. The app recreates the folder on
the next launch.

## Troubleshooting

- **"StreamShelf can't read its data" screen**: the database file is damaged. Nothing is deleted.
  **Restore the latest backup** uses the copy made before the last upgrade; **Start with empty
  data** starts again and keeps the damaged file in the data folder under a new name. **Open the
  data folder** and **Save diagnostics report…** help when asking for support.
- **Data from a newer version**: the app says it needs a newer version and changes nothing.
  Install that version again.
- **"Windows protected your PC"**: the installer isn't signed yet; see
  [Signing and checksum](#signing-and-checksum).
- **A stream won't play** or **a source won't load**: the app says why; Help → Troubleshooting
  explains each message.
- **`link.exe` not found when building**: install the Visual Studio Build Tools C++ workload and
  open a new terminal.
- **Port 1420 in use**: another `tauri dev`/Vite instance is running; stop it first.

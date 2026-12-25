# StreamShelf release notes

## 1.3.0 (2026-12-25)

### New: more channels play

The built-in player now plays many channels that used to say "This stream's format isn't
supported":

- **MPEG-TS streams** sent over HTTP or HTTPS, often an address with no file name, with H.264
  video and AAC or MP3 sound. They are live: a pause continues from the live point, and a dropped
  stream is reconnected once automatically.
- **Internet radio** sent as MP3 or AAC, shown as Sound only.
- The format is recognised from the stream's first bytes, never from the address. All playback
  still goes through StreamShelf's own gateway with the same safety rules, and stops as soon as
  you close the player or choose another channel.

### Clear labels for channels that can't play here

- A channel whose check finds a format the built-in player can't decode (H.265, MPEG-2 or MPEG-4
  video, a protected transport stream, DASH or FLV) now shows **Working · Can't be played here**
  (or **Unstable · Can't be played here**) instead of a plain Working, and its details give the
  reason. How health is worked out for other channels is unchanged.
- Discover and the channel list show playable channels by default; the new Health choice
  **Can't be played here** lists the others. Home leaves them out.
- Pressing Play on one names the format instead of the generic message. If only the sound can't
  be played (for example AC-3), the picture plays and a note names the sound format.
- Channels checked before 1.3.0 get their label at their next check.

### Upgrading

Installing 1.3.0 over 1.2.0 or an earlier version keeps your sources, channels, playlists,
guides and settings. The first start upgrades the local database and backs it up first. Signing,
checking your download and updating work as for 1.0.0, below.

## 1.2.0 (2026-12-24)

### New: TV guide

StreamShelf can now show what is on **Now** and **Next** for your channels, from XMLTV guides
you add. It comes with no guides.

- **Settings → TV guide**: add a guide from a file or a web address, plain or compressed
  (`.xml.gz`). Each guide shows who provides it, when it was last read and how many channels it
  matched, and can be renamed, refreshed, turned off or removed.
- Channels match by their guide ID (`tvg-id` in the playlist), or else by a name only one guide
  channel has. Matched channels show Now (title, times, progress, time left and description) and
  Next in their details and in the player, and Home shows what is on now. Times are in your
  computer's time zone.
- When a playlist names a guide, its source offers **Add this guide**. Nothing is downloaded
  until you choose it.
- Web guides refresh together with web catalogs, or with **Refresh now**. A failed refresh keeps
  the programmes you have. Only programmes from 6 hours ago to 3 days ahead are kept.
- Guides are only read, never run, and are limited in size (100 MB downloaded, 500 MB unpacked).
  A guide never hides channels or changes their health. Logs show the guide's host only.
- Help has a new **TV guide** section, and a sample guide is in `docs/samples`.

### Upgrading

Installing 1.2.0 over 1.1.1, 1.1.0 or 1.0.0 keeps your sources, channels, playlists and
settings. The first start upgrades the local database and backs it up first. Signing, checking
your download and updating work as for 1.0.0, below.

## 1.1.1 (2026-12-09)

- **New icon.** StreamShelf has its own icon in the taskbar, the Start menu, the title bar and
  the installer, instead of the default one.

Nothing else changed. Installing 1.1.1 over 1.1.0 or 1.0.0 keeps your sources, channels,
playlists and settings.

## 1.1.0 (2026-12-08)

### New: Home

**Home** is now a real start page instead of a placeholder:

- **Continue watching** plays the last channel you played again. Without history, a **Featured**
  channel that worked at its last check is shown.
- A status line says how many channels you have, when they were last checked, and offers
  **Check now** (or shows a running check, with **Stop**).
- Rows for **Recently Played**, **My Playlists**, **News**, **Movies**, **Sports**, **Music**,
  **Kids** and **Recently added**, each with **See all**. Genre rows only list channels that
  worked at their last check.
- With no sources, Home explains how to add one; with every source turned off, it says so.
- Keyboard: Tab reaches each row once and the arrow keys move inside it. Home reads only what
  is stored on your computer.

### Fixes

- Streams that store their video as byte ranges of one large file, such as Apple's HLS
  examples, no longer fail with "This stream's format isn't supported."
- **Recently Played** opens quickly on large libraries (it could take seconds with tens of
  thousands of channels).
- The sidebar no longer keeps saying "All channels were checked recently." after you add,
  update, turn on or off, or remove a source.
- The focus ring around the sidebar's current page is no longer covered by its red marker.
- Help → About this version says where new versions are published.

Signing, checking your download and updating work as for 1.0.0, below. Installing 1.1.0 over
1.0.0 keeps your sources, channels, playlists and settings.

## 1.0.0 (2026-12-08)

The first public release of StreamShelf: a Windows app for keeping, checking and playing free,
legally available TV channels from playlists you choose. It comes with no channels and no catalog
turned on; you add your own sources.

### What's in it

- **Sources.** Add M3U playlists from a file or a web address. An import report shows what was
  added, updated, removed and skipped, and why. Sources can be renamed, turned off (their
  channels are kept), updated or refreshed, and removed. Each source shows who provides it, and
  a **Terms** button when the provider publishes terms of use.
- **Channel checks.** StreamShelf checks channels in the background and labels each one
  **Working**, **Unstable**, **Not working** or **Not checked yet**, with the reason. A stream
  counts as working only when playable media was found. Checks survive sleep and network
  changes, and stop cleanly when you go offline.
- **Discovery.** Search and filter by country, language, genre and health in **Discover**, or
  browse **Countries**, **Languages** and **Genres**. Channel logos are optional.
- **Playback.** Play HLS streams and common video files in the built-in player, with keyboard
  control. When a stream can't play, the player says why, including "The stream couldn't be
  reached." for a server that can't be found. **Recently Played** lists what you played, only
  on this device, and only while **Keep playback history** is on.
- **Playlists.** Make playlists, reorder them by dragging or with the keyboard, and keep entries
  even when their source is removed. Export one or all playlists as a StreamShelf file or as
  M3U, and import them with a preview first.
- **Reliability.** The data is backed up automatically before an upgrade. If it is damaged,
  a recovery screen offers to restore the latest backup or start empty, and deletes nothing.
  Settings that control checks have safe limits.
- **Diagnostics.** **Settings → About & diagnostics** can save a diagnostics report that has
  no stream addresses, file paths or names, and open the log folder. Logs rotate and keep their
  size in check.
- **Keyboard and accessibility.** Ctrl+1 to Ctrl+9 open each page, F1 or ? shows every
  shortcut, focus is visible everywhere, and the app follows Windows high contrast and text
  size up to 200%.
- **Help.** A Help page, readable offline, covers getting started, sources, health labels,
  playing, playlists and files, shortcuts, privacy, legal and usage, and troubleshooting.

### Installing

The installer installs StreamShelf for the current user, with no administrator rights.
Uninstalling keeps your data unless you choose to remove it. Installing a newer version over an
older one keeps your sources, channels, playlists and settings.

### Privacy

Everything stays on your computer. There is no account and no telemetry. StreamShelf goes online
only to read the catalogs you added, check and play their channels, and download logos while that
setting is on.

### Signing status

This version of StreamShelf is **not code-signed** yet. The installer works the same way; Windows
just can't tell who made it.

When you run the installer, Windows SmartScreen may show **"Windows protected your PC"**. To go on:

1. Select **More info**.
2. Check that the file is the one you downloaded (see below).
3. Select **Run anyway**.

### Check your download

Each installer is published with a `.sha256` file. To check that your copy is complete and
unchanged, open PowerShell in the folder that holds the installer and run:

```powershell
Get-FileHash -Algorithm SHA256 .\StreamShelf_<version>_x64-setup.exe
```

Compare the `Hash` it prints with the text in the `.sha256` file. Case doesn't matter. If they
differ, don't run the installer; download it again.

### Updates

StreamShelf doesn't check for updates and never contacts anything to do so. Releases are
published on the [Releases page](https://github.com/edypaul/stream_shelf_desktop/releases) of the StreamShelf repository on GitHub, each with its
installer, its `.sha256` file and these notes. To update, download the newer installer from there
and run it: it installs over the old version and keeps your sources, channels, playlists and
settings.

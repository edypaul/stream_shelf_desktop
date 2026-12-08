# StreamShelf release notes

## 1.0.0 (not yet released)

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

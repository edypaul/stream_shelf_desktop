# StreamShelf release notes

## Unreleased

The first public release (1.0.0) is being prepared. Its full notes will be written here before it
is published.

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

StreamShelf doesn't check for updates and never contacts anything to do so. To update, download
the newer installer from the place where StreamShelf releases are published and run it: it
installs over the old version and keeps your sources, channels, playlists and settings. The
address of that place will be given here with the first public release.

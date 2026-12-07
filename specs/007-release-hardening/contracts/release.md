# Release Contract: Release Hardening (007)

How a release is built, what it contains and what it promises (research.md R1–R3).

## Installer configuration (`src-tauri/tauri.conf.json`)

```json
"bundle": {
  "active": true,
  "targets": ["nsis"],
  "windows": {
    "allowDowngrades": false,
    "nsis": { "installMode": "currentUser" }
  }
}
```

The version comes from `tauri.conf.json` `version`, kept equal to `package.json` and
`Cargo.toml`. The first release is **1.0.0**.

## Artifacts

| File | Content |
|---|---|
| `StreamShelf_<version>_x64-setup.exe` | NSIS installer (current user, no elevation) |
| `StreamShelf_<version>_x64-setup.exe.sha256` | SHA-256 of the installer, lowercase hex followed by two spaces and the file name |
| `RELEASE_NOTES.md` section for the version | What changed, the signing status, how to check the checksum, the SmartScreen note |

Build steps live in `docs/RELEASE.md`: `npm run tauri build`, then
`Get-FileHash -Algorithm SHA256`.

## Promises

| # | Promise | Checked by |
|---|---|---|
| P1 | Installs without an administrator prompt on a standard account | Manual M1 |
| P2 | Installing a newer version keeps `%APPDATA%\dev.streamshelf.desktop` unchanged | Manual M2 |
| P3 | Installing an older version over a newer one is warned about: the installer says a newer version is installed and goes on only by uninstalling it first ("Do not uninstall" is disabled). Data is kept, and the older app refuses data too new for it without changing it | Manual M2 |
| P4 | Uninstall keeps data by default; "Delete the application data" removes `%APPDATA%\dev.streamshelf.desktop` and `%LOCALAPPDATA%\dev.streamshelf.desktop` | Manual M3 |
| P5 | The installer asks to close a running StreamShelf | Manual M1 |
| P6 | This release adds no network traffic. The app still contacts only what earlier phases allow: start-up checks after the first-run notice (which can be turned off), web sources the user added, streams the user plays, and logos when turned on. There is no update check and no telemetry | Manual M1 (log), existing tests |

## Signing

The first release is unsigned. Signing is added later through `bundle.windows.signCommand`, with no
code change. Until then, the release notes and Help → About this version explain SmartScreen and
the checksum.

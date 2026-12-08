# Making a release

How to build, check and publish a StreamShelf installer for Windows. The installer settings and
what a release promises are in
[specs/007-release-hardening/contracts/release.md](../specs/007-release-hardening/contracts/release.md).

## 1. Set the version

The version must be the same in three files:

- `package.json` (`version`)
- `src-tauri/Cargo.toml` (`[package] version`)
- `src-tauri/tauri.conf.json` (`version`)

`cargo test --test release_config` fails if they differ. A version must be higher than the last
one published. The installer warns when a newer version is installed and installs an older one
only after uninstalling the newer one.

## 2. Run the quality gate

Run the automated gate in
[specs/007-release-hardening/quickstart.md](../specs/007-release-hardening/quickstart.md#automated-quality-gate).
Every step must pass.

## 3. Build the installer

From the repository root:

```powershell
npm run tauri build
```

The installer is written to:

```text
src-tauri\target\release\bundle\nsis\StreamShelf_<version>_x64-setup.exe
```

It installs for the current user only, under `%LOCALAPPDATA%\Programs`, with no administrator
prompt. A clean build takes several minutes and needs a few GB of free disk space for
`src-tauri\target`.

## 4. Make the checksum file

```powershell
$exe = (Resolve-Path "src-tauri\target\release\bundle\nsis\StreamShelf_<version>_x64-setup.exe").Path
$hash = (Get-FileHash -Algorithm SHA256 $exe).Hash.ToLower()
$name = Split-Path $exe -Leaf
[IO.File]::WriteAllText("$exe.sha256", "$hash  $name`n")
```

The file holds one line: the lowercase hex hash, two spaces, then the installer's file name. It
matches the format of `sha256sum`.

## 5. Test the installer

Before publishing, run the manual scenarios M1–M3 in
[specs/007-release-hardening/quickstart.md](../specs/007-release-hardening/quickstart.md#manual-scenarios)
on a standard (non-administrator) Windows account:

- M1: fresh install, a second run while the app is open, a second start;
- M2: upgrade over data, then run the older installer (it must warn and offer only "Uninstall
  before installing");
- M3: uninstall keeping data, then uninstall with "Delete the application data" ticked.

Back up `%APPDATA%\dev.streamshelf.desktop` first.

## 6. Publish

Releases are published on the repository's **Releases** page on GitHub. Create a release with the
tag `v<version>` (for example `v1.0.0`) on the commit the installer was built from, and attach
three things together:

- `StreamShelf_<version>_x64-setup.exe`
- `StreamShelf_<version>_x64-setup.exe.sha256`
- the section for this version from [RELEASE_NOTES.md](../RELEASE_NOTES.md)

Use the version's section from the release notes as the release description. The app has no
update check: users find new versions on the Releases page, which the release notes, the README
and Help → About this version point to.

## Signing

The first release is **unsigned**. Windows SmartScreen will show "Windows protected your PC" the
first time someone runs it; the release notes explain More info → Run anyway and how to compare
the checksum.

Signing is added later with no code change. Set `bundle.windows.signCommand` in
`src-tauri/tauri.conf.json` to the command of the signing service, for example:

```json
"windows": {
  "signCommand": "<signing tool> sign <options> %1"
}
```

Tauri runs it on the app and on the installer, with `%1` replaced by the file to sign. Keep
certificates and keys out of the repository; the signing tool should read them from its own
secure store.

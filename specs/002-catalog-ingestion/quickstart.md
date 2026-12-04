# Quickstart & Validation: Catalog Ingestion (002)

Prerequisites, toolchain and the `npm run tauri dev` setup are the same as in
[001 quickstart](../001-desktop-foundation/quickstart.md). Sample files used below live in
`docs/samples/` (copies of the test fixtures, research R14). They contain only `example.*`
hosts, so nothing is ever contacted.

## Automated quality gate

Run all of these from the repo root:

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml     # parser, normalizers, import, repos, migration v1→v2
npm run lint && npm run typecheck && npm test && npm run build
git status --short src/lib/bindings                 # must be empty (no binding drift)
```

These are the automated tests that prove the success criteria:

| SC | Test |
|---|---|
| SC-001 | `tests/catalog_import.rs::reference_fixture_matches_expected` |
| SC-002 | `tests/catalog_import.rs::ten_thousand_entries_import_under_5s` |
| SC-003 | `tests/catalog_import.rs::reimport_identical_is_a_noop` |
| SC-004 | `discovery::normalize::name` table test over `fixtures/name_cases.tsv` |
| SC-005 | `tests/catalog_import.rs::rejected_update_leaves_catalog_unchanged` |
| SC-006 | `tests/catalog_import.rs::logs_contain_no_urls_or_paths` |
| SC-007 | `tests/catalog_import.rs::removing_source_keeps_playlist_entries` |

## Large sample files (for C4 and C10)

Run this in PowerShell from the repo root. It writes 10,000, 50,000 and 50,001 synthetic entries to your
Temp folder:

```powershell
foreach ($n in 10000, 50000, 50001) {
  $lines = [System.Collections.Generic.List[string]]::new(); $lines.Add('#EXTM3U')
  for ($i = 1; $i -le $n; $i++) {
    $lines.Add("#EXTINF:-1 tvg-country=`"US`" group-title=`"News`",Channel $i HD")
    $lines.Add("https://stream$i.example.com/live.m3u8")
  }
  [IO.File]::WriteAllLines("$env:TEMP\streamshelf_$n.m3u", $lines)
}
```

## Manual scenarios (run on Windows; record the results in `validation.md`)

Start each scenario with `npm run tauri dev`, then go to **Settings → Sources**.

| # | Scenario | Steps | Expected | Covers |
|---|---|---|---|---|
| C1 | Empty state | Fresh data folder | The empty-state text is shown, and only **Add playlist file…** is available | FR-021 |
| C2 | Import reference file | Add → leave the name empty → choose `docs/samples/catalog_reference.m3u` | The report matches `catalog_reference.expected.json` (added, combined and skipped by reason). The row shows the name "catalog_reference" and the channel count | US1-1/2, SC-001 |
| C3 | Cancel picker | Add → Choose file… → close the picker | Nothing changes and no message is shown | US1-4 |
| C4 | Rejected files | Import `docs/samples/not_a_playlist.bin` (rename it to `.m3u`), an empty `.m3u`, and `%TEMP%\streamshelf_50001.m3u` | The specific rejection message appears each time, and no source is added | US1-3, FR-003 |
| C5 | Clean names and details | View channels on the reference source | The names, badges, notes, country, languages and genres match the fixture expectations. Opening a channel shows its original name and stream host but never a full URL. Each row says "Not checked yet" and has no Play control | US2, FR-009, FR-028 |
| C6 | Update from identical file | Update from file… → pick the same file | 0 added · 0 updated · 0 removed | US3-1, SC-003 |
| C7 | Update from v2 | Update from file… → `docs/samples/catalog_reference_v2.m3u` | 2 added · 1 updated · 1 removed | US3-2 |
| C8 | Switch off and on | Turn the switch off, then on | When off, the row reads "Off: channels kept" and View channels is disabled. When on, the count is restored with no re-import | US3-4 |
| C9 | Remove | Remove → Cancel, then Remove → Remove | Cancel leaves everything unchanged. Confirming removes the row | US3-5 |
| C10 | Performance | Import `%TEMP%\streamshelf_10000.m3u` and switch to Home and back while it runs. Then import the 50,000 file and scroll its channel list | The import finishes in under 5 s and navigation keeps responding. The 50,000-channel list opens in under 1 s and scrolls smoothly | SC-002, SC-008, FR-010 |
| C11 | Logs | Open `%LOCALAPPDATA%\dev.streamshelf.desktop\logs\` | Only counts, reasons and hosts appear. There are no full URLs, query strings or folder paths | SC-006, FR-030 |
| C12 | Upgrade from Phase 1 | With a Phase 1 data folder that has changed settings, run the Phase 2 build | The app opens normally, settings are kept, and About shows schema version 2/2 | data-model migration |
| C13 | Keyboard and screen reader | Use Tab, Enter and Escape through Add, rename, the switch, Remove and the channel list, with Narrator on | Every control is reachable and labelled, and the import result is announced | FR-031 |
| C14 | Rename | Rename a source to an empty name, then to 81 characters, then to "My news" | The first two show an inline error and are not saved. "My news" is saved | FR-022 |

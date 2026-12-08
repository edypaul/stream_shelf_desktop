# Data Model: Release Hardening (007)

**No schema change.** The schema stays at version 6. Every change below lives in files beside the
database or in the typed bridge.

## Files in the data folder

The data folder is `%APPDATA%\dev.streamshelf.desktop`.

| File | Written by | Rules |
|---|---|---|
| `streamshelf.db` (+ `-wal`, `-shm`) | the app | Unchanged |
| `backups/streamshelf-v<from>-<yyyyMMdd-HHmmss>.db` | `db::backup`, before a data upgrade (research.md R4) | A complete copy made with `VACUUM INTO`, checked with `quick_check` before the upgrade starts. `<from>` is the version it holds; the time is local time. At most **3** are kept, newest by name (FR-008). The app never writes to them after creating them |
| `streamshelf.damaged-<yyyyMMdd-HHmmss>.db` (+ `-wal`, `-shm`, `-journal` if present) | `db::recovery`, when the user restores or starts empty (R5) | The user's unreadable file, moved aside unchanged. Never deleted by the app (FR-009) |

The log folder (`%LOCALAPPDATA%\dev.streamshelf.desktop\logs`) holds the active log plus at most
4 rotated files of 1 MB (R8).

## Backup

- **Created when**: an existing store (user version ≥ 1, after the header, version and integrity
  checks) has pending migrations.
- **Fields** (from the file name): `schemaVersion` (`<from>`), `createdAt` (from the time).
- **Validation**:
  - If writing it or checking it fails, the upgrade is not run. The store state becomes
    `error` with code `backup_failed` and the partial file is deleted.
  - Pruning runs only after the upgrade succeeds.
- **Ordering**: newest first by the time in the name (then the counter), not by the name as
  text, because `v10` sorts before `v9` as text and a restored older store can be upgraded
  again later. Two backups made in the same second get a counter: `…-<yyyyMMdd-HHmmss>-1.db`.

## Data store state (changed `AppStatus.dataStore`)

```text
DataStoreState =
  | { state: "ready" }
  | { state: "error", code: DataStoreErrorCode, message: string, recovery: Recovery }

DataStoreErrorCode = data_store_corrupt | data_store_too_new | data_dir_unwritable
                   | migration_failed | backup_failed          # + backup_failed

Recovery {
  canRestore: boolean          # a backup passes quick_check when the screen is built (checked again when chosen)
  latestBackupAt: string|null  # ISO time of the newest backup
  canStartEmpty: boolean       # only for data_store_corrupt
  canOpenFolder: boolean       # false only when the folder can't be resolved
}
```

| Code | Message (plain language) | canRestore | canStartEmpty |
|---|---|---|---|
| `data_store_corrupt` | "StreamShelf can't read its data. The file may be damaged. Nothing has been deleted." | when a readable backup exists | yes |
| `data_store_too_new` | Existing text: needs a newer version | no | no |
| `migration_failed` | Existing text: data left unchanged | no | no |
| `backup_failed` | "StreamShelf couldn't make a backup before updating your data, so it didn't update it. Free some disk space and start StreamShelf again." | no | no |
| `data_dir_unwritable` | Existing text | no | no |

### Recovery actions (state transitions)

```text
error(corrupt) --restore_latest--> move damaged aside → copy newest readable backup in → restart
error(corrupt) --restore_latest, no readable backup--> stays error; message "No backup could be read." canRestore=false
error(corrupt) --start_empty-->    move damaged aside → restart (a new empty store is created)
error(any)     --open_folder-->    no change
error(any)     --quit-->           app exits
```

A restored backup at an older version is upgraded on the next start like any older store, which
makes a fresh backup first.

## RecentEntry (changed)

| Field | Before | After |
|---|---|---|
| `streamKey: string` | the normalized stream address | **removed** |
| `id: string` | – | `re_` + first 32 hex of SHA-256(stream key); stable, computed on read (R13) |

Other fields are unchanged.

## SourceSummary (changed)

| Field | Type | Source |
|---|---|---|
| `attribution` | `string \| null` | `sources.attribution`, trimmed; null when empty or when it is the app's own wording for a source the user added ("User-provided", "Imported from <file>"), which the row shows as "Added by you" |
| `hasTerms` | `boolean` | `sources.terms_url` is an http(s) address |
| `termsHost` | `string \| null` | host of `terms_url`, for the button's accessible name |

The terms address itself never crosses the bridge (R16).

## PlaybackFailure (changed)

`unsupported | protected | refused | not_found | blocked_address | no_answer | stream_stopped |
offline` **+ `unreachable`**. The log code is `unreachable` (R12).

## Scan results across gaps (behaviour, no new fields)

| Situation | Held results | Outcome |
|---|---|---|
| 20 network failures in a row on ≥ 3 hosts, probe says online | committed | scan continues |
| 20 network failures in a row on ≥ 3 hosts, probe says offline | dropped; channels keep their stored health | scan ends `offline` |
| One check spanned a suspend (wall clock > timeout + 30 s) | that result dropped; probe runs | as the two rows above |

## Diagnostics report (output only)

Not stored by the app. Format and sections: [contracts/diagnostics-report.md](contracts/diagnostics-report.md).

## Shortcut (frontend only)

```text
Shortcut {
  keys: string[]          # display form, e.g. ["Ctrl", "1"]
  area: "Anywhere" | "Player" | "Playlist" | "Lists" | "Dialogs"
  action: string          # "Open Home"
  inTextFields: boolean   # false for single-key shortcuts
}
```

One list in `src/lib/shortcuts.ts` drives both the handler and the help dialog (R11).

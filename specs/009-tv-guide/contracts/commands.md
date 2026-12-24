# Command Contract: TV Guide (009)

Types are in [../data-model.md](../data-model.md). Adding, updating, refreshing and removing a
guide take the import lock (the same one catalogs use): while one runs, others answer `busy`
("Another import is still running…"). Renaming and turning a guide on or off are instant edits
and don't wait for it.

## Guide sources

| Command | Returns | Notes |
|---|---|---|
| `list_guides()` | `GuideSummary[]` | ordered by `added_at` (precedence order) |
| `add_guide_from_file(name?)` | `GuideOutcome` | native file picker in Rust (`.xml`, `.xmltv`, `.gz`); `cancelled` when closed |
| `update_guide_from_file(guideId)` | `GuideOutcome` | file guides only; picker as above |
| `add_guide_from_url(url, name?)` | `GuideOutcome` | catalog address rules; `already_added` for the same normalized address |
| `add_guide_from_source(sourceId)` | `GuideOutcome` | the source's playlist guide address (R10); `not_found` when it has none |
| `refresh_guide(guideId)` | `GuideOutcome` | web guides only; `not_modified` when the server says so |
| `rename_guide(guideId, name)` | `GuideSummary` | 1–80 characters |
| `set_guide_enabled(guideId, enabled)` | `GuideSummary` | |
| `remove_guide(guideId)` | `void` | deletes its channels and programmes |

`GuideOutcome` (tagged by `status`): `cancelled`; `read` with `guide: GuideSummary` and
`report: GuideReport`; `not_modified` with `guide`; `refused` with `reason: GuideError` and a
plain `message`. A refusal stores nothing and leaves an existing guide's data unchanged
(FR-009); for an existing guide it records `last_error`.

## Now and Next

`get_now_next(channelId) → NowNext`. Read-only, contacts nothing, under 20 ms with the largest
allowed guide (R8). An unknown channel returns `match: none`.

## During checks

`start_scan` (unchanged signature): after catalogs, turned-on web guides older than 12 hours are
refreshed (R9). Failures are recorded on the guide; the check goes on.

## Logs

`guide read kind=<file|web> host=<host|-> channels=<n> programmes=<n> matched=<n> ms=<n>`,
`guide refused reason=<code> host=<host|->`, `guide refresh not modified host=<host>`. Never a
full address, path, guide name or programme text.

## Unchanged

Capabilities stay `core:default` and `log:default`; the file picker opens in Rust.

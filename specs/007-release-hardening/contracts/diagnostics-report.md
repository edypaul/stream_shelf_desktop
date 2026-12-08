# Diagnostics Report Format (007)

Plain UTF-8 text with LF line endings, at most about 100 KB. Sections are in this order. Values in
`<…>` are filled in; nothing else in the file comes from the user's library.

```text
StreamShelf diagnostics report
Created: <ISO time, UTC>
This report contains no channel, playlist or source names, stream addresses or folders.

== App ==
Version: <app version>
Data version: <schema> (supports up to <supported>)
Data store: ready | error (<code>)
Windows: <product name> <display version> (build <build>)

== Library ==
Sources: <n> (<on> on, <off> off; <file> files, <web> web)
Channels: <n> (<primary> shown in Discover)
Health: <healthy> working, <degraded> unstable, <unavailable> not working, <unknown> not checked
Playlists: <n>, entries: <n> (<connected> in your sources)
Recently Played: <n> (history <on|off>)
Backups: <n> (newest v<N>, <date>)

== Settings ==
Check on start: <yes|no>; freshness: <h> h; concurrent checks: <n>; timeout: <s> s
Show logos: <yes|no>; keep history: <yes|no>

== Recent scans (newest first, up to 5) ==
<start time>  <trigger>  <outcome>  checked=<n> working=<n> unstable=<n> not_working=<n>  <duration>

== Log (last 200 lines, filtered) ==
<redacted log lines>
```

## Redaction rules (research.md R7)

Applied to every log line, in this order:

| Pattern | Becomes |
|---|---|
| `scheme://anything` up to whitespace | the host, or `[address]` if there is none |
| `X:\…` or `\\server\share\…` paths | `*.<ext>` of the file, or `[folder]` when there is none (a file name can be a source or playlist name) |
| `file=<anything>.<ext>` | `file=*.<ext>` |
| Text in `"…"`, `'…'` or `“…”` | `"…"` |
| A line longer than 500 characters | the first 500 characters + `…` |

## Guarantees (tested)

- A report built from a library seeded with known channel, playlist and source names, stream
  addresses with queries, and Windows folders contains none of them (SC-004).
- The counts match the database.
- A report can be built while a scan runs and while the data store is in an error state; then
  the Library and Scans sections say "Not available".

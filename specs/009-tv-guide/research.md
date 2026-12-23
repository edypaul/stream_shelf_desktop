# Research: TV Guide (009)

Decisions for [spec.md](spec.md). Each records what was chosen, why, and what was rejected.

## R1 — Reading XMLTV: a streaming parser, no document type handling

- **Decision**: parse guides with **`quick-xml`** (new dependency) as a pull parser over a
  `BufRead`, one event at a time. A `DOCTYPE` that defines anything (an internal subset, `[...]`) refuses the
  file; a plain one such as `<!DOCTYPE tv SYSTEM "xmltv.dtd">`, which most real guides carry, is
  accepted, and the DTD it names is never fetched. Only the five predefined XML entities and
  numeric character references are unescaped; any other entity reference refuses the file.
  Nesting deeper than 16 levels refuses the file. Nothing the file names (icons, URLs) is fetched.
- **Rationale**: a 500 MB guide can't be loaded as a tree; `roxmltree` (already used for DASH
  manifests) builds a whole document in memory. `quick-xml` never resolves external entities or
  expands DTD entities itself, so "billion laughs" and XXE are refused by construction, and the
  explicit `DOCTYPE` refusal makes that a tested rule (FR-003, SC-004).
- **Alternatives**: `roxmltree` (whole document in memory); `xml-rs` (slower, more allocation);
  a hand-written parser (needless risk).

## R2 — Compression and size limits

- **Decision**: a guide is gzip when its first two bytes are `1f 8b` (regardless of file name or
  `Content-Type`); it is then read through **`flate2`** (new dependency, pure-Rust backend). Both
  plain and decompressed bytes pass through a counting reader that stops with "The guide is larger
  than 500 MB when unpacked" at 500 MB. Downloads use the existing `fetch_bounded` with a
  100 MB cap ("The guide is larger than 100 MB"); a file over 100 MB on disk is refused before
  reading. Counters stop the read at 20,000 `<channel>` or 1,000,000 `<programme>` elements.
- **Rationale**: the limits from FR-002 are enforced while streaming, so memory and disk stay
  bounded however large or hostile the file is; a gzip bomb stops at 500 MB of output.
- **Alternatives**: trusting `Content-Encoding` or `.gz` names (often wrong); reqwest's own
  decompression (disabled on purpose in Phase 3).

## R3 — Download into memory, parse from memory

- **Decision**: web guides are downloaded with `fetch_bounded` into one buffer (≤ 100 MB), then
  parsed from it; file guides are read from disk through a buffered reader. Conditional requests
  (`If-None-Match`, `If-Modified-Since`) work as for catalogs.
- **Rationale**: reuses the audited fetch path (address rules, redirects re-checked, timeouts,
  host gates, host-only logs) with no new temp files to clean up. A 100 MB peak is acceptable for a
  desktop app and only while reading.
- **Alternatives**: streaming the response into the parser (would need a new fetch path) or a
  temp file (cleanup and disk-full handling for little gain).

## R4 — Storage: migration 0007, three tables, all-or-nothing replace

- **Decision**: migration `0007_tv_guide` (schema v7; the 007 pre-upgrade backup applies) adds
  `guide_sources`, `guide_channels` and `programmes` (data-model.md), plus `sources.guide_url`
  for the playlist's guide address. A read writes into one transaction: delete the guide's
  channels and programmes, insert the new ones, update the source row. A failed read rolls back,
  leaving the previous data (FR-009).
- **Rationale**: one transaction gives FR-009 for free; separate tables keep guides independent of
  catalog sources (a guide can serve channels from several sources).
- **Alternatives**: reusing `sources` with a new format (mixes two different lifecycles and
  reports); storing programmes as JSON (no indexed lookups).

## R5 — Time window and pruning

- **Decision**: programmes are kept when `end > now − 6 h` and `start < now + 72 h`, judged at
  read time. Expired programmes (`end < now − 6 h`) are deleted at startup and after every read.
  Times are stored as UTC RFC 3339 strings with milliseconds, like every other timestamp in the
  database.
- **Rationale**: FR-010; storage stays proportional to channels × three days.

## R6 — XMLTV times

- **Decision**: parse `YYYYMMDDhhmmss` with an optional `±hhmm` offset (also accepting the
  shorter `YYYYMMDDhhmm` forms XMLTV allows). No offset means UTC and is counted in the report.
  Invalid times skip the programme ("Invalid time"). A programme whose end is not after its start
  is skipped. A missing `stop` takes the next programme's `start` on the same guide channel
  (after sorting); the last one has no end and is shown without time left (FR-012).
- **Rationale**: storing absolute UTC moments makes daylight-saving changes in the guide a
  non-issue; the interface formats them in the computer's local time with `Intl.DateTimeFormat`,
  which applies the local daylight-saving rules (SC-005).

## R7 — Matching (spec Clarifications)

- **Decision**: per channel, at lookup time:
  1. **ID**: `lower(channels.epg_id)` against `guide_channels.id_key` (`lower(id)`), in turned-on
     guides.
  2. **Name**, only when step 1 found nothing in any guide: `name_key` of the channel's name
     against `guide_channels.name_key`, where `name_key` keeps only lowercase letters and digits
     (Unicode-aware; spaces and punctuation removed). A guide whose `name_key` occurs on two or
     more of its channels gives no name match for that key (`guide_channels.name_unique = 0`).
  3. Among matching guides, the one with the earliest `added_at` that has a programme covering
     the moment wins; others fill gaps (spec Edge Cases).
- **Rationale**: matching only one channel at a time (details, player, hero) keeps it a few
  indexed lookups; nothing per channel has to be stored or refreshed when sources change, and
  Discover's queries are untouched (FR-018, SC-003).
- **Alternatives**: a stored channel→guide map refreshed after every import and guide read (more
  moving parts, stale between events).

## R8 — Now and Next lookup

- **Decision**: one command, `get_now_next(channelId)`, returns `NowNext` (data-model.md): the
  current programme (if any), the next one, the match kind and the guide's name. Queries use the
  index `programmes (guide_channel_id, start_at)`: Now is the last programme with
  `start_at <= now` whose end is after now (or unknown); Next is the first with `start_at` after
  Now's start (or after now). Under 20 ms with 20,000 guide channels
  and 1,000,000 programmes (SC-001).
- **Rationale**: the details panel, the player and the Home hero each ask for one channel; no
  bulk lookups are needed because lists show no guide (FR-018a).

## R9 — Refreshing web guides

- **Decision**: at the start of a check, after catalogs, `guides::refresh_due` refreshes turned-on
  web guides last refreshed more than 12 hours ago, one at a time, sharing the catalog import
  lock; the scan status phase reads "Updating catalogs…" as today. **Refresh now** and
  **Update from file…** run the same read. While a guide reads, the import lock makes other
  imports wait, as for catalogs.
- **Rationale**: FR-007; reuses the "updating catalogs" phase rather than adding a new one.

## R10 — Playlist guide addresses

- **Decision**: the M3U parser reads `url-tvg` or `x-tvg-url` from the `#EXTM3U` line (first
  address when several are comma-separated). Import stores it, normalized by the catalog address
  rules, in `sources.guide_url`; an address that fails the rules is dropped. `SourceSummary`
  gains `guideOffer: { host, display } | null` (display = host + path, as for catalogs), set when
  `guide_url` exists and no guide has the same address. **Add this guide** opens a confirmation
  showing the host and path; confirming calls `add_guide_from_source(sourceId)`.
- **Rationale**: the spec's "address filled in" would send the full address to the webview,
  which FR-020 and the catalog rule forbid (it may carry keys). Host and path are what the user
  needs to decide; the backend keeps the address. This refines User Story 3 scenario 2 without
  changing its intent (nothing is fetched before the user confirms).

## R11 — Text from the file

- **Decision**: titles, descriptions and display names are decoded as UTF-8 (other declared
  encodings refuse the file in this version, "Unsupported text encoding"), control characters
  removed, whitespace collapsed, capped (titles 200, descriptions 1,000, names 200 characters);
  the first `<title>` and `<desc>` win (languages are not chosen in this version). The interface
  renders them as plain text only.
- **Rationale**: FR-012 and the untrusted-input rule; UTF-8 covers almost all XMLTV in use.

## R12 — Interface

- **Decision**:
  - Settings gains a **TV guide** section after **Sources**, built like it (rows, add dialogs,
    report view, Refresh now, switch, Remove).
  - The channel detail panel gets a `NowNext` block under the channel's facts; the player shows
    a compact one-line Now (and Next on hover/focus of the info area) in its top bar; the Home
    hero shows the Now line.
  - Each place calls `get_now_next` when shown and again at the Now programme's end (or every
    60 s, whichever comes first); nothing polls while hidden.
  - Progress is a `progressbar` with "25 min left" as text; screen readers get
    "Now: <title>, 20:00 to 21:00, 25 minutes left".
- **Rationale**: FR-014–FR-017, FR-021; the same patterns as existing panels and rows.

## R13 — Dependencies added

- `quick-xml` (streaming XML parser, R1) and `flate2` (gzip, R2). Both are widely used, pure Rust,
  MIT/Apache licensed, and compatible with Tauri 2. No frontend dependency is added.

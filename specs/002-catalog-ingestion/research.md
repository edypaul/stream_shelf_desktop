# Research: Catalog Ingestion (002)

Each item lists the decision, why it was chosen, and the alternatives considered. All
"NEEDS CLARIFICATION" items in the plan are resolved here.

## R1 — M3U parser: hand-written, line based

- **Decision**: Write the M3U/M3U8 reader ourselves in `discovery/m3u.rs`. It works line by line:
  - Strip the UTF-8 BOM and split on `\n`, trimming a trailing `\r`.
  - An `#EXTINF:` line starts a pending entry. Its attribute list is read by a small tokenizer that
    honours double-quoted values, so a `,` or `=` inside quotes does not end an attribute. The
    first unquoted `,` ends the attributes, and the rest of the line is the title.
  - An `#EXTGRP:` line sets the pending entry's group, when it has no `group-title`.
  - Other `#` lines (`#EXTVLCOPT`, `#KODIPROP`, comments) and blank lines are skipped without
    closing the pending entry.
  - The next non-`#` line is the URL. It closes the pending entry, or creates a plain entry if no
    entry is pending.
  - A second `#EXTINF` or the end of the file while an entry is pending records the skip "missing
    stream URL" at the `#EXTINF` line number.
- **Rationale**: The format is small. The existing M3U crates are either unmaintained or don't
  report per-entry line numbers and skip reasons (FR-004). A hand-written reader also keeps full
  control over untrusted input: there is no recursion, no backtracking, and memory is bounded by
  the file limit.
- **Alternatives**:
  - `m3u` crate: abandoned, and has no attribute parsing.
  - `m3u8-rs`: built for HLS media playlists, not IPTV channel lists.

## R2 — File access: the picker is opened from Rust, never from the webview

- **Decision**: Add `tauri-plugin-dialog` and call it **only from Rust**:
  1. The commands `add_source_from_file` and `update_source_from_file` open the native picker with
     `app.dialog().file().add_filter("Playlist", &["m3u", "m3u8"]).blocking_pick_file()`. This runs
     inside an `async` command, which executes off the main thread.
  2. They read the chosen file with `std::fs`.

  No `dialog:*`, `fs:*` or other permission is added to `capabilities/default.json`.
- **Rationale**: This follows Principle II (least privilege, native dialogs).
  - The webview never sends a path, so a compromised or buggy frontend cannot ask Rust to read an
    arbitrary file.
  - The webview gets no new capability at all.
  - Each update is a fresh, explicit pick, so no folder paths are stored (FR-027, spec
    assumptions).
- **Alternatives**:
  - Frontend `open()` dialog plus a path argument: this needs a dialog permission and trusts a
    webview-supplied path.
  - `tauri-plugin-fs` with scopes: grants broader access than needed.

## R3 — Reading untrusted files safely

- **Decision**: Read the file in this order:
  1. Check `metadata().len()` and reject files over 20 MiB.
  2. Read through `Read::take(20 MiB + 1)` and reject if more bytes arrive, in case the file grows
     after the check.
  3. Reject the file as "not a playlist" if the first 8 KiB contain a NUL byte, or if the text has
     neither a `#EXTM3U`/`#EXTINF` line nor any line that parses as an http(s) URL.
  4. Decode with `String::from_utf8_lossy`. Invalid bytes become U+FFFD and are counted in the
     report.
  5. Count entries while parsing, and stop with "too many entries" at 50,001.
- **Rationale**: These rules give bounded memory and bounded time (FR-003), and the binary check
  is cheap.
- **Alternatives**:
  - Encoding detection (`chardetng`): it would add a dependency for a rare case. The spec assumes
    UTF-8.

## R4 — URL validation, stream identity, and redaction

- **Decision**: Use the `url` crate (WHATWG parser) in `discovery/stream_url.rs`.
  - **Accept**: the scheme is `http` or `https`, the URL has a host, it is 2,048 characters or
    fewer, and it has no username or password (otherwise skip with `url_has_credentials`).
  - **Stored `stream_url`**: the trimmed original string, as given (FR-017). It is never shown in
    the UI or written to logs.
  - **`stream_key` (identity)**: the parsed URL serialized after removing the fragment. The parser
    already lowercases the scheme and host, removes default ports, and percent-encodes
    consistently.
  - **Redaction for logs and UI**: `redact(url) -> "https://host"`, which keeps the scheme and
    host only. The UI shows the stream host (FR-028).
- **Rationale**: `url` is the de-facto standard, and it normalizes exactly the parts the spec
  lists. Keeping the original string avoids changing playback behaviour.
- **Alternatives**:
  - Manual string normalization: error-prone with IDNs, IPv6 and percent-encoding.
  - `http::Uri`: does not normalize as much.

**Phase 3 note**: blocking private, loopback and link-local hosts, and checking DNS and redirects
(Principle II, SSRF), apply when the app **fetches** URLs. Phase 2 never fetches, so such URLs
are stored as entries but never contacted. The Phase 3 validator must enforce the block before
any request.

## R5 — Stable identifiers

- **Decision**:
  - **Channel ID**: `"ch_" + first 32 hex chars of SHA-256(source_id + "\n" + stream_key)`. This
    is deterministic (FR-017, SC-003), and collisions are negligible at 128 bits.
  - **Source ID**: `"src_" + UUID v4` (simple form), generated once when the source is added.
  - **Cross-source sameness (FR-019)**: channels from different sources share the same
    `stream_key` value, found through an index.
- **Rationale**: An ID derived from the URL survives re-imports without a lookup table. Including
  the source keeps attribution separate per source.
- **Alternatives**:
  - Random channel IDs plus matching on update: these change if a matching rule changes, and they
    complicate the diff.
  - Using `stream_key` itself as the ID: it would expose the URL in IDs and break separation
    between sources.
- **Dependencies**: `sha2` moves from dev-dependencies to dependencies, and `uuid` (feature
  `v4`) is added.

## R6 — Name cleaning pipeline (FR-011)

- **Decision**: A deterministic function in `discovery/normalize/name.rs`:
  `clean_name(raw, country, languages) -> CleanName { name, quality, notes }`.
  1. **Unicode**: apply NFC with the `unicode-normalization` crate. Tabs become spaces. Remove
     every other Cc control character and these invisible Cf characters: U+00AD, U+200B–U+200F,
     U+202A–U+202E, U+2060–U+2064, U+FEFF.
  2. **Whitespace**: collapse runs of whitespace to one space, then trim. The result is
     `base_original`, which is the fallback.
  3. **Bracketed notes**: a `[...]` or `(...)` group whose content is a known note (case-insensitive
     `Geo-blocked`/`Geo blocked`, `Not 24/7`) moves to `notes`, in canonical spelling and in order.
     A group whose content is only a quality label moves to `quality`. Other bracketed text, such
     as `(East)` or `[Scotland]`, is kept.
  4. **Prefix tag**: a leading tag `XX|`, `|XX|`, `XX:` or `[XX]` (2–3 letters) is removed when it
     equals the entry's country (`UK` counts as GB) or one of its languages.
  5. **Country suffix**: a trailing `(XX)` or `[XX]` is removed under the same condition. A bare
     word such as "Fox US" is never removed.
  6. **Quality**: standalone tokens SD, HD, FHD, UHD, 4K, 480p, 576p, 720p, 1080p and 2160p
     (case-insensitive, word-bounded) are removed and become the badge, unless the token is the
     name's first word ("HD Plus" stays). If there are several, the highest is kept, in this order:
     2160p/4K/UHD > 1080p/FHD > 720p/HD > 576p/480p/SD. The canonical form is uppercase labels and
     lowercase `p`.
  7. **Separators**: strip leading and trailing characters from the set `| - _ : • · * ~ =` and
     whitespace, then collapse whitespace again.
  8. **Fallback**: if the result is empty or contains no letter, use `base_original` with no
     quality and no notes.

  The ≥ 50-name reference table (SC-004) lives in `src-tauri/tests/fixtures/name_cases.tsv` and is
  checked by a table-driven test.
- **Rationale**: This implements every step of product spec §6.3. Using the `regex` crate for
  tokens is safe on untrusted input because it guarantees linear-time matching (no ReDoS).
- **Alternatives**:
  - A configurable rule file: speculative for Phase 2.
  - ML or fuzzy cleaning: not deterministic.

## R7 — Countries and languages: embedded data tables

- **Decision**: Static tables compiled into the binary, with no crate dependency:
  - **`normalize/data/countries.rs`**: the 249 ISO 3166-1 alpha-2 codes with English short names,
    plus the alias `UK → GB`. `tvg-country` is split on `;` and `,`, and the first valid code is
    used (FR-013).
  - **`normalize/data/languages.rs`**: about 185 ISO 639-1 languages. Each row holds the two-letter
    code, the ISO 639-2/T and 639-2/B three-letter codes, and the English name, for example
    `("fr", "fra", "fre", "French")`. Lookup is case-insensitive by any of the three codes or by
    the English name. The stored code is the two-letter code, falling back to the three-letter
    code for languages without one (the table can include a few common ones, such as `yue`
    Cantonese). `tvg-language` is split on `;` and `,`, deduplicated, and order is kept (FR-014).
- **Rationale**: The data is small and stable, it keeps lookups deterministic, and it avoids
  pulling in large or unmaintained crates. Tests check that the tables have no duplicates and
  that every code is well formed.
- **Alternatives**:
  - `isolang`: covers 639-3 but has no 639-2/B codes.
  - `isocountry`: an extra dependency for a 249-row table.
  - `celes`: pulls in serde-heavy extras.

## R8 — Genre mapping (FR-015)

- **Decision**: Split `group-title` (or `#EXTGRP`) on `;`, trim it, lowercase it, and look each
  part up in a synonym table that maps to the fixed set `news | sports | movies | entertainment |
  kids | music | documentary | general | other`. The table follows the category names used by
  large public catalogs:

  | Genre | Category names that map to it |
  |---|---|
  | news | news, business, weather, legislative |
  | sports | sports, sport, outdoor, auto |
  | movies | movies, movie, film, films, classic |
  | entertainment | entertainment, series, comedy, lifestyle, cooking, travel, shop, relax |
  | kids | kids, children, animation, family |
  | music | music |
  | documentary | documentary, science, education, culture |
  | general | general |

  Every other value maps to `other`, also when it sits next to a recognized genre
  (`News;Cooking` gives `news, other`; FR-015). The genres are deduplicated in the order of their first
  appearance. `group_title` keeps the raw text.
- **Rationale**: The mapping is deterministic, easy to extend through a single table, and covered
  by tests.

## R9 — Import pipeline and atomic, diff-based write (FR-006, FR-023)

- **Decision**: The import runs in two stages.
  1. **Parse** (no lock is held): bytes → `ParsedCatalog { channels: Vec<NewChannel> (deduplicated
     by stream_key, first entry wins, languages and genres merged), report counts, skipped details
     (first 200) }`. This step is a pure function, so it is fully unit-testable without a database.
  2. **Apply** (one SQLite transaction, under the DB mutex):
     1. Load the existing `(id, metadata hash)` pairs for the source.
     2. For each parsed channel, insert it if it is new. If it exists and its metadata changed,
        update it and set a new `updated_at`. Otherwise count it as unchanged. Language and genre
        rows are replaced only for changed channels.
     3. Delete the channels that are not in the parsed set. Their `channel_languages`,
        `channel_genres` and `health_checks` rows go with them (`ON DELETE CASCADE`).
        `playlist_channels` has no foreign key, so playlist entries survive (FR-026).
     4. Update the source's `last_imported_at` and `last_report`.
     5. Commit. On any error, roll back.

  Prepared statements are reused across rows. The metadata hash is a SHA-256 of the canonical
  field tuple.
- **Rationale**: One transaction makes the import all-or-nothing (SC-005). Doing the parse outside
  the lock keeps settings commands responsive. SQLite handles 10,000 to 50,000 row upserts in one
  transaction in well under a second, which comfortably meets SC-002 (< 5 s).
- **Alternatives**:
  - Delete all and reinsert: loses `created_at` and health data, and can't report updated or
    unchanged counts.
  - Batches in several transactions: breaks atomicity.

## R10 — Responsiveness (FR-010) and background completion

- **Decision**:
  - The import commands are `async`. Tauri runs them on its async runtime, and the parse and file
    read happen in `tauri::async_runtime::spawn_blocking`, so the UI thread and other commands
    stay free.
  - The frontend `sourcesStore` (Zustand) holds the in-flight state. Navigating away does not
    cancel it.
  - The last report is persisted on the source (`last_report`), so the Sources section shows it
    afterwards.
  - Only one import runs at a time. A second request gets `AppError { code: "busy" }`, and the UI
    disables the import buttons while one is running.
- **Rationale**: This is the simplest design that meets FR-010 and the spec's "navigate away"
  edge case. Progress events are not needed, because a 50,000-entry import takes about a second.
- **Alternatives**:
  - Progress events and cancellation: deferred to the Phase 3 scan lifecycle, where long network
    work makes them necessary.

## R11 — Channel list paging and virtualization (FR-029, SC-008)

- **Decision**:
  - **Command**: `list_source_channels({ sourceId, offset, limit })`, with `limit` capped at 200.
    Results are ordered by `name COLLATE NOCASE, id` and backed by a new index
    `idx_channels_source_name (source_id, name COLLATE NOCASE, id)`.
  - **Frontend**: `@tanstack/react-virtual` renders only the visible rows and fetches 200-row
    pages as the user scrolls.
- **Rationale**: Offset paging over an index is fast at 50,000 rows. Virtualization keeps the DOM
  small.
- **Alternatives**:
  - Load everything: 50,000 DOM rows stutter.
  - Keyset paging: more complex, and the benefit is small at this scale.

## R12 — No provider abstraction yet

- **Decision**: Phase 2 implements a single user-file adapter, so no `Provider` trait is
  introduced.
  - The parser API is `parse_m3u(&str) -> ParsedCatalog`, which is independent of where the text
    came from. Phase 3 can call the same function on downloaded catalog text.
  - `sources.format` already allows `m3u | json | user_m3u`, and Phase 2 writes `user_m3u`.
- **Rationale**: Principle VII says to avoid speculative abstractions. Product spec §6.1's
  provider abstraction becomes necessary in Phase 3, when a second source kind exists. The plan
  records it there.

## R13 — Errors

- **Decision**: Extend `ErrorCode` with the following codes. Each message is plain language and
  safe to display.

  | Code | Use |
  |---|---|
  | `import_rejected` | The whole file was rejected. The message names the reason and the limit, for example "This file is larger than 20 MB." |
  | `not_found` | Unknown source or channel ID. |
  | `busy` | An import is already running. |
  | `validation` | Reused, with the new `field`-less use for invalid source names. |

  The rejection reason is also carried as `ImportRejectReason` (`file_too_large`,
  `too_many_entries`, `not_a_playlist`, `no_valid_entries`, `read_failed`), so tests and the UI
  can tell the reasons apart.

## R14 — Test fixtures

- **Decision**: Fixtures are hand-written and use only `example.com`, `example.org` and
  `example.net` hosts (RFC 2606), so no real stream is referenced (Principle I).

  | File | Purpose |
  |---|---|
  | `src-tauri/tests/fixtures/catalog_reference.m3u` | Every supported attribute and every skip reason, with BOM and CRLF line endings |
  | `catalog_reference.expected.json` | Expected channels and report for the reference fixture (SC-001) |
  | `catalog_reference_v2.m3u` | The reference fixture with 2 entries added, 1 renamed and 1 removed (US3) |
  | `name_cases.tsv` | ≥ 50 name-cleaning cases (SC-004) |
  | `not_a_playlist.bin` | Binary content that must be rejected as "not a playlist" |

  Large inputs (10,000 and 50,001 entries) are generated inside the tests, not committed.
  The same fixtures are copied to `docs/samples/` for manual testing in the quickstart.

## Dependencies added

| Crate / package | Why |
|---|---|
| `tauri-plugin-dialog` 2 | Native file picker, called from Rust only (R2) |
| `url` 2 | URL parsing and normalization (R4) |
| `unicode-normalization` 0.1 | NFC for name cleaning (R6) |
| `regex` 1 | Linear-time token matching in name cleaning (R6) |
| `sha2` (dev → normal) | Channel IDs and metadata hashes (R5, R9) |
| `uuid` 1 (`v4`) | Source IDs (R5) |
| `@tanstack/react-virtual` 3 | Virtualized channel list (R11) |

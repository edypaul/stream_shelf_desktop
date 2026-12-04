# Quickstart & Validation: Discovery Experience (004)

## Automated quality gate

Run these from the repo root. All must pass before the phase is reviewed:

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run check          # lint + typecheck + vitest
npm run build
git status --short src/lib/bindings     # must be empty after cargo test
```

Automated tests use local fixtures and local `wiremock` servers only; none contacts the internet
(research R12). Tauri capabilities must still be only `core:default` and `log:default`.

| Requirement | Covered by |
|---|---|
| SC-002 (page + counts < 150 ms and facets < 300 ms at 50,000; with the 150 ms typing wait, cards within 300 ms) | `tests/discover.rs::fifty_thousand_channels_answer_quickly` |
| SC-004 (exact results, counts, order) | `tests/discover.rs` table-driven cases: search, each filter, combinations, Unknown, facets, every sort |
| SC-006 (once per stream; turned-off sources hidden) | `discover.rs::shared_stream_listed_once`, `turned_off_source_hidden`, primary-recompute tests |
| SC-007 (default health) | `discover.rs::default_health_hides_not_working_and_not_checked` |
| SC-008 (logos off → 0 requests) | `tests/logos.rs::setting_off_makes_no_requests` and the `ChannelLogo` Vitest (no `<img>` when off) |
| SC-009 (logo limits) | `logos.rs`: size cap, SVG/HTML refused, oversized dimensions, private address, redirect to private, LRU cap |
| FR-020c (turning off deletes) | `logos.rs::turning_off_deletes_cache` |
| FR-020d (hosts only in logs) | `logos.rs::logs_contain_hosts_only` |
| Search folding and escaping | `discovery::normalize::fold` and `db::discover` unit tests |
| v3 → v4 upgrade | `tests/migrations.rs::phase3_database_upgrades_to_v4` |
| FR-021 update notice, FR-013 session restore, FR-024 keyboard | Vitest: `DiscoverPage.test.tsx`, `ChannelGrid.test.tsx` |
| FR-016 focus return, FR-017 missing channel | Vitest: `ChannelDetailPanel.test.tsx` |
| Browse pages (FR-018, FR-019) | Vitest: `BrowsePage.test.tsx` |

SC-001 (usability timing) and SC-003 (no freeze while scrolling 50,000 cards) are checked manually
only (S11, S12): jsdom has no layout or frame timing, so an automated test could not measure them.

## Manual test material

- `docs/samples/discover_samples.m3u` (committed; `tests/discover.rs::discover_samples_import_cleanly`
  keeps it valid): 40 entries with known countries (six without), several languages and genres,
  accented and non-Latin names ("Telefé", "Россия 24", "الجزيرة"), quality labels, and three
  entries whose stream also appears in `health_samples.m3u` (duplicate across sources). Ten
  entries, including Telefé, use Apple's public HLS example with a distinct query string, so they
  check as Working without contacting real broadcasters; the rest use `.invalid` hosts (Not
  working).
- `docs/samples/scan_load_10k.m3u` (not committed) for the large-library scenarios: 200
  `http://10.0.x.y/live.m3u8` entries followed by 9,800 `https://chNNNN.invalid/live.m3u8` entries
  (see specs/003-stream-validation-scan/validation.md S6). For S11, also give some entries
  countries and groups so filters have something to narrow.
- For real logos (S10), any catalog the user is allowed to use that includes `tvg-logo`
  addresses.

## Manual scenarios

Run with `npm run tauri dev` on Windows. Record results in `validation.md`.

| # | Scenario | Steps | Expected | Covers |
|---|---|---|---|---|
| S1 | Upgrade | Start on the Phase 3 database | Opens normally; About shows "4 (supports up to 4)"; all sources and health kept | R9 |
| S2 | Discover default | Import discover_samples and health_samples; Check now; open Discover | Only Working and Unstable cards; "N hidden by health filter"; a stream in both sources shows once | FR-001–FR-003, SC-006, SC-007 |
| S3 | Search | Type "telefe", "россия", "news", "24 france", "%", a 250-character string | Each finds the expected channels; accents and case ignored; "news" finds "Euronews"; special input never errors | FR-004, FR-005 |
| S4 | Filters and counts | Country Spain + Mexico, then Genre News; open each filter; choose Unknown country; Clear all | Union within a filter, intersection across; counts match the grid; chips removable; Clear all keeps sort | FR-008–FR-011 |
| S5 | Sorts | Each sort, with Health All | Name A–Z ignoring accents; Country with Unknown last; Recently added newest first; Reliability Working → Unstable → Not checked yet → Not working | FR-012 |
| S6 | Session memory | Search + filters + scroll; open Settings; come back | Same query, results and scroll position | FR-013 |
| S7 | Details | Open a duplicated channel; Check again; Escape | All fields; both sources with attribution; result updates card; focus back on card | FR-014–FR-016 |
| S8 | Update notice | Leave Discover open; Check all anyway | Chips change in place during the scan; at the end "Channel health changed — Update results" appears; grid does not reshuffle until chosen | FR-021 |
| S9 | Browse pages | Countries → Spain; Languages; Genres | Counts of working channels; choosing opens Discover with only that filter | FR-018, FR-019 |
| S10 | Logos | With the setting off, browse (check the log: no `logo` lines); turn it on and browse a catalog with logos; turn it off | Off: placeholders, no requests. On: logos appear for visible cards; log shows `logo fetched host=…` only. Off again: placeholders at once; cache folder emptied | FR-020–FR-020d, SC-008 |
| S11 | Large library | Turn on scan_load_10k (plus samples); search, filter, scroll from top to bottom quickly | First cards within 1 s; cards within 300 ms of typing stopping, filter counts shortly after; no freeze while scrolling | SC-002, SC-003 |
| S12 | Usability timing | Ask someone to find "Telefé" (Working) in the 10k library | Found in under 30 s | SC-001 |
| S13 | Keyboard and Narrator | Ctrl+F, type, Tab to grid, arrows/Home/End/Page keys, Enter, Escape; filters and chips; browse pages | Every control reachable, named and announced; counts announced once per result, not per key | FR-024, FR-025, SC-005 |

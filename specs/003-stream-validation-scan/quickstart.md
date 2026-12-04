# Quickstart & Validation: Stream Validation and Scan Lifecycle (003)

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

The automated tests use only local `wiremock` servers and generated media bytes; none contacts
the internet (research R12).

| Requirement | Covered by |
|---|---|
| SC-001 (reference streams) | `tests/stream_checks.rs`: one test per row of the reason table (research R4) |
| SC-002 (never Working without every stage) | `stream_checks.rs` (an HTML 200 response, an expired segment) and `channel list` filter tests |
| SC-003 (stored health shows at once) | `scan_lifecycle.rs::stored_health_pages_load_quickly` and the scan indicator test (rows render before `start_scan` resolves) |
| Per-check deadline (2 × timeout) | `stream_checks.rs::check_respects_total_deadline` |
| SC-005 (Stop within 5 s) | `tests/scan_lifecycle.rs::stop_ends_within_five_seconds_and_keeps_results` |
| SC-006 (host limits) | `scan_lifecycle.rs::host_never_gets_more_than_two_concurrent_or_closer_than_half_a_second` |
| SC-007 (up-to-date catalog makes no requests) | `scan_lifecycle.rs::nothing_due_means_no_requests` |
| SC-008 (logs) | `scan_lifecycle.rs::logs_contain_no_stream_addresses` |
| SC-009 (offline) | `scan_lifecycle.rs::offline_scan_changes_no_health` |
| SC-010, SC-011 (web catalogs) | `tests/web_catalogs.rs` |
| Address safety | `net` unit tests (address table) and `stream_checks.rs::redirect_to_private_address_is_blocked` |
| v2 → v3 upgrade | `tests/migrations.rs::phase2_database_upgrades_to_v3` |

## Manual test material

During implementation, create `docs/samples/health_samples.m3u` with one entry per line below.
Only the first entry is a real stream: Apple's public HLS example, published for testing players.

| Entry | Address | Expected after a check |
|---|---|---|
| Apple HLS example | `https://devstreaming-cdn.apple.com/videos/streaming/examples/bipbop_4x3/bipbop_4x3_variant.m3u8` | Working (or Unstable on a slow connection) |
| Web page | `https://example.com/` | Not working: Not a video stream |
| Missing file | `https://example.com/missing/stream.m3u8` | Not working: Stream not found or Not a video stream |
| Local network | `http://192.168.1.1/live.m3u8` | Not working: Blocked: local network address (nothing is contacted) |
| Unknown server | `https://stream.invalid/live.m3u8` | Not working: Server not found, "May be temporary" |

For web catalog scenarios you need a catalog at a public https address. For example, put the
contents of `docs/samples/catalog_reference.m3u` in a public GitHub Gist and use its "Raw"
address. Local addresses (`localhost`, `192.168.x.x`) are blocked by design.

## Manual scenarios (Windows; record results in `validation.md`)

Start each one with `npm run tauri dev`.

| # | Scenario | Steps | Expected | Covers |
|---|---|---|---|---|
| S1 | Upgrade | Start the Phase 3 build on your Phase 2 data folder | It opens normally; sources and channels are unchanged and all show "Not checked yet". About shows "3 (supports up to 3)" | Migration |
| S2 | First-scan notice | With Scan on startup on, start the app | Channels show at once. The notice appears; Continue starts the scan, and the indicator shows progress | FR-011, FR-026, US2-1/2 |
| S3 | Honest results | Add `health_samples.m3u`, then Check now | Each entry ends as listed in the table above, with a reason and "Checked … ago". The list shows only the Apple stream by default; the header says 4 hidden | US1, FR-022 |
| S4 | Filters | Switch Show between All, Not working and Not checked yet | The counts and rows match. "M hidden by filter" switches to All | FR-022 |
| S5 | Details and Check again | Open the "Unknown server" channel, then Check again | It shows the reason, "May be temporary", the next check and recent checks; Check again adds a new recent check within twice the Network timeout (20 s by default) | US3-1/2, FR-025 |
| S6 | Responsiveness | Add the 10,000-entry file from Phase 2 and Check now; navigate, scroll and edit settings while it runs | Everything responds normally; the progress count rises | SC-004, FR-019 |
| S7 | Stop | During S6 choose Stop | The scan ends within 5 s; finished results stay; channels that were Checking return to their previous health | SC-005, US2-4 |
| S8 | Nothing due | Right after a complete scan, Check now | "All channels were checked recently." Check all anyway starts a forced scan | FR-014, SC-007 |
| S9 | Offline | Turn off Wi-Fi or Ethernet, then Check now | The scan stops early with "No internet connection — health was not changed"; health is unchanged | FR-017, SC-009 |
| S10 | Settings take effect | Set Maximum concurrent checks to 2 and Network timeout to 5; Check now | The scan runs visibly slower; the timeout applies (the "Unknown server" fails within about 5 s) | FR-028 |
| S11 | Web catalog | Add your Gist "Raw" address | The report matches the file import of the same content; the row shows a Web pill, host and path, and "Refreshed just now" | US4-1, SC-010 |
| S12 | Web catalog errors | Try `http://localhost/x.m3u`, the same Gist address again, and `https://example.com/` | Each is rejected with a clear message (blocked, already added, not a playlist); no source is created | US4-2 |
| S13 | Refresh | Refresh now on the Gist source; then edit the Gist and Refresh now again | "No changes · Refreshed just now" first; then the added/updated/removed counts | US4-4/6 |
| S14 | Logs and keyboard | Open the newest log after S3 to S13; then use Tab, arrows, Enter and Escape with Narrator on through the indicator, notice, filters, Check again and the web dialog | Logs show hosts, counts and reason codes only (no paths or `?` query strings). Every control is reachable, labelled and announced | SC-008, FR-038 |

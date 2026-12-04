# Validation: Stream Validation and Scan Lifecycle (003)

Date: 2026-12-04 · Machine: Windows 10 Home 19045, Rust (MSVC), Node 24

## Automated quality gate (T056)

Re-run after the manual-run fixes M1–M4; counts below are current.

| Check | Result |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --all-targets -- -D warnings` | PASS |
| `cargo test` | PASS — 282 tests: 166 unit, 25 stream checks, 30 scan lifecycle, 10 web catalogs, 5 channel health queries, 17 catalog import, 16 migrations, 7 settings repository, 6 sources repository |
| Bindings unchanged after `cargo test`; no `src-tauri/bindings/` | PASS (42 files in `src/lib/bindings/`, identical before and after) |
| Tauri capabilities | PASS — still only `core:default` and `log:default` |
| `npm run lint` (ESLint + jsx-a11y) | PASS |
| `npm run typecheck` | PASS |
| `npm test` (Vitest) | PASS — 106 tests in 14 files |
| `npm run build` | PASS |

No automated test contacts the internet. Network tests use local `wiremock` servers and
`NetPolicy::for_tests`, which maps fake `*.test` names to the loopback address. Production code
only builds `NetPolicy::strict()`.

Criteria measured by the automated tests (debug build):

| Measure | Target | Test | Result |
|---|---|---|---|
| A check never exceeds 2 × Network timeout (SC-001) | ≤ 2 s at a 1 s timeout | `check_respects_total_deadline` | PASS (asserted < 2.3 s, allowing scheduling slack) |
| HTTP 200 alone is never Working (SC-002) | HTML pages, empty bodies, expired or HTML segments fail | `status_200_alone_is_never_working`, `not_media_for_an_html_page_with_status_200` | PASS |
| Stored health shows quickly (SC-003) | `list_sources` and first page < 250 ms with 10,000 checked channels | `stored_health_pages_load_quickly` | PASS |
| Stop ends the scan (SC-005) | < 5 s, results kept | `stop_ends_within_five_seconds_and_keeps_results` | PASS |
| Per-host politeness (SC-006) | ≤ 2 concurrent, ≥ 0.5 s apart | `host_never_gets_more_than_two_concurrent_or_closer_than_half_a_second` | PASS |
| Nothing due → no requests (SC-007) | 0 requests | `nothing_due_means_no_requests` | PASS |
| No stream or catalog addresses in logs (SC-008) | hosts only | `logs_contain_no_stream_addresses`, `catalog_address_never_logged_or_returned_in_full` | PASS |
| Offline scan changes nothing (SC-009) | health and `last_checked_at` unchanged | `offline_scan_changes_no_health`, `offline_when_recent_working_channels_also_fail`, `blocked_addresses_do_not_hide_a_lost_connection` | PASS |
| Dead servers are not mistaken for offline (FR-017, M3) | scan continues when a recently Working channel answers | `dead_servers_first_are_not_mistaken_for_offline` | PASS |
| Web import equals file import (SC-010) | same report and rows | `adding_reference_catalog_matches_file_import` | PASS |
| Failed refresh keeps channels (SC-011) | rows unchanged, error recorded | `failed_refresh_keeps_channels_and_records_error` | PASS |
| Progress events (FR-018) | gaps 0.9–1.5 s | `progress_events_about_once_per_second` | PASS |

Test-environment notes:

- On Windows, a refused connection to a loopback port is retried for about 2 s before failing.
  `connection_failed` therefore uses a 10 s timeout, so the refusal is reported instead of a
  timeout.
- The test policy allows loopback (the mock servers run there). The blocking of `localhost`,
  `127.0.0.1` and `[::1]` is asserted with `Net::strict()`.

## Accessibility and contrast review (T054, FR-038)

No new theme tokens were needed. All new text uses existing tokens on `bg` / `surface` /
`surface-2`, whose ratios are recorded in `src/styles/index.css`:

| Element | Tokens | Lowest contrast | Meaning without colour |
|---|---|---|---|
| Working chip | `success` text and border | 10.15:1 | `CircleCheck` icon and the word "Working" |
| Unstable chip | `text` with an outlined pill | 14.30:1 | `TriangleAlert` icon and "Unstable" |
| Not working chip and refresh failure line | `danger` | 7.01:1 | `CircleX` / `CircleAlert` icon and words |
| Not checked yet and Checking… chips | `muted` | 6.79:1 | `CircleDashed` / `Loader2` icon and words |
| Reason line, "Checked … ago", totals, indicator text | `text` / `muted` | 6.79:1 | text |
| Progress bar fill | `accent` on `surface-2` (non-text) | 4.05:1 (≥ 3:1) | also "340 of 2,100" as text and `aria-valuetext` |
| Selected filter option | `text`, bold, underlined, on `surface-2` | 14.30:1 | bold and underline, plus `aria-checked` |

Accessible names and roles:

- **Scan indicator**: a region named "Channel checks", reached by Tab after the navigation
  items (tested). It has "Check now", "Check all anyway" and "Stop checking channels", plus a
  `progressbar` named "Checking channels" with value, maximum and value text. A polite live
  region announces the start, the end with counts, and notices. Per-second progress is not
  announced (tested).
- **First-scan notice**: an `alertdialog` titled "Check your channels?" with its description.
  Focus starts on Continue. Escape closes it without saving (tested).
- **Filter**: a `radiogroup` labelled "Show", with a roving tabindex. Arrow keys, Home and End
  move and select (tested). "M hidden by filter" is a button.
- **Rows and detail**: the health chip text is part of the row button's name. The detail panel
  has a "Health" region, a "Check again" button that reads "Checking…" and is disabled while
  running, an inline alert on error, and a polite announcement of the result (tested).
- **Web dialog**: a dialog titled "Add a catalog from the web", described by "Only add catalogs
  you are allowed to use." "Address" is required and "Name (optional)" is not. Errors are
  `role="alert"` and set `aria-invalid` on the address (tested).
- **Source rows**: "File" or "Web" is a text pill; "Refresh now" replaces "Update from file…".

Reduced motion: every spinner (`Loader2`, the refresh icon) and the progress bar width transition
use `motion-safe:` utilities. The global `prefers-reduced-motion` rule in `index.css` also cuts
animations and transitions to 0.01 ms. No other animation was added.

Wording: no new text says "guaranteed", "live" or "online" (asserted for the chip labels).

## Manual scenarios (T057)

Run on Windows 10 Home 19045 with `npm run tauri dev`, 2026-12-04. The Phase 2 data folder was
backed up to `%APPDATA%\dev.streamshelf.desktop.phase2-backup` first.

| # | Scenario | Result | Notes |
|---|---|---|---|
| S1 | Upgrade | PASS | The Phase 2 database (version 2) had no sources left, so the upgrade ran on an empty version-2 database; keeping channels is covered by `migrations.rs::phase2_database_upgrades_to_v3`. The app opened normally; About shows "3 (supports up to 3)". Settings shows both Add buttons, "No sources yet…" and Check now with "Channels have not been checked yet." Found: Settings had a second, window-level scrollbar (fixed, see below) |
| S2 | First-scan notice | PASS | At startup the notice appeared by itself with focus on Continue; Escape closed it, saved nothing and started nothing (indicator: "Not checked yet"). Check now showed it again; Continue saved `scan_notice_acknowledged = true` and started the scan; the indicator showed "Checking channels — X of 5", a progress bar and Stop (about 3 s) |
| S3 | Honest results | PASS | Apple HLS example: Working. Web page: Not a video stream (media stage). Missing file: Stream not found (response stage). Local network: Blocked: local network address (safety stage, 0 ms, nothing contacted). Unknown server: Server not found, temporary (one retry, 2.0 s). Default view: "1 channel shown · 4 hidden by filter", only Apple listed. Indicator: "Last checked just now · Finished · 1 working · 0 unstable · 4 not working"; scan row manual/finished 5/1/0/4 |
| S4 | Filters | PASS | "Not working" listed the 4 failures; "All" listed 5; "4 hidden by filter" switched the view to show them; arrow keys, Home and End moved and selected inside the "Show" group; the chosen filter was kept when leaving and returning to the page during the session |
| S5 | Details and Check again | PASS | Unknown server details: "Server not found", "May be temporary", next check time and recent checks. Check again read "Checking…" while disabled, then added a second check (dns_failed, temporary, 2.0 s); `consecutive_failures` became 2; no new scan row was created (still 1). Escape closed the panel and focus returned to the row |
| S6 | Responsiveness | PASS | Added `docs/samples/scan_load_10k.m3u` (not committed): 200 private-address entries, which are blocked without contact, then 9,800 `.invalid` hosts, which fail as Server not found after one retry. This gives a long scan without tripping the offline check. Import reported 10,000 added. During Check now, the count rose about once a second while scrolling the 10,000-row list, opening details, switching pages and changing a setting; nothing froze or lagged |
| S7 | Stop | PASS (after M2, M3) | First run: the scan stopped in under a second with results kept (scan 2: 1,494 stored, 8,506 untouched), but the indicator stayed on "Stopping…" (M2). Restarting then showed the false "No internet connection" (M3). Retest after both fixes: the startup scan continued past the first 20 dead servers (log: "1 of 1 recently working channel(s) answered"; Apple's probe result was not stored). Stop ended scan 7 (232 checked) and scan 8 (88 checked) within 1 s each, with "Check stopped. Results so far were kept."; Check now was usable again; Checking… rows went back to Not checked yet and finished rows stayed Not working |
| S8 | Nothing due | PASS | With scan_load_10k turned off, Check now showed "All channels were checked recently." at once with Check all anyway and no progress bar (scan 9: finished, 0 checked, 88 ms, no checks stored). Check all anyway ran a forced scan of exactly the 5 sample channels (scan 10: 2.1 s, 1 working, 0 unstable, 4 not working); every row showed Checked just now |
| S9 | Offline | PASS (after M4) | Wi-Fi off, Check all anyway on the 5 samples (including the blocked Local network channel): scan 13 ended `offline` in 2.6 s with "No internet connection — health was not changed."; no check stored (newest still 15:51:41); all 5 rows kept their health and check times, Apple still Working. Log: "offline check: 0 of 0 recently working channel(s) answered" (Apple was in the sample) |
| S10 | Settings take effect | PASS | Timeout: "Unknown server" fails at once at any timeout (DNS), so `docs/samples/silent_server.m3u` (one channel at `203.0.113.10`, a documentation address that never answers and is not blocked) was used instead. Check again took 20,015 ms at Network timeout 10 and 10,001 ms at 5, both "Timed out" (the 2 × timeout cap). Concurrency: at 2 the counter rose about 1/s (scans 14 and 15: 56 in 58 s, 42 in 45 s) against about 4.5/s at 8 (scan 2). Note: at 2 concurrent checks the counter stays at 0 for about 20 s while the offline guard's 20 sample checks finish, then jumps; expected with this design |
| S11 | Web catalog | PASS | The Gist's Raw content, saved with Ctrl+S, was imported as a file (`gist_copy`) and the Raw address (without the commit hash) was added from the web. Both reports are identical: 22 entries, 11 added, 1 combined, 10 skipped (2 missing address, 4 unsupported scheme, 1 invalid, 1 credentials, 2 too long) with the same line numbers. The web source was named `catalog_reference` from the file name, has attribution "User-provided", stored an ETag, and its row shows a Web pill, host and path, and "Refreshed just now"; the file source shows File. Log: `catalog added (host=gist.githubusercontent.com)` and counts only |
| S12 | Web catalog errors | PASS | `http://localhost/x.m3u`: "This address points to your own computer or local network, so it can't be used." at once, nothing contacted. Same Gist address: "This catalog has already been added." `https://example.com/`: Downloading…, then "This file is not an M3U playlist, so it was not imported." (log: `catalog add failed (host=example.com)`). Empty address: "Enter the catalog's web address." Each shown in red in the open dialog; still 5 sources afterwards |
| S13 | Refresh | PASS | Refresh now right after adding: "No changes · Refreshed just now" (log: `catalog refresh (host=gist.githubusercontent.com): not modified`, ETag honoured). After editing the Gist (rename Toon Time → Toon Time Plus, remove Mystery Channel, add Refresh Test) and waiting for GitHub's Raw cache: 1 added, 1 updated, 1 removed, 9 unchanged. catalog_reference lists the edits; the `gist_copy` file source is unchanged (Toon Time, Mystery Channel) |
| S14 | Logs and keyboard | PASS | Log of the launch covering S9–S13 (361 lines): no `scheme://` address, query string, path, `.m3u8`, token or Windows path; app messages name hosts only (e.g. `gist.githubusercontent.com`, `203.0.113.10`) with counts and reason codes; file imports log only the extension. Earlier launches' logs were replaced; the same rule is covered by `logs_contain_no_stream_addresses` and `catalog_address_never_logged_or_returned_in_full`. With Narrator and keyboard only: the Channel checks region, Check now and Stop, the Show radio group (arrows, Home, End), the hidden-by-filter button, rows with their health, Check again ("Checking…", then the result announced), Escape returning focus to the row, and the web dialog (title, description, required Address, error announced, focus back on the button) were all reachable, named and announced; no per-second announcements |

### Issues found during the manual run

| # | Found in | Problem | Fix |
|---|---|---|---|
| M1 | S1 | Settings showed two scrollbars on the right. Screen-reader-only live regions are absolutely positioned; `main` was not a positioning container, so the Sources announcement (pushed lower by the new scan controls) extended the window below the screen | `main` in `AppShell.tsx` is now `relative` |
| M2 | S7 | After Stop, the indicator stayed on "Stopping…" for good, although the scan had ended (log: "scan stop requested" and "scan ended … outcome=stopped" in the same second; scan row `stopped`). Tauri does not order a command's reply against events: the final idle `scan-status` event arrived first, then the late `cancel_scan` reply ("stopping") overwrote it | `scanStore.ts` ignores a running or stopping status for a scan whose end it has already seen (`isStale`: same `startedAt` as `lastScan`). New test `ScanStatusIndicator.test.tsx` › "a late Stop reply does not bring back Stopping…" fails without the fix and passes with it |
| M3 | S7 retest | After S7, every scan (startup and Check now) ended within about 6 s with "No internet connection — health was not changed." while online (scans 3–5 `offline`, 0 results). The 200 blocked entries were no longer due, so the first 20 results were all Server not found from the `.invalid` hosts. Real catalogs can do the same: streams are checked in address order, so channels of one dead server sit together, and since nothing is recorded the same 20 come first every time — the rest of the catalog is never checked again | Decision: confirm with known-good channels. The sample is now the first 20 checks *started*, spread over different servers (`health::spread_hosts`); if all fail to connect, up to 3 channels that were Working most recently are re-checked (not stored) and the scan is offline only if none answers. FR-017 and research.md amended. New tests: `dead_servers_first_are_not_mistaken_for_offline`, `offline_when_recent_working_channels_also_fail`, two `spread_hosts` unit tests |
| M4 | Review before S9 | Found while preparing S9, not seen in the app: a check refused before any request (Blocked: local network address, invalid address) counted as proof of a working connection. Offline, Check all anyway on health_samples would therefore store Apple and the others as Not working | Such results are now neutral for the offline guard; at least one sample check must fail to connect. FR-017 and research.md amended. New tests: `blocked_addresses_do_not_hide_a_lost_connection`, `only_blocked_addresses_are_recorded_normally` |

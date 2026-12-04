# Validation: Stream Validation and Scan Lifecycle (003)

Date: 2026-12-04 · Machine: Windows 10 Home 19045, Rust (MSVC), Node 24

## Automated quality gate (T056)

| Check | Result |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --all-targets -- -D warnings` | PASS |
| `cargo test` | PASS — 276 tests: 164 unit, 25 stream checks, 26 scan lifecycle, 10 web catalogs, 5 channel health queries, 17 catalog import, 16 migrations, 7 settings repository, 6 sources repository |
| Bindings unchanged after `cargo test`; no `src-tauri/bindings/` | PASS (42 files in `src/lib/bindings/`, identical before and after) |
| Tauri capabilities | PASS — still only `core:default` and `log:default` |
| `npm run lint` (ESLint + jsx-a11y) | PASS |
| `npm run typecheck` | PASS |
| `npm test` (Vitest) | PASS — 105 tests in 14 files |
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
| Offline scan changes nothing (SC-009) | health and `last_checked_at` unchanged | `offline_scan_changes_no_health` | PASS |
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

Pending: these need a person on Windows. Run quickstart.md S1–S14 and record the results here.

| # | Scenario | Result | Notes |
|---|---|---|---|
| S1 | Upgrade | | |
| S2 | First-scan notice | | |
| S3 | Honest results | | |
| S4 | Filters | | |
| S5 | Details and Check again | | |
| S6 | Responsiveness | | |
| S7 | Stop | | |
| S8 | Nothing due | | |
| S9 | Offline | | |
| S10 | Settings take effect | | |
| S11 | Web catalog | | |
| S12 | Web catalog errors | | |
| S13 | Refresh | | |
| S14 | Logs and keyboard | | |

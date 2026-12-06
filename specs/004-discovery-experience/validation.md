# Validation: Discovery Experience (004)

Date: 2026-12-05 · Machine: Windows 10 Home 19045, Rust (MSVC), Node 24

## Automated quality gate (T051)

| Check | Result |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --all-targets -- -D warnings` | PASS |
| `cargo test` | PASS: 381 tests after M1 (217 unit, 17 catalog import, 8 channel health queries, 30 discover, 11 logos, 17 migrations, 32 scan lifecycle, 8 settings repository, 6 sources repository, 25 stream checks, 10 web catalogs) |
| Bindings unchanged after `cargo test`; no `src-tauri/bindings/` | PASS (52 files in `src/lib/bindings/`, `git status` clean) |
| Tauri capabilities | PASS: still only `core:default` and `log:default` |
| `npx prettier --check src` | PASS |
| `npm run lint` (ESLint + jsx-a11y) | PASS |
| `npm run typecheck` | PASS |
| `npm test` (Vitest) | PASS: 154 tests in 21 files |
| `npm run build` | PASS |

No automated test contacts the internet. The logo tests use local `wiremock` servers and
`NetPolicy::for_tests`, which maps fake `*.test` names to the loopback address and
`private.test` to a private address.

Criteria measured by the automated tests (debug build):

| Measure | Target | Test | Result |
|---|---|---|---|
| Page and counts at 50,000 channels (SC-002) | < 150 ms | `fifty_thousand_channels_answer_quickly` | PASS (6–77 ms measured during Phase 3 work) |
| Facets at 50,000 channels (SC-002) | < 300 ms | `fifty_thousand_channels_facets_answer_quickly` | PASS (71–207 ms) |
| Exact results, counts and order (SC-004) | table-driven cases | `tests/discover.rs` | PASS |
| Shared stream once, turned-off sources hidden (SC-006) | | `shared_stream_listed_once`, `turned_off_source_hidden` | PASS |
| Default health (SC-007) | Working & unstable | `default_health_hides_not_working_and_not_checked` | PASS |
| Logos off: no requests (SC-008) | 0 requests | `setting_off_makes_no_requests`, `ChannelLogo.test.tsx` | PASS |
| Logo limits (SC-009) | 1 MB, still images only, 4,096 px, no private addresses (also after a redirect) | `refused_logos_are_remembered`, `private_addresses_are_blocked_also_after_a_redirect` | PASS |
| Logo politeness (FR-020d) | 4 downloads at once; 2 per host; 0.5 s spacing | `at_most_four_downloads_at_once`, `per_host_gates_are_respected`, `per_host_spacing_is_respected` | PASS |
| Turning logos off deletes them (FR-020c) | cache folder and rows gone; in-flight download cancelled | `turning_off_deletes_cache` | PASS |
| Hosts only in logo logs (FR-020d) | no path, query or scheme | `logs_contain_hosts_only` | PASS |

Test-environment note: the two 50,000-channel timing tests failed once during Phase 7 work, when
`cargo test` ran right after a full rebuild with other test binaries busy on the same machine. They
passed on every later run. They measure a debug build, so a heavily loaded machine can still
exceed the budget.

## Accessibility and contrast review (T049, FR-024, FR-025)

No new theme tokens were needed. Ratios are WCAG 2.x, computed against the tokens in
`src/styles/index.css` (`bg` #0b0b0d, `surface` #16161a, `surface-2` #212128).

| Element | Tokens | Lowest contrast | Notes |
|---|---|---|---|
| Card name, filter buttons, chips, sort, update notice, browse entries | `text` | 14.30:1 | |
| Card country line, counts, browse counts, empty-state text | `muted` | 6.79:1 | |
| Quality badge (HD) | `text` on an outline of `text`/60 | 14.30:1 (outline 5.99:1) | |
| Health chips on cards and in details | as Phase 3 | 6.79:1 | icon and words, never colour alone (FR-025) |
| Filter option check box | unselected outline `muted`; selected `bg` on `text` | 6.79:1 / 17.58:1 | the option's `aria-selected` and name carry the state |
| Active filter button | outline `text`/70, bold | 7.65:1 (outline) | the chips and the count badge say it as text |
| "Clear all" and "N hidden by health filter" link buttons | `text`, underlined; hover `accent` | 4.57:1 on hover (on `surface`), 4.98:1 on `bg` | `accent` is never on `surface-2` here |
| Error lines (Discover, browse pages) | `danger` on `danger`/10 | 7.57:1 | `role="alert"` |
| Logo placeholder initials | white/90 on the six neutral tiles | 6.52:1 | decorative (`aria-hidden`); the name is always in text |
| Loading skeleton | `surface` / `surface-2` | n/a | `aria-busy` region named "Loading channels" |

Observation, not changed: the search box and the filter search fields use the project-wide input
style (`border` outline, decorative), as do the Phase 2 and Phase 3 dialog fields. Their edge is
under 3:1, but they are identified by their search icon, placeholder text and accessible name.
A stronger outline for all inputs would be a separate, app-wide change.

Accessible names and roles (each tested in Vitest unless noted):

- **Search**: a search box named "Search channels", reached with Ctrl+F; limited to 200 characters.
  Result counts are announced once through a polite live region after typing pauses, not per key.
- **Filters**: Country, Language, Genre, Source and Health buttons open popovers with a `listbox`
  named after the filter. Each `option` is named with its value and count ("Spain 2"). Arrow keys,
  Home and End move between options and Escape closes the popover, returning focus to its button.
- **Chips**: one button per chosen value, named "Remove filter: ‹value›". **Clear all** resets
  search and filters and keeps the sort.
- **Sort**: a `select` with a visible "Sort by" label.
- **Grid**: a `grid` with `row`s and `gridcell`s, one button per card and a roving tabindex. Arrow
  keys, Home and End (Ctrl+Home and Ctrl+End across rows) and Page Up and Page Down move focus;
  Enter or Space opens a card. A card's name is "‹name›, ‹country or Unknown country›, ‹health›,
  checked ‹time›", plus "HD" when known.
- **Hidden count**: "N hidden by health filter" is a button that switches Health to All.
- **Detail panel**: a dialog titled with the channel name, a Close button, "Health" and "Sources"
  regions, Check again with a polite result announcement. Escape or Close returns focus to the
  card. A channel that no longer exists shows "Channel not found".
- **Update notice**: `role="status"` (polite) "Channel health changed", with an "Update results"
  button.
- **Browse pages**: a list named after the page. Each entry is a link named "‹value› — N working
  channels" ("No working channels", "1 working channel").
- **Show channel logos**: a switch with that name, described by the privacy text. Logo images are
  decorative (`alt=""`, `aria-hidden`), like the placeholder.

Reduced motion: the card lift on hover and focus (`motion-safe:hover:-translate-y-0.5`,
`motion-safe:focus-visible:-translate-y-0.5`), the skeleton pulse, the grid's opacity change while results load and the Check
again spinner all use `motion-safe:` utilities. The global `prefers-reduced-motion` rule in
`index.css` also cuts animations and transitions to 0.01 ms.

Wording: no new text says "guaranteed", "live" or "online". Browse pages say "working channels",
which counts Working and Unstable channels as stored by the last check.

## Manual scenarios (T052)

Run on Windows 10 Home 19045 with `npm run tauri dev`, 2026-12-05. Scenarios are in
[quickstart.md](quickstart.md). The Phase 3 data folder was backed up to
`%APPDATA%\dev.streamshelf.desktop.phase3-backup` first.

| # | Scenario | Result | Notes |
|---|---|---|---|
| S1 | Upgrade | PASS | Started on the Phase 3 database (schema v3; 5 sources: health_samples, scan_load_10k turned off, silent_server, gist_copy, catalog_reference; 10,028 channels). Log: "Database migrated to version 4", "data store ready (schema v4)". The app opened normally; About shows "4 (supports up to 4)"; all 5 sources kept, scan_load_10k still off; Apple HLS example still Working. Database after the upgrade: 10,028 channels, health counts unchanged (1 Working, 2,696 Not working, 7,331 Not checked yet), every `search_text` filled, 18 primary channels for the 18 distinct streams of turned-on sources and none in the turned-off source. The startup scan then ran normally (15 checked, 1 working, 14 not working, 1 catalog refreshed) |
| S2 | Discover default | PASS (after M1) | Imported discover_samples (40 added), then Check now. Discover showed 11 cards and "11 channels · 44 hidden by health filter", with the hidden count a button; database: 1 Working, 10 Unstable, 44 Not working among the 55 primary channels of turned-on sources. The Apple stream, listed in both health_samples ("Apple HLS example") and discover_samples ("Apple Sample Stream"), showed once, under the older source's name; "Missing Sample" likewise combined with "Missing file". Cards showed initials (logos off). Found: the 10 sample channels on Apple's server were Unstable, "slow" at 6–10 s, though the same stream checks in about 1.5 s alone (M1). Retest after the fix (Health All, Check all anyway): all 11 cards Working; scan: 55 checked, 11 working, 0 unstable, 44 not working in 22.6 s; the Apple-server checks took 2,046–3,243 ms each |
| S3 | Search | PASS | With Working & unstable (11 cards): "telefe" found Telefé; "россия" found Россия 24; "news" found the 7 News channels (Россия 24, الجزيرة, Euronews HD, France 24, Canal 24 Horas, Milenio Televisión, Deutsche Welle); "24 france" found only France 24; "%" showed No channels match "%" with Clear search, which emptied the box and brought back the 11 cards; a 250-character paste stopped at 200 characters. No errors; the count line changed once after typing paused, not per key |
| S4 | Filters and counts | PASS | With Working & unstable: Country Spain + Mexico gave 3 cards (TVE Internacional, Canal 24 Horas, Milenio Televisión; Spain 2, Mexico 1); adding Genre News gave 2 (Canal 24 Horas, Milenio) and the Country counts became Spain 1, Mexico 1; removing the Mexico chip left Canal 24 Horas; Clear all then Country Unknown gave 2 (Kids Zone and the Apple stream); with Sort by Country, Clear all brought back the 11 cards, removed every chip and kept the sort |
| S5 | Sorts | PASS | With Health All (55 cards: 11 Working, 44 Not working). Name: A–Z ignoring accents (Apple HLS example, Azteca Uno, …, Canale Città, Cine Clásico among the C's), Cyrillic, Arabic and Japanese names last. Country: grouped by country name, by name within each, no country last. Recently added: today's discover_samples channels before the older sources' channels. Reliability: the 11 Working first, then the 44 Not working (no Unstable or Not checked yet channels at the time) |
| S6 | Session memory | PASS | With Health All, Country Spain and Mexico, Sort by Name and the grid scrolled down, going to Settings (and to the browse pages without choosing an entry) and back to Discover kept the search, filters, chips, sort, cards and scroll position |
| S7 | Details | PASS (after M2) | Apple HLS example (one stream in health_samples and discover_samples) opened in a side panel over the grid, which stayed in place behind it: initials, Working with the check time and recent checks, and both sources with their attributions. Check again read "Checking…" while disabled, then showed the result in the panel and on the card (log: `check again: host=devstreaming-cdn.apple.com result=Healthy ms=1432`). Escape closed the panel and focus returned to the card, but its focus outline was cut off on the left and top (M2; retested after the fix: complete on every side). Telefé showed country, language, genre and catalog group; Close also returned focus to its card |
| S8 | Update notice | PASS | Every channel had a fresh result, so a scan would change nothing; a 4-channel file (`update_notice.m3u`, not committed: Apple's example stream with distinct query strings, never checked) was imported first. With Health All and Sort by Reliability the 4 Notice cards sat after the 11 Working ones as Not checked yet. During Check now their chips changed in place to Checking… and then Working without moving; at the end "Channel health changed" with Update results appeared; choosing it reloaded the grid, moved the 4 cards into the Working block (15) and removed the notice (log: scan 4 checked, 4 working, 5.7 s) |
| S9 | Browse pages | PASS | With 15 working channels (Working and Unstable): Countries listed A–Z with counts (Portugal 4, Spain 2, France 2, Argentina 1; Italy, Japan, Brazil "No working channels"; Unknown). Spain opened Discover with only Country: Spain, Health back to Working & unstable, the Reliability sort kept, and 2 cards (TVE Internacional, Canal 24 Horas). Languages (Spanish 4, English 3) and Genres (News 11) likewise opened Discover with only that filter and the matching cards |
| S10 | Logos | PASS | The samples have no real logo addresses, so an 8-channel file was used (`logo_samples.m3u`, not committed; Apple's example stream with distinct query strings): logos from www.wikipedia.org (PNG), www.google.com (ICO), github.githubassets.com (PNG), www.python.org (PNG) and upload.wikimedia.org (JPEG), plus an SVG on upload.wikimedia.org, a missing file on www.wikipedia.org and `http://192.168.1.1/logo.png`. **Off**: import and Check now (8 Working); all 8 cards and the detail panel showed initials; the log had no request to any logo host, there was no `logos` folder and `logo_cache` was empty. **On**: 5 cards showed their logos, also in the detail panel; SVG, missing and private showed initials. Cache: 5 files named by hash, 3 PNG, 1 ICO, 1 JPEG, sizes equal to the servers' (958–9,022 bytes), and 3 failure rows with no format. Log: `logo refused host=192.168.1.1 reason=blocked` (no connection made), `logo refused host=upload.wikimedia.org reason=format`, `logo fetched host=www.wikipedia.org format=png bytes=1313` and others; hosts only, no path, query or address (some lines were lost to log rotation, see O1). **Off again**: initials at once on every card; log `logo cache cleared`; the `logos` folder was gone and `logo_cache` empty |
| S11 | Large library | PASS | scan_load_10k turned on (no check started). Discover first showed "23 channels · 10,044 hidden by health filter"; the hidden-count button switched to All: 10,067 channels. First cards appeared within about a second; typing "ch5" updated the cards shortly after typing stopped and the filter counts just after; dragging the scrollbar top to bottom, wheel and Page Down never froze the window (placeholders shown briefly while pages loaded); the Country filter opened promptly with a large Unknown. scan_load_10k turned off again afterwards. The samples give the 10,000 entries no countries or groups, so filters had little to narrow; filter timing at 50,000 is measured by `fifty_thousand_channels_facets_answer_quickly` |
| S12 | Usability timing | PASS | With scan_load_10k turned on (about 10,000 channels) and Discover on its defaults, a person who had not watched the tests was asked only to find "Telefé" and found it in under 30 seconds. Exact time and method not recorded |
| S13 | Keyboard and Narrator | PASS | Keyboard only, with Narrator: Ctrl+F focused "Search channels"; typing "news" announced the result count once after the pause, not per key. Tab reached the grid; cards were read with name, country, health and check time; arrows, Home/End, Ctrl+Home/End and Page Up/Down moved between cards. Enter opened the detail panel (title read), Check again announced its result, Escape returned focus to the card. Filter buttons opened their popovers; options were read with counts ("Spain 2"), chosen with the arrows and Space or Enter; Escape returned focus to the button. Chips were read as "Remove filter: …" and removed with Enter; Clear all and Sort by were named. Genres entries were read as "News — 11 working channels" and opened Discover. Show channel logos was read as a switch, off, with its privacy description |

### Issues found during the manual run

| # | Found in | Problem | Fix |
|---|---|---|---|
| M1 | S2 | Healthy channels sharing one server were marked Unstable ("Slow to respond"). A check's clock started before it waited for the server's request gate (2 at a time, 0.5 s apart), so the 10 checks of Apple's server queued inside their own time (log: 1,434 ms for the first, then 6,093–10,771 ms; slow is above 5 s at the default 10 s timeout). The same clock drives the 2 × timeout limit, so with hundreds of channels on one server, which is common in real catalogs, the later ones would end Not working: Timed out. Phase 3 bug, first visible here because discover_samples puts 10 channels on one server | A check now first waits for one of 2 *check slots* on its server (`HostGates::check_slot`, taken in `check_stream`, so scans, the offline check and Check again all use it), and its clock starts after that. Requests inside it still pass the host gate. Throughput is unchanged: checks of a busy server waited at the gate before too. Phase 3 research.md R6 and the Unstable definition in spec.md amended; README notes it. New tests: `scan_lifecycle.rs::waiting_for_a_busy_server_is_not_slowness` (12 channels on one server at a 2 s timeout: 4 Working and 8 Unstable without the fix, 12 Working with it) and `host_gate::third_check_of_one_host_waits_for_a_slot` |
| M2 | S7 | The white focus outline of cards on the grid's left and top edges was cut off on those sides. The grid is a scrolling area, which clips anything drawn outside it, and the outline is drawn 2 px outside the card (plus the 2 px hover lift on the top row) | The grid keeps 6 px of space inside its scroll area (`INSET` in `ChannelGrid.tsx`: virtualizer padding at top and bottom, rows inset left and right, columns from the width minus the inset), offset by a negative margin so cards stay aligned with the search box. Retested: the outline is complete on edge cards, hover lift not clipped, column count and alignment unchanged, scrolling smooth |

### Observations

| # | Found in | Observation |
|---|---|---|
| O1 | S10 | The log plugin uses its defaults: one file of at most 40 KB, replaced (the old one deleted) when full. In development builds, debug lines from the HTTP library fill it in a few hundred lines, so earlier lines of the same session are lost (the 340 lines from S1–S9 were gone by S10). Older than Phase 4 (Phase 3 validation also saw earlier logs replaced). Release builds log at Info and fill it far more slowly. **Fixed afterwards**: files of up to 1 MB, the 5 most recent full files kept beside the active one (`RotationStrategy::KeepSome`, about 6 MB at most), and the HTTP library's per-connection debug lines (`reqwest`, `hyper_util`) limited to Info. README "Local data" describes it. Checked in the app: after a restart and a 2-minute check of scan_load_10k (432 checked, then Stop), `StreamShelf.log` was 58,806 bytes (451 lines), past the old 40 KB limit, and still began with the S10 logo lines; no `reqwest` or `hyper_util` lines after the restart; all 432 `checked host=…` lines present; no full address in the file |

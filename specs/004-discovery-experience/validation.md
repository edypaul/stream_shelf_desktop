# Validation: Discovery Experience (004)

Date: 2026-12-05 · Machine: Windows 10 Home 19045, Rust (MSVC), Node 24

## Automated quality gate (T051)

| Check | Result |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --all-targets -- -D warnings` | PASS |
| `cargo test` | PASS: 379 tests (216 unit, 17 catalog import, 8 channel health queries, 30 discover, 11 logos, 17 migrations, 31 scan lifecycle, 8 settings repository, 6 sources repository, 25 stream checks, 10 web catalogs) |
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

Not run yet. These need `npm run tauri dev` on Windows and a person at the keyboard (S12 needs a
second person, S13 needs Narrator). Scenarios are in [quickstart.md](quickstart.md).

| # | Scenario | Result | Notes |
|---|---|---|---|
| S1 | Upgrade | NOT RUN | |
| S2 | Discover default | NOT RUN | |
| S3 | Search | NOT RUN | |
| S4 | Filters and counts | NOT RUN | |
| S5 | Sorts | NOT RUN | |
| S6 | Session memory | NOT RUN | |
| S7 | Details | NOT RUN | |
| S8 | Update notice | NOT RUN | |
| S9 | Browse pages | NOT RUN | |
| S10 | Logos | NOT RUN | |
| S11 | Large library | NOT RUN | |
| S12 | Usability timing | NOT RUN | |
| S13 | Keyboard and Narrator | NOT RUN | |

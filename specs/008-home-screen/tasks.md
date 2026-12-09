# Tasks: Home Screen

**Input**: Design documents from `/specs/008-home-screen/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ (commands.md, ui.md), quickstart.md

**Tests**: Required. Constitution Principle IV makes tests mandatory for repository code and for the UI behaviour that acceptance depends on. Test tasks come before the implementation they cover and should fail first. Automated tests use only temp databases; none contacts the internet. Contrast themes, text size and real-data speed are manual (quickstart.md H1–H7).

**Organization**: Tasks are grouped by user story, so each story can be implemented and tested on its own. US1 and US4 are P1 and together form the MVP: a Home that picks up where the user left off and never says something untrue. US2 (P2) and US3 (P3) depend only on the Foundational phase.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Which user story this task belongs to (US1–US4)

## Path Conventions

- Backend: `src-tauri/src/`, tests in `src-tauri/tests/`
- Frontend: `src/`, tests beside components (`*.test.tsx`)
- Generated bindings: `src/lib/bindings/` (written by `cargo test`)

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Module skeletons and test helpers.

- [X] T001 Create module skeletons with doc comments and declare them:
  - `src-tauri/src/db/home.rs` (Tauri-free, in `db/mod.rs`), `src-tauri/src/models/home.rs` (in `models/mod.rs`), `src-tauri/src/state/home.rs` (in `state.rs`), `src-tauri/src/commands/home.rs` (in `commands/mod.rs`);
  - `src-tauri/tests/home.rs` using `tests/common`;
  - `src/features/home/homeStore.ts`, `HomeHero.tsx`, `HomeStatus.tsx`, `HomeRow.tsx` (empty exports); `HomePage.tsx` keeps its placeholder until T013 and T015 replace it.
- [X] T002 [P] Extend `src-tauri/tests/common/mod.rs` with Home helpers built on the existing ones (`add_library`, `Entry::group`, `mark`, `playlist_with`):
  - `played(&self, channel_name, minutes_ago)` writing a `playback_history` row for that channel's stream;
  - `genre_library(&self)`: one source with News, Movies, Sports, Music and Kids channels in Working, Unstable, Not working and Not checked yet states, plus channels of genre General.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The `HomeView` types, the library state, the command and the store. Every story builds on these.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

- [X] T003 Add the types in `src-tauri/src/models/home.rs`, exported with ts-rs: data-model.md `HomeView` (`HomeView.state`, `HomeView.library`, `HomeView.hero`, `HomeView.rows`), `HomeState` (`no_sources | all_off | ready`), `LibrarySummary` (`LibrarySummary.sources`, `LibrarySummary.enabledSources`, `LibrarySummary.channels`, `LibrarySummary.checked`, `LibrarySummary.playable`, `LibrarySummary.lastCheckedAt`), `HomeHero` tagged by `kind` (`continue_watching` with `HomeHero.card` and `HomeHero.playedAt`; `featured` with `HomeHero.card`; `none`) and `HomeRow` tagged by `kind` (`recently_played`, `playlists`, `genre`, `recently_added`, with the fields in data-model.md "HomeRow"). Serialize in camelCase like the other models.
- [X] T004 [P] In `src-tauri/src/db/discover.rs`, make the Reliability `ORDER BY` expression, `CARD_COLUMNS` and the `card` row mapper available to `db::home` (`pub(crate)`), without changing Discover's behaviour.
- [X] T005 Unit tests first in `src-tauri/src/db/home.rs` for the library state: no sources → `no_sources`; sources all turned off → `all_off`; otherwise `ready`; data-model.md `LibrarySummary` counts (primary channels only, `checked`, `playable`, newest `lastCheckedAt`); `hero` null when not `ready`; data-model.md `HomeView.rows` empty for `no_sources` and holding at most the `playlists` row for `all_off`.
- [X] T006 Implement `db::home::home(conn) -> HomeView` in `src-tauri/src/db/home.rs` with the state and `LibrarySummary` (research.md R7), `hero` and `rows` left empty for the stories, and the constants data-model.md `HOME_ROW_ITEMS = 12` and `HOME_GENRES`. One `pub fn`, no Tauri types.
- [X] T007 Wire the command: `AppState::home()` in `src-tauri/src/state/home.rs` (under `with_db`), `get_home` in `src-tauri/src/commands/home.rs` with the debug log `home loaded state=<state> rows=<n> ms=<n>` (contracts/commands.md), registered in `src-tauri/src/lib.rs`; `getHome()` in `src/lib/tauri.ts`; `homeStore.ts` with `view`, `loading`, `error`, `load()` (data-model.md "Frontend state"). Run `cargo test` once to regenerate the bindings.

**Checkpoint**: `get_home` returns the state and counts; stories can start.

---

## Phase 3: User Story 1 - Pick up where I left off (Priority: P1) 🎯 MVP

**Goal**: Continue watching in the hero and a Recently Played row.

**Independent Test**: quickstart.md H3; the tests below.

### Tests for User Story 1

- [X] T008 [P] [US1] Integration tests in `src-tauri/tests/home.rs`:
  - `continue_watching_skips_unavailable_entries`: the newest history entry's source is turned off, so the hero is the next available entry, `kind = continue_watching`, with its `playedAt`;
  - `history_off_means_no_recent_row`: with Keep playback history off, no `recently_played` row and no continue-watching hero;
  - `recent_row_holds_the_newest_12_with_total`;
  - `home_carries_no_stream_keys`: the serialized `HomeView` contains no stream key, address or source location (FR-017).
- [X] T009 [P] [US1] Vitest `src/features/home/HomePage.test.tsx` (mockIPC `get_home`, `renderRoute("/")`):
  - the hero shows "Continue watching", the name, health chip, "checked … ago" and "Played … ago"; **Play** calls the player store with the channel and focus returns to **Play** when the player closes; **Details** opens the detail panel;
  - the Recently Played row lists its items with "Played … ago" and "No longer available"; **See all**, named "See all Recently Played", goes to `#/recent`;
  - keyboard: one tab stop per row; arrow keys move left, right, up and down across wrapped lines; Home/End go to the ends; Enter opens; Ctrl+1 focuses the `h1` (contracts/ui.md "Keyboard and focus").

### Implementation for User Story 1

- [X] T010 [US1] In `src-tauri/src/db/home.rs`, fill data-model.md `HomeHero` kind `continue_watching` and the `recently_played` `HomeRow` from `history::list_recent(conn, 0, 200)` (research.md R4): the row's data-model.md `HomeRow.items` are the first `HOME_ROW_ITEMS` (12) entries and `HomeRow.total` the number of history rows; the hero is the first entry with a `channelId`, turned into a `ChannelCard` by ID with the shared card mapper. Both absent when history is off or empty.
- [X] T011 [US1] `src/features/home/HomeRow.tsx`: a `section` with an `h2`, a **See all** link named "See all <title>", and a list named by the title; items wrap (no sideways scrolling); roving `tabIndex` with arrow keys across wrapped lines, Home/End and Enter (research.md R9). Channel items reuse `ChannelCard` from `src/features/discover/ChannelCard.tsx`; Recently Played items reuse the Recently Played item content.
- [X] T012 [US1] `src/features/home/HomeHero.tsx` for `continue_watching` and `featured` (contracts/ui.md "Hero"): logo or initials, name, country, `HealthChip`, "checked … ago", "Played … ago" when present, **Play** (player store, opener = the button) and **Details** (`ChannelDetailPanel`, focus returns on close). The layout stacks at narrow widths and 200% text.
- [X] T013 [US1] Render the hero and the Recently Played row in `src/features/home/HomePage.tsx` from `homeStore`, loading on mount. Reload when the player store's `historyVersion` changes or history is cleared (research.md R8).

**Checkpoint**: a returning user can resume in one action (SC-002).

---

## Phase 4: User Story 4 - A first start that tells the truth (Priority: P1) 🎯 MVP

**Goal**: Honest panels for no sources, all sources off and nothing working; the placeholder text gone.

**Independent Test**: quickstart.md H1, H2; the tests below.

### Tests for User Story 4

- [X] T014 [P] [US4] Vitest in `src/features/home/HomePage.test.tsx`, one test per state (contracts/ui.md "States" and "Hero" `none`):
  - `no_sources`: the welcome panel, **Add a source** goes to Settings at Sources, "How it works" goes to Help → Getting started; no status line, no rows;
  - `all_off`: "All your sources are turned off, so no channels are shown." with **Manage sources**;
  - `ready` with `playable == 0`: hero `none` text for checked and for never-checked libraries, with **Browse all channels**;
  - in every state, the page contains neither "No channel sources loaded yet" nor "Channel discovery arrives in a future update", nor the words "guaranteed", "live" or "online" (FR-001, SC-004).

### Implementation for User Story 4

- [X] T015 [US4] Replace the placeholder in `src/features/home/HomePage.tsx` with the state switch from contracts/ui.md "States": the welcome panel, the all-off panel and the hero `none` panel. **Add a source** and **Manage sources** open `#/settings` with focus moved to the Sources heading; "How it works" opens `#/help` at Getting started. Both pass the target section in the router's location state, and `src/features/settings/SettingsPage.tsx` and `src/features/help/HelpPage.tsx` gain a small effect that scrolls to that section and focuses its heading (as `DiscoverPage.tsx` does for its search), each with a Vitest case in its existing test file. Keep the page `h1` "Home", visually hidden, for Ctrl+1.
- [X] T016 [US4] In `src-tauri/src/db/home.rs`, return data-model.md `HomeHero` kind `none` when the state is `ready` and there is neither a continue-watching entry nor a Working channel, and extend T005's tests to cover it.

**Checkpoint**: MVP: US1 + US4. Home is correct in every state.

---

## Phase 5: User Story 2 - Find something to watch without searching (Priority: P2)

**Goal**: Featured channel, genre rows and Recently added.

**Independent Test**: quickstart.md H4, H5; the tests below.

### Tests for User Story 2

- [X] T017 [P] [US2] Integration tests in `src-tauri/tests/home.rs` using T002's `genre_library`:
  - `featured_is_the_most_reliable_working_channel` (Working only, Reliability order) and `no_working_channel_means_no_featured`;
  - `genre_rows_hold_only_playable_channels_once_per_stream`: rows in the order News, Movies, Sports, Music, Kids; only Working and Unstable; Discover's Reliability order; a stream in two sources once; at most 12 with `more` set when a 13th exists;
  - `empty_genre_has_no_row`; `general_channels_are_in_no_genre_row`;
  - `recently_added_skips_not_working`: newest `created_at` first, Not checked yet included, Not working excluded;
  - `rows_come_in_the_fr003_order`: with history, playlists and every genre, the row kinds are Recently Played, My Playlists, News, Movies, Sports, Music, Kids, Recently added. Written in US2 without the My Playlists row, which US3 (T024) adds to the test.
- [X] T018 [P] [US2] Vitest in `src/features/home/HomePage.test.tsx`:
  - the Featured hero; each genre row's **See all** calls `showOnly("genre", <genre>)` and goes to `#/discover`; Recently added's **See all** calls `showSorted("recently_added")`;
  - a `channel-health-updated` batch changes a card's chip on Home without changing row membership or order (FR-013);
  - with Show channel logos off, Home's cards request no logo (FR-016, SC-005).

### Implementation for User Story 2

- [X] T019 [US2] In `src-tauri/src/db/home.rs`:
  - data-model.md `HomeHero` kind `featured`: the first primary `healthy` channel in the Reliability order, `LIMIT 1` (research.md R3);
  - the five `genre` `HomeRow`s from one query ranked with `ROW_NUMBER() OVER (PARTITION BY genre ORDER BY <Reliability>)`, ranks 1–13, primary channels with health `healthy` or `degraded`, giving each row's data-model.md `HomeRow.genre`, `HomeRow.items` (at most 12) and `HomeRow.more` (a 13th exists) (research.md R2);
  - the `recently_added` `HomeRow`: primary, `health_status <> 'unavailable'`, `created_at DESC, sort_name, id`, `LIMIT 13`, giving `HomeRow.items` (at most 12) and `HomeRow.more` (research.md R5).
- [X] T020 [P] [US2] Add `showSorted(sort, health?)` to `src/stores/discoverStore.ts`: default query with that sort, and the health filter when given (research.md R10). Tested in a new `src/stores/discoverStore.test.ts` (there were no Discover store tests). Done early, in US4, because the hero `none` panel's **Browse all channels** needs it.
- [X] T021 [US2] Render the Featured hero, the genre rows and Recently added in `src/features/home/HomePage.tsx` with T011's `HomeRow`. Apply the scan store's live health to cards on Home with `patchChannel` (research.md R8); rows change only on `load()`.

**Checkpoint**: Home is useful without history.

---

## Phase 6: User Story 3 - My playlists and the state of my library at a glance (Priority: P3)

**Goal**: The My Playlists row and the status line.

**Independent Test**: quickstart.md H5; the tests below.

### Tests for User Story 3

- [X] T022 [P] [US3] Integration test `playlists_newest_change_first` in `src-tauri/tests/home.rs`: the `playlists` row is ordered by last change, holds at most 12 with `total`, and also appears in the `all_off` state; no row without playlists.
- [X] T023 [P] [US3] Vitest in `src/features/home/HomePage.test.tsx`:
  - status line texts for checked, never checked, and running (contracts/ui.md "Status line"); **Check now** and **Stop** go through the scan store; the "nothing working" note links to Discover with health All;
  - the My Playlists row shows names and "N channels", opens a playlist, and **See all** goes to `#/playlists`;
  - when a check ends, and when history is cleared, Home reloads once and announces "Home updated." politely (FR-020).

### Implementation for User Story 3

- [X] T024 [US3] Add `recent(conn, limit)` to `src-tauri/src/db/playlists.rs` (ordered `updated_at DESC, name_key`, with entry counts and the total; unit test there), and fill the `playlists` `HomeRow` in `src-tauri/src/db/home.rs` for the `ready` and `all_off` states: data-model.md `HomeRow.items` (at most 12) and `HomeRow.total` (research.md R6).
- [X] T025 [US3] `src/features/home/HomeStatus.tsx`: counts and "Last checked … ago" or "Not checked yet" from data-model.md `LibrarySummary`, the running state, **Check now** and **Stop** from the scan store (so the first-run notice still applies), and the FR-015 note with **Show all channels** (`showSorted` with health All), shown only when the hero is not `none` so the sentence never appears twice (contracts/ui.md "Status line").
- [X] T026 [US3] In `src/features/home/HomePage.tsx`, render the status line and the My Playlists row; reload once when a check ends and when sources or playlists change through their stores, announcing "Home updated." in a polite live region (research.md R8). As built: Home reloads while open when a check ends or a play is recorded (history changes). Sources and playlists change only on other pages, and Home loads each time it is shown, so no store listeners were needed for them.

**Checkpoint**: all stories done.

---

## Phase 7: Polish & Cross-Cutting Concerns

- [X] T027 Timing test `home_with_50000_channels_is_fast` in `src-tauri/tests/home.rs` with `bulk_library(50_000)` and history: the median of 5 runs after a warm-up under `page_budget(150)` (150 ms release, 300 ms debug), the message naming the budget (research.md R11).
- [X] T028 [P] Docs: Help → Getting started describes Home (`src/features/help/guideSections.tsx`); a Home section in `README.md`; in `docs/StreamShelf_Product_Specification.md`, mark §7.2 Home as built and add an italic 008 note under §13 (research.md R13).
- [X] T029 Write `specs/008-home-screen/validation.md`: the accessibility check of Home (names, focus order, contrast, forced colours, 200% text, reduced motion), the full gate from quickstart.md with bindings clean and capabilities unchanged, and the manual table H1–H7 ready for the run with the user.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: no dependencies.
- **Foundational (Phase 2)**: depends on Setup; blocks all stories.
- **US1 (Phase 3)**: depends on Foundational. Its `HomeRow` and `HomeHero` components (T011, T012) are reused by US2 and US3.
- **US4 (Phase 4)**: depends on Foundational; edits `HomePage.tsx` after US1's T013.
- **US2 (Phase 5)**: depends on Foundational and on T011/T012 for rendering.
- **US3 (Phase 6)**: depends on Foundational and on T011 for the playlists row.
- **Polish (Phase 7)**: after all stories.

### Within Each Story

- Tests first; they must fail before the implementation.
- `db/home.rs` before the UI that shows its data.
- Shared files are edited in sequence: `db/home.rs`, `HomePage.tsx`, `HomePage.test.tsx`, `tests/home.rs`.

### Parallel Opportunities

- Phase 1: T002 alongside T001.
- Phase 2: T004 alongside T003.
- US1: T008 and T009 together.
- US4: T014 alongside US1's implementation, after T009 (both edit `HomePage.test.tsx`).
- US2: T017 and T018 together; T020 alongside T019.
- US3: T022 and T023 together.
- Polish: T028 alongside T027.

---

## Parallel Example: User Story 2

```text
Task: "T017 [US2] featured, genre and recently-added tests in src-tauri/tests/home.rs"
Task: "T018 [US2] See all and live-health tests in src/features/home/HomePage.test.tsx"
Task: "T020 [US2] showSorted in src/stores/discoverStore.ts"
```

---

## Implementation Strategy

### MVP First (User Stories 1 and 4)

1. Phase 1 Setup, then Phase 2 Foundational.
2. US1 (continue watching) and US4 (honest states).
3. **Stop and validate**: H1–H3 and the gate. Home is correct in every state and useful for returning users.

### Incremental Delivery

1. MVP (US1 + US4).
2. US2: browsing by genre without history.
3. US3: playlists and the status line.
4. Polish: speed test, docs, validation.

Each story adds value without breaking the earlier ones; review after each phase.

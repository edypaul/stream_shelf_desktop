# Quickstart: Home Screen (008)

How to check this feature end to end. Details are in [contracts/](contracts/) and
[data-model.md](data-model.md).

## Automated quality gate

Run from the repository root. Run `cargo test` on its own, not in parallel with another build.

```powershell
cd src-tauri; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test; cd ..
npx prettier --check src
npm run lint; npm run typecheck; npm test; npm run build
git status --short src/lib/bindings   # regenerated bindings committed
```

Capabilities must still be only `core:default` and `log:default`. Schema version stays 6.

| Requirement | Covered by |
|---|---|
| FR-002 states | `db/home.rs` unit tests (no sources, all off, ready); Vitest `HomePage.test.tsx` for each state |
| FR-005, FR-008 continue watching and recent row | `tests/home.rs::continue_watching_skips_unavailable_entries`, `history_off_means_no_recent_row` |
| FR-006 featured | `tests/home.rs::featured_is_the_most_reliable_working_channel`, `no_working_channel_means_no_featured` |
| FR-010 genre rows | `tests/home.rs::genre_rows_hold_only_playable_channels_once_per_stream`, `empty_genre_has_no_row` |
| FR-011 recently added | `tests/home.rs::recently_added_skips_not_working` |
| FR-009 playlists row | `tests/home.rs::playlists_newest_change_first` |
| FR-013 no reshuffle mid-check | Vitest: a health update changes a chip, not the row order |
| FR-016, FR-017 boundaries | `tests/home.rs::home_carries_no_stream_keys`; no network: `get_home` runs with no server |
| SC-001, R11 speed | `tests/home.rs::home_with_50000_channels_is_fast` (median of 5) |
| SC-004 wording | Vitest: no "guaranteed", "live" or "online" on Home in any state |
| FR-018 keyboard | Vitest: arrow keys, Home/End and Tab in a row; Ctrl+1 focuses the heading |

## Manual scenarios

Use the dev build (`npm run tauri dev`) and back up `%APPDATA%\dev.streamshelf.desktop` first.

| ID | Scenario | Steps | Expected | Covers |
|---|---|---|---|---|
| H1 | First start | Empty data folder; start | Welcome panel with Add a source; no rows; no placeholder text | US4, FR-001 |
| H2 | All off | Turn every source off; open Home | "All your sources are turned off…" with Manage sources | US4 |
| H3 | Returning user | Real data with history; open Home | Continue watching shows the last available channel; Play starts it; Recently Played row | US1, SC-002 |
| H4 | Browse | History off; open Home | Featured Working channel; genre rows with only Working/Unstable cards; See all on News opens Discover with only News | US2 |
| H5 | During a check | Check now from Home | Progress in the status line; chips update; rows don't move; at the end "Home updated." | FR-013, FR-020 |
| H6 | Keyboard, contrast, text size | Ctrl+1, Tab and arrows through Home; High Contrast Black; text 200% at 1024×640 | Focus visible and in order; everything readable; no sideways scrolling | FR-018, FR-019 |
| H7 | Speed | Real data (about 10,000 channels); open Home from another page several times | Home appears within 1 second each time (the 50,000-channel case is the automated test) | SC-001 |

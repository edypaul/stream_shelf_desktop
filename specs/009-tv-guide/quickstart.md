# Quickstart: TV Guide (009)

How to check this feature end to end. Details are in [contracts/](contracts/) and
[data-model.md](data-model.md).

## Automated quality gate

Run from the repository root, with `tauri dev` stopped. Run `cargo test` on its own.

```powershell
cd src-tauri; cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test; cd ..
npx prettier --check src
npm run lint; npm run typecheck; npm test; npm run build
git status --short src/lib/bindings
git ls-files --eol | Select-String "w/crlf"   # must print nothing
```

Capabilities must still be only `core:default` and `log:default`. Schema version becomes 7.

| Requirement | Covered by |
|---|---|
| FR-002, FR-003, SC-004 limits and hostile XML | `guide/xmltv.rs` unit tests with fixture files (DOCTYPE, entity, deep nesting, gzip bomb, too many elements); `tests/guide.rs::hostile_files_are_refused_and_change_nothing` |
| FR-006, FR-009 manage and replace | `tests/guide.rs::refresh_replaces_all_or_nothing`, `off_hides_programmes_and_keeps_them`, `remove_deletes_programmes_not_channels` |
| FR-007 refresh during checks | `tests/guide.rs::due_web_guides_refresh_with_catalogs`, `not_modified_reads_nothing` |
| FR-010 window and pruning | `guide/window.rs` unit tests; `tests/guide.rs::expired_programmes_are_pruned` |
| FR-011 matching | `tests/guide.rs::id_match_ignores_case`, `name_match_only_when_unique`, `id_match_beats_name_match`, `first_added_guide_wins` |
| FR-012, FR-013, SC-005 times | `guide/xmltv.rs` time tests (offsets, no offset, short forms, missing stop); Vitest time formatting across a DST change |
| FR-014–FR-017 display | Vitest `NowNext.test.tsx`, `ChannelDetailPanel.test.tsx`, `PlayerView.test.tsx`, `HomePage.test.tsx` |
| FR-019 playlist guide address | `discovery/m3u.rs` header tests; `tests/guide.rs::playlist_guide_offer`; Vitest SourceRow |
| FR-020, SC-006 privacy | `tests/guide.rs::summaries_and_logs_carry_no_address_or_titles`; no request other than the guide address |
| SC-001, SC-003 speed | `tests/guide.rs::now_next_is_fast_with_the_largest_guide`; Discover and Home timing tests unchanged |
| Migration | `tests/migrations.rs::v6_upgrades_to_v7_with_a_backup` |

## Manual scenarios

Use the dev build and back up `%APPDATA%\dev.streamshelf.desktop` first. A small sample guide for
the test playlist is in `docs/samples/guide_sample.xml` (added in this feature).

| ID | Scenario | Steps | Expected | Covers |
|---|---|---|---|---|
| G1 | Add a file guide | Settings → TV guide → Add guide file…, the sample | Report with counts and matches; row shows "Added by you" or the file's credit | US2 |
| G2 | Now and Next | Open a matched channel's details; play it | Now with times, bar and time left; Next; the same in the player; hero on Home | US1 |
| G3 | Web guide | Add a real XMLTV address you are allowed to use; Refresh now twice | Read, then "not modified" or a re-read; failure keeps data | US2, FR-007 |
| G4 | Off, remove | Turn the guide off, then remove it | Guide sections disappear at once; channels unchanged | FR-006 |
| G5 | Playlist guide address | Add a playlist whose header has `url-tvg` | Source row offers Add this guide with the host; nothing is fetched until confirmed | US3 |
| G6 | Keyboard, contrast, text size | Tab through details and player with a guide; High Contrast; 200% text | Readable, focus visible, nothing cut off | FR-021 |

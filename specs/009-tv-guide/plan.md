# Implementation Plan: TV Guide

**Branch**: `009-tv-guide` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/009-tv-guide/spec.md`

## Summary

Add user-added XMLTV guide sources (file or web address, plain or gzip) and show **Now** and
**Next** for matched channels in their details, the player and the Home hero. Guides are read with
a streaming XML parser that refuses document type declarations and unknown entities, through
counting readers that enforce download, unpacked, channel and programme limits; each read replaces
the guide's data in one transaction. Programmes are stored as UTC moments in a 6-hours-back /
3-days-ahead window (migration 0007, schema v7). Matching happens per channel at lookup time: guide
ID ignoring case, then a unique exact name. Web guides refresh with catalogs during checks when
older than 12 hours. Playlist headers that name a guide get an **Add this guide** offer.

## Technical Context

**Language/Version**: Rust stable 2024 edition (MSVC); TypeScript 5 (strict)

**Primary Dependencies**: existing Tauri 2, rusqlite, reqwest (via `net::fetch`), chrono, ts-rs;
React 19, Zustand, Tailwind 4. **New**: `quick-xml` (streaming XML, R1) and `flate2` (gzip, R2).

**Storage**: SQLite; migration `0007_tv_guide` (v6 → v7) with the 007 pre-upgrade backup

**Testing**: `cargo test` (unit tests with fixture guides in `src-tauri/tests/fixtures/guides/`,
integration tests in `tests/guide.rs` with local wiremock servers); Vitest with mockIPC

**Target Platform**: Windows 10/11 desktop (WebView2)

**Project Type**: Desktop app (Tauri: Rust backend + React frontend)

**Performance Goals**: `get_now_next` < 20 ms with 20,000 guide channels and 1,000,000
programmes; a 100 MB compressed guide read within 2 minutes; no change to Discover/Home timings

**Constraints**: download ≤ 100 MB, unpacked ≤ 500 MB, ≤ 20,000 channels, ≤ 1,000,000 programmes;
no DOCTYPE or custom entities; addresses stay in the backend; logs host-only; no network except
user-added guide addresses

**Scale/Scope**: up to 50,000 channels and the guide limits above; 9 new commands; one new Settings
section and three display places

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | How this plan complies | Status |
|---|---|---|
| I. Lawful sources | Guides are added only by the user (file, address, or a confirmed playlist offer); none ships or is enabled by default; attribution kept and shown | ✅ Pass |
| II. Untrusted input & least privilege | Streaming parse with DOCTYPE/entity refusal, size/count limits while reading, catalog address rules (no local addresses, redirects re-checked, timeouts), nothing referenced is fetched, text sanitized and shown as plain text; no new capability; file picker in Rust | ✅ Pass |
| III. Honest health | Guide data never changes health or hides channels (FR-018); stale guides say "No guide information right now" | ✅ Pass |
| IV. Tests alongside every unit | Parser, time handling, limits, matching, window/pruning, repository and migration each get unit/integration tests with local fixtures and local servers; UI tests for every display place | ✅ Pass |
| V. Layered architecture & typed contracts | `guide/` module (parse, times, window) and `db/guides.rs` without Tauri types; thin commands; ts-rs types; `get_now_next` is one small payload | ✅ Pass |
| VI. Local-first & migrations | Data in SQLite via versioned migration 0007 with backup; no telemetry | ✅ Pass |
| VII. Responsive delivery | Guide reads run off the main thread under the import lock; refresh joins the cancellable check; display queries are indexed single-channel lookups | ✅ Pass |
| Platform & accessibility | Progress as text and bar, named for screen readers, contrast-theme colours, wraps at 200% | ✅ Pass |
| New dependencies need a reason | `quick-xml` (streaming, safe XML) and `flate2` (gzip) — research.md R13 | ✅ Pass |

**Post-design re-check (after Phase 1)**: still passing; nothing in Complexity Tracking.

## Project Structure

### Documentation (this feature)

```text
specs/009-tv-guide/
├── plan.md
├── research.md          # R1–R13
├── data-model.md        # migration 0007, types
├── quickstart.md        # gate, coverage map, G1–G6
├── contracts/
│   ├── commands.md
│   └── ui.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
src-tauri/
├── Cargo.toml                       # + quick-xml, flate2
├── src/
│   ├── guide/
│   │   ├── mod.rs                   # + limits, read pipeline (bytes → gzip? → counted → parse)
│   │   ├── xmltv.rs                 # + streaming parser, refusals, report
│   │   ├── times.rs                 # + XMLTV time parsing
│   │   └── names.rs                 # + id_key / name_key
│   ├── guide_fetch.rs               # + add/refresh web guides, refresh_due (like catalog_fetch)
│   ├── db/
│   │   ├── migrations/0007_tv_guide.sql  # + tables, index, sources.guide_url
│   │   ├── guides.rs                # + store/replace, list, enable, remove, prune, now_next
│   │   └── mod.rs                   # ~ migration list
│   ├── discovery/m3u.rs             # ~ url-tvg / x-tvg-url from #EXTM3U
│   ├── db/channels.rs, db/sources.rs # ~ store guide_url; SourceSummary.guideOffer
│   ├── models/guide.rs              # + GuideSummary, GuideReport, GuideError, GuideOutcome, NowNext
│   ├── state/guides.rs              # + AppState methods
│   ├── commands/guides.rs           # + 9 commands
│   ├── scan/run.rs                  # ~ refresh due guides after catalogs
│   └── lib.rs                       # ~ register commands; prune at startup
└── tests/
    ├── fixtures/guides/             # + sample, gzip, hostile files
    └── guide.rs                     # + integration tests

src/
├── features/settings/guides/        # + GuidesSection, GuideRow, AddGuideDialog, GuideReportView
├── components/NowNext.tsx           # + shared Now/Next block (full and compact)
├── components/ChannelDetailPanel.tsx  # ~ NowNext
├── features/player/PlayerView.tsx   # ~ compact Now in the top bar, Next in info
├── features/home/HomeHero.tsx       # ~ Now line
├── features/settings/sources/SourceRow.tsx  # ~ Add this guide offer
├── lib/tauri.ts                     # ~ wrappers
└── lib/bindings/                    # ~ regenerated

docs/samples/guide_sample.xml        # + small sample for manual checks
README.md, Help, product spec        # ~ TV guide docs; §15 item 3 decided
```

**Structure Decision**: the existing Tauri layout. Parsing and time logic live in a Tauri-free
`guide/` module; storage in `db/guides.rs`; fetching mirrors `catalog_fetch.rs` and reuses
`net::fetch`; the UI reuses the Sources section's patterns.

## Complexity Tracking

No constitution violations to justify.

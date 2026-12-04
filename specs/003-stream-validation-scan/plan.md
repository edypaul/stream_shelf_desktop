# Implementation Plan: Stream Validation and Scan Lifecycle

**Branch**: `003-stream-validation-scan` | **Date**: 2026-12-04 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/003-stream-validation-scan/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow.

## Summary

Check whether each channel's stream really works, keep those results fresh in the background, and
show only working channels by default. This plan also lets users add catalogs by web address.

- **Safe networking**: one shared HTTP client never reaches local or private addresses. A
  filtering DNS resolver, IP-literal checks and per-hop redirect checks enforce this, proxies are
  disabled, and every request has a timeout and a size cap
  ([research.md](research.md) R1, R2).
- **Media-aware check**: a check probes HLS (first variant, last segment), DASH (init segment) or
  a direct stream, and recognizes audio/video data by its signature. DRM is reported as
  "Protected stream" and never bypassed (R3).
- **Honest results**: each check ends Working, Unstable or Not working, with a reason code and a
  temporary/confirmed kind. Backoff scheduling is computed from the current settings (R4, R5).
- **Scan engine**: one scan at a time, cancellable, bounded globally and per host (2 concurrent
  requests, 0.5 s apart). A single stream is checked once per scan even when several sources
  list it. Results are written in batches, and an offline guard protects stored health (R6).
- **Web catalogs**: catalogs are downloaded with conditional requests, imported through the
  Phase 2 pipeline, and refreshed at scan start (R7).
- **Events**: two versioned events, `scan-status` and `channel-health-updated`, keep the UI live
  without polling (R8).
- **UI**: a scan status indicator on every screen and the first-scan notice; the Settings scan
  controls come alive. The channel list gets health chips, a default "Working & unstable" filter,
  and details with Check again; the Sources rows get web-catalog controls.
- **Schema**: migration `0003_scan_lifecycle` (v3) adds failure kind and backoff counters, web
  refresh fields and a `scans` table ([data-model.md](data-model.md)).

## Technical Context

**Language/Version**: Rust stable 1.100 (MSVC, edition 2024) and TypeScript 6 (strict)

**Primary Dependencies**:
- **Existing**: Tauri 2 (tokio runtime), rusqlite 0.43, rusqlite_migration, ts-rs, `url`,
  React 19, Zustand, Radix, `@tanstack/react-virtual`, `lucide-react`.
- **New**: `reqwest` 0.13 (rustls; already compiled transitively), `tokio` (direct: `sync`,
  `time`, `macros`), `tokio-util` (`CancellationToken`), `roxmltree` (DASH), and `wiremock` as a
  dev-dependency. See research.md "Dependencies added".

**Storage**: SQLite. Schema goes from v2 to v3 through migration `0003_scan_lifecycle`, which is
additive ([data-model.md](data-model.md)).

**Testing**:
- **Rust unit tests**: address classification, HLS/DASH parsing, media signatures, reason
  classification, scheduling, redirect policy.
- **Rust integration tests** against local `wiremock` servers:
  - `tests/stream_checks.rs`
  - `tests/scan_lifecycle.rs`
  - `tests/web_catalogs.rs`
  - `tests/migrations.rs` (upgrade)
- **Vitest with `mockIPC`** and mocked events, for the UI.
- **Excluded**: no public internet in automated tests.

**Target Platform**: Windows 10 1809+ / 11 x64, WebView2

**Project Type**: desktop-app (Tauri: Rust backend + React frontend)

**Performance Goals**:
- Stored channels and health appear within 2 s at start-up with 10,000 channels (SC-003).
- The UI responds within 0.5 s during a 2,000-channel scan (SC-004).
- Stop takes effect within 5 s (SC-005).
- The webview receives about 5 events per second at most.

**Constraints**:
- No local or private addresses are contacted.
- Requests are capped at 2 MB for manifests, 1 MB for media samples and 20 MiB for catalogs.
- Requests time out after the Network timeout setting (60 s for catalogs).
- Per host: at most 2 concurrent requests, at least 0.5 s apart.
- No stream or catalog address appears in logs or the webview (hosts and host + path only).
- Capabilities stay `core:default` and `log:default`.

**Scale/Scope**:
- 6 new commands and 4 changed commands.
- 2 events and 1 migration.
- About 6 new Rust modules (`net/`, `validation/`, `scan/`, `catalog_fetch.rs`).
- 1 global UI component (the status indicator) and a few dialogs.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

Checked against constitution v1.1.0.

| Principle | Gate | Status |
|---|---|---|
| I. Lawful Sources | Only sources the user added are checked or downloaded. Catalogs are read only from the address given, with no link following. No catalog is bundled or enabled by default. Web sources are labelled "User-provided". DRM, auth and region blocks are reported, never bypassed (R3, R4) | ✅ Pass |
| II. Untrusted Input & Least Privilege | http/https only; private, loopback and link-local addresses are blocked through a filtering resolver, IP-literal checks and per-hop redirect checks; proxies are off (R2). Every request has a timeout and a size cap. Nothing from a response is executed. Automatic checks of added sources run only while Scan on startup is on and after the first-scan notice (v1.1.0 Principle II; FR-026, R9). Logs carry hosts only (R11). No new capabilities | ✅ Pass |
| III. Honest Health | Working requires a recognized media sample; HTTP 200 is never enough (R3). Five states, each with a label and icon, plus last-checked time. Failed channels are hidden by the default filter, never deleted. Temporary and confirmed failures are distinguished. Per-host limits, spacing and exponential backoff apply (R4 to R6) | ✅ Pass |
| IV. Tests Alongside (NON-NEGOTIABLE) | Every classifier, parser and scheduler has unit tests. Integration tests use local `wiremock` servers only, cover each reason, the host limits, Stop, offline and web catalogs, and include the v2 → v3 upgrade test. The UI is tested with `mockIPC` and mocked events (R12) | ✅ Pass |
| V. Layered Architecture & Typed Contracts | `net/`, `validation/` and `scan/` are Tauri-free (the scan engine reports through a small trait that the command layer implements with `AppHandle::emit`). Commands stay thin. Command and event types are generated by ts-rs with a versioned payload; event batches have at most 200 updates; channel lists stay paged | ✅ Pass |
| VI. Local-First & Migrations | Additive migration 0003 with an upgrade test. History is pruned to 20 rows or 30 days per channel. Playlists are untouched. No telemetry | ✅ Pass |
| VII. Responsive, Incremental | Scans run in tokio tasks off the UI thread. Writes are batched (100 results or 500 ms). Concurrency is bounded and configurable, and the scan is cancellable within 5 s. Stored data is shown before any network activity. Only Phase 3 scope is included: no playback, search or logo caching | ✅ Pass |
| Tech constraints | Same stack. The new crates are justified in research.md, and no new frontend packages are added | ✅ Pass |
| Workflow gates | [quickstart.md](quickstart.md) lists fmt, clippy, cargo test, lint, typecheck, vitest, build and the bindings drift check. The README gains "Checking channels" and "Web catalogs" notes | ✅ Pass |

**Post-design re-check (after Phase 1 artifacts)**: ✅ All gates still pass.
- The only network input from the webview is the catalog address in `add_source_from_url`, and
  Rust validates it before any request.
- No command can relax `NetPolicy`. The test-only policy is never built by command code, and a
  unit test asserts this.
- No Complexity Tracking entries are needed.

## Project Structure

### Documentation (this feature)

```text
specs/003-stream-validation-scan/
├── plan.md              # This file
├── research.md          # Phase 0 output (R1–R12)
├── data-model.md        # Phase 1 output (migration 0003, health fields, web sources, scans)
├── quickstart.md        # Phase 1 output (gate + manual scenarios S1–S14)
├── contracts/
│   ├── commands.md      # 6 new commands + changed types
│   ├── events.md        # scan-status, channel-health-updated
│   └── ui.md            # health chips, status indicator, notice, filters, web catalogs
├── checklists/
│   └── requirements.md  # Spec quality checklist
└── tasks.md             # /speckit-tasks output (not created here)
```

### Source Code (repository root)

New (+) and changed (~) files only.

```text
docs/samples/health_samples.m3u              # + manual test entries (quickstart.md)
README.md                                    # ~ checking channels, web catalogs, privacy note

src-tauri/
├── Cargo.toml                               # ~ reqwest, tokio, tokio-util, roxmltree; wiremock (dev)
├── src/
│   ├── lib.rs                               # ~ ScanManager in state; register commands; mark stale running scans
│   ├── errors.rs                            # ~ new ImportRejectReason variants
│   ├── state.rs                             # ~ holds Arc<ScanManager>, shared HTTP client
│   ├── net/                                 # + Tauri-free networking
│   │   ├── mod.rs                           #   NetPolicy (strict / for_tests), client builder
│   │   ├── address.rs                       #   public-address table, URL safety (R2)
│   │   ├── resolver.rs                      #   filtering DNS resolver
│   │   ├── fetch.rs                         #   bounded GET with redirect policy, size caps, timing
│   │   └── host_gate.rs                     #   per-host semaphore + spacing
│   ├── validation/                          # + Tauri-free, no DB
│   │   ├── mod.rs                           #   check_stream(url, ctx) -> CheckOutcome (stages, R3)
│   │   ├── hls.rs                           #   playlist kind, first variant, last segment, key/DRM
│   │   ├── dash.rs                          #   MPD → protection, init/media URL
│   │   ├── sniff.rs                         #   media signatures
│   │   ├── classify.rs                      #   errors/statuses → reason + kind (R4)
│   │   └── schedule.rs                      #   due/next_check_at, Unstable rule (R4, R5)
│   ├── scan/                                # + scan engine (Tauri-free)
│   │   ├── mod.rs                           #   ScanManager: start/cancel/status, ScanReporter trait
│   │   ├── run.rs                           #   refresh catalogs → select due → dedupe → check
│   │   └── writer.rs                        #   batched result writes, offline guard
│   ├── catalog_fetch.rs                     # + download web catalog (conditional GET) → ingest
│   ├── ingest.rs                            # ~ Target::NewWeb, apply refresh
│   ├── db/
│   │   ├── mod.rs                           # ~ register 0003
│   │   ├── migrations/0003_scan_lifecycle.sql   # +
│   │   ├── health.rs                        # + due candidates, record results, history, prune
│   │   ├── scans.rs                         # + scan rows, last scan, keep 50
│   │   ├── channels.rs                      # ~ health filter + hiddenCount, detail additions
│   │   └── sources.rs                       # ~ kind, web fields, health totals, refresh status
│   ├── models/
│   │   ├── health.rs                        # + HealthReason, FailureKind, CheckStage, HealthFilter, HealthCheckEntry, HealthTotals
│   │   ├── scan.rs                          # + ScanStatus, ScanSummary, events payloads
│   │   ├── channel.rs, source.rs, settings.rs, import.rs   # ~ new fields/variants
│   └── commands/
│       ├── scan.rs                          # + start_scan, cancel_scan, get_scan_status, check_channel; Tauri event reporter
│       ├── sources.rs                       # ~ add_source_from_url, refresh_source
│       └── channels.rs                      # ~ filter argument
└── tests/
    ├── fixtures/media/                      # + generated TS/fMP4/HTML/MPD/HLS bytes
    ├── common/mod.rs                        # + wiremock helpers, test NetPolicy, temp DB
    ├── stream_checks.rs                     # + one test per reason + stages
    ├── scan_lifecycle.rs                    # + stop, host limits, offline, dedupe, source disabled, logs
    ├── web_catalogs.rs                      # + add, duplicate, blocked, 304, refresh failure
    └── migrations.rs                        # ~ v2 → v3

src/
├── lib/tauri.ts                             # ~ new wrappers + onScanStatus / onChannelHealthUpdated
├── lib/bindings/                            # ~ regenerated
├── stores/scanStore.ts                      # + status, start/stop, notice flow, live health map
├── stores/sourcesStore.ts                   # ~ addFromUrl, refresh, health totals
├── components/
│   ├── NavSidebar.tsx                       # ~ mounts ScanStatusIndicator
│   ├── ScanStatusIndicator.tsx              # +
│   ├── ScanNoticeDialog.tsx                 # +
│   └── HealthChip.tsx                       # + label + icon + checked time
├── components/AppShell.tsx                   # ~ request startup scan after stored data is shown
└── features/settings/
    ├── SettingsPage.tsx, settingsRules.ts   # ~ Check now/Stop, drop future hints
    └── sources/
        ├── AddCatalogDialog.tsx             # +
        ├── SourceRow.tsx, SourcesSection.tsx   # ~ web kind, refresh, totals
        ├── SourceChannelsPage.tsx           # ~ filter, hidden count, health, detail additions
        └── *.test.tsx                       # + / ~
```

**Structure Decision**: these modules follow the product spec §8 layout.
- **Rust**: networking, validation and scanning are separate Tauri-free modules, so each can be
  unit-tested without a window (constitution Principle V). The scan engine reports progress
  through a `ScanReporter` trait. Commands implement it with Tauri events, and tests implement it
  with an in-memory recorder.
- **Frontend**: the global indicator and notice sit beside the navigation, health display is a
  shared component, and source and channel changes extend the Phase 2 files.

## Complexity Tracking

No constitution violations; table intentionally empty.

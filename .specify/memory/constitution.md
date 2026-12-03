<!--
Sync Impact Report
- Version change: (template, unversioned) → 1.0.0
- Modified principles: n/a (initial ratification; all placeholders replaced)
- Added principles:
  I. Lawful Sources & Content Boundaries
  II. Untrusted Input & Least Privilege
  III. Honest Health: Validate Before "Playable"
  IV. Tests Alongside Every Unit (NON-NEGOTIABLE)
  V. Layered Architecture & Typed Contracts
  VI. Local-First Data & Migrations
  VII. Responsive, Incremental Delivery
- Added sections: Technology & Platform Constraints; Development Workflow & Quality Gates; Governance
- Removed sections: none
- Templates reviewed: plan-template.md (Constitution Check gate reads this file at runtime — no edit
  needed), spec-template.md, tasks-template.md (test-first task ordering compatible) — ✅ no changes
- Deferred TODOs: none
- Source: docs/StreamShelf_Product_Specification.md §§3, 6.4, 8, 10, 11, 12, 16
-->
# StreamShelf Constitution

## Core Principles

### I. Lawful Sources & Content Boundaries

- The app MUST NOT bypass DRM, authentication, subscriptions, paywalls, or geographic restrictions.
- Discovery MUST use only explicitly configured catalog providers and user-imported files. A
  general-purpose crawler that follows arbitrary links MUST NOT be built.
- New providers MUST be added as reviewed adapters with a stable ID, attribution, and a terms or
  license URL recorded in the source definition.
- The app stores and opens stream URLs; it MUST NOT redistribute or re-host stream content.
- Every channel record MUST keep its source attribution (`source_id`, `source_url`).

Rationale: the product is viable only if it stays within the usage terms of the catalogs it indexes.

### II. Untrusted Input & Least Privilege

- Catalog data, imported playlists, and all network responses MUST be treated as untrusted input:
  validate size, schema/version, required fields, and URLs before use.
- Only `http` and `https` stream URLs are allowed by default. Private, loopback, and link-local
  targets MUST be blocked (SSRF protection); redirects and DNS results MUST be revalidated. Any
  local-stream exception MUST be an explicit, documented user setting.
- Every request MUST have a timeout and a response-size limit.
- Tauri capabilities MUST be the minimum required. Broad filesystem or shell access MUST NOT be
  enabled. File import/export MUST go through native dialogs.
- Scripts or binaries from catalogs or imported files MUST NEVER be executed. Imported URLs MUST
  NOT be fetched or played automatically.
- Logs MUST NOT contain secrets, tokens, or full URLs that may carry them; redact query strings
  and credentials.

Rationale: the app ingests third-party data from the open internet onto a user's desktop.

### III. Honest Health: Validate Before "Playable"

- A channel MUST NOT be shown as playable until it passes the validation policy. An HTTP 200
  alone is never sufficient proof of a playable stream.
- No stream may be hardcoded or seeded as "working" without validation.
- Health is one of `unknown`, `checking`, `healthy`, `degraded`, `unavailable`, and MUST be shown
  with a "last checked" time. The UI MUST NOT claim a stream is guaranteed to work.
- Failed channels MUST NOT be deleted; they are hidden from default playable views and remain
  reachable via an "unavailable" filter and in playlists as marked entries.
- Temporary network failures MUST be distinguished from confirmed dead streams.
- Validation MUST enforce per-host concurrency limits, request spacing, and exponential backoff.

Rationale: reliability over quantity is the product's core promise.

### IV. Tests Alongside Every Unit (NON-NEGOTIABLE)

- Every parser, normalizer, sanitizer, validator, ID/dedup routine, and repository MUST ship with
  automated tests in the same change. For these units, tests SHOULD be written first and observed
  failing before implementation.
- Automated tests MUST use local fixture catalogs and controlled local HTTP test servers; they MUST
  NOT depend on live third-party streams or the public internet.
- Malformed input cases (bad M3U entries, invalid JSON, bad URLs) MUST be covered.
- Database migrations MUST be exercised by integration tests.
- UI behavior that a phase's acceptance criteria depend on MUST have component or UI tests.

Rationale: the backend is dominated by parsing and validation of messy input, where regressions are
silent without tests.

### V. Layered Architecture & Typed Contracts

- Rust domain logic (discovery, normalization, validation, persistence) MUST be independent of the
  UI and of Tauri command glue, so it can be unit-tested without a window.
- The frontend MUST call the backend only through a typed command bridge (`src/lib/tauri.ts`);
  request/response uses Tauri commands, long-running work reports through events.
- Command and event payloads MUST be typed on both sides and versionable. Large collections MUST be
  paginated, never sent in a single event.
- Code MUST be organized as small, focused modules following the layout in spec §8; monolithic
  files are not acceptable.
- Backend errors MUST be mapped to safe, user-readable messages at the command boundary.

Rationale: a clear boundary keeps scanning, persistence, and UI independently testable and
replaceable.

### VI. Local-First Data & Migrations

- All data (channels, sources, playlists, history, settings) MUST be stored locally in SQLite. No
  account is required.
- Every schema change MUST be a versioned migration, from the first table onward. Ad-hoc schema
  edits are forbidden.
- Playlists MUST preserve order and channel references across scans; a channel that disappears
  from all sources remains as an unresolved playlist entry. Deleting a playlist MUST NOT delete
  channel records.
- Telemetry MUST NOT be included in the MVP. Any future telemetry MUST be opt-in and documented.
- Original source values (e.g., `original_name`) MUST be preserved alongside normalized values.

Rationale: user data must survive refreshes, upgrades, and source churn, and stay private.

### VII. Responsive, Incremental Delivery

- Scanning and validation MUST run in the background, MUST be cancellable, and MUST NOT block
  browsing or interrupt playback. Cached data MUST be shown before any network work completes.
- Concurrency MUST be bounded and configurable; database writes SHOULD be batched.
- Work proceeds one delivery phase (spec §13) at a time. A phase is not complete until its
  acceptance criteria are demonstrated and reviewed; the next phase MUST NOT start before that.
- Prefer the simplest design that meets the current phase; speculative abstractions require a
  documented justification in the plan's Complexity Tracking.

Rationale: a responsive app and a reviewable, phase-by-phase history beat a big-bang build.

## Technology & Platform Constraints

- Target: Windows 10/11 desktop, using **Tauri 2** with the system WebView2 runtime.
- Backend: Rust stable (MSVC toolchain), SQLite with embedded migrations.
- Frontend: React + TypeScript (strict mode) + Vite + Tailwind CSS, one accessible component
  library used consistently, and a lightweight state store (e.g., Zustand).
- Dependencies MUST be current stable releases compatible with Tauri 2; new dependencies require a
  stated reason in the plan.
- Visual direction is Netflix-inspired but MUST NOT copy Netflix branding, logos, or assets.
- Accessibility: full keyboard navigation, visible focus states, labeled icon-only controls,
  sufficient contrast, health state never conveyed by color alone, respect reduced-motion, and
  support Windows display scaling.

## Development Workflow & Quality Gates

- Each delivery phase follows the Spec Kit flow: specify → clarify → plan → tasks → analyze →
  implement, with artifacts committed under `specs/`.
- `docs/StreamShelf_Product_Specification.md` is the product source of truth; when a deliberate
  product decision changes, that document MUST be updated in the same change.
- Before a phase is marked done, all of the following MUST pass:
  - `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`
  - frontend lint, `tsc --noEmit`, and frontend tests
  - the app launches via `npm run tauri dev` on Windows
- `README.md` MUST document setup and development commands and be kept current.
- Decisions and assumptions MUST be recorded (in the feature's `plan.md`/`research.md` or the
  product spec), not left only in chat.
- Commits are small and scoped to one phase; secrets and local databases MUST NOT be committed.

## Governance

- This constitution supersedes other development practices for this repository. Every plan's
  Constitution Check and every review MUST verify compliance; violations MUST be either fixed or
  justified in the plan's Complexity Tracking table.
- Amendments are made via `/speckit-constitution`, recorded with a Sync Impact Report, and
  committed with a message stating the new version.
- Versioning follows semantic versioning: MAJOR for removing or redefining a principle, MINOR for
  adding a principle/section or materially expanding guidance, PATCH for clarifications.
- Compliance is reviewed at the end of every delivery phase before the next phase begins.
- Runtime development guidance for agents lives in `CLAUDE.md` (when created) and MUST NOT
  contradict this constitution.

**Version**: 1.0.0 | **Ratified**: 2026-12-03 | **Last Amended**: 2026-12-03

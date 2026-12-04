# Contract: Tauri Commands (Phase 3 additions and changes)

Extends [002 contracts/commands.md](../../002-catalog-ingestion/contracts/commands.md). Every
type is generated with ts-rs into `src/lib/bindings/`, and the frontend calls commands only
through `src/lib/tauri.ts`. Errors are `AppError` with a safe message. No command takes a file
path, and none returns a stream address. Only `add_source_from_url` accepts a catalog address.

## New commands

### `start_scan(trigger: ScanTrigger, force: boolean) -> ScanStatus`

- `trigger`: `"startup"` or `"manual"`.
- **Startup**: the first `startup` request in a process starts a scan only if Scan on startup is
  on; any later `startup` request returns the current status without starting anything
  (research R6).
- **Already running**: if a scan is running, returns its status and starts nothing (FR-014).
- **`force: true`**: checks every enabled channel, not only due ones (Check now on an up-to-date
  catalog).
- **Notice**: the backend does not enforce the first-scan notice; the frontend shows it before
  calling (research R9).
- **Errors**: `data_store_unavailable`.

### `cancel_scan() -> ScanStatus`

- Requests a stop. It returns at once with `state: "stopping"`, or `"idle"` when no scan was
  running. A final `scan-status` event follows with `state: "idle"` and the stored `lastScan`
  outcome `stopped`, within 5 seconds (FR-015).

### `get_scan_status() -> ScanStatus`

- The current snapshot; used on start-up and after a webview reload.

### `check_channel(channel_id: string) -> ChannelDetail`

- Checks one channel now, even during a scan (FR-025). Stores the result like a scan result and
  returns the refreshed detail. It completes within 2 × Network timeout (the per-check deadline,
  research R3).
- **Errors**:
  - `not_found` when the channel no longer exists
  - `validation` when its source is turned off
  - `data_store_unavailable`

### `add_source_from_url(url: string, display_name: string | null) -> ImportOutcome`

- Downloads and imports a web catalog (FR-030 to FR-031) and returns
  `{status: "imported", source, report}`. It never returns `cancelled`.
- **Errors**:
  - `validation` when the address is invalid, has credentials or is too long, or when the name is
    out of range
  - `import_rejected` with `rejectReason`:
    - Phase 2 reasons: `file_too_large`, `too_many_entries`, `not_a_playlist`,
      `no_valid_entries`
    - new reasons: `already_added`, `blocked_address`, `download_failed`
  - `busy` when another import or refresh runs
- **Messages** name the host only, for example: "Couldn't download the catalog from
  example.com: Server error."

### `refresh_source(source_id: string) -> RefreshOutcome`

- Refreshes one web catalog now (FR-032, US4-6), outside any scan.
- **Errors**:
  - `not_found`
  - `validation` when the source is a file source
  - `import_rejected` (as above)
  - `busy`

## Changed commands

### `list_source_channels(source_id, offset, limit, filter: HealthFilter) -> ChannelPage`

- `filter` is new; the frontend default is `"playable"`.
  - `playable`: `healthy` and `degraded`
  - `all`
  - `unavailable`
  - `unknown`
- `ChannelPage` gains `hiddenCount`: the source's enabled channels not matched by the filter
  (FR-022).
- Sort order stays cleaned name, then ID.

### `update_settings(patch)` / `get_settings()`

- `Settings` and `SettingsPatch` gain `scanNoticeAcknowledged: boolean` (research R9).

### `list_sources()` and the source returned by other commands

- `SourceSummary` gains `kind`, `catalogDisplay`, `lastRefreshAt`, `lastRefreshError` and
  `healthTotals` (below).

### `update_source_from_file(source_id)`

- Returns `validation` for a web catalog source. Web catalogs refresh from their address instead.

### `remove_source(source_id)`, `set_source_enabled(...)`

- These are also allowed during a scan. The scanner stops writing results for that source from
  then on (FR-020).

## Types

```ts
type ScanTrigger = "startup" | "manual";
type ScanState = "idle" | "running" | "stopping";
type ScanPhase = "refreshing_catalogs" | "checking";
type ScanOutcome = "running" | "finished" | "stopped" | "offline" | "failed";

type ScanSummary = {
  startedAt: string; endedAt: string | null; trigger: ScanTrigger; outcome: ScanOutcome;
  checked: number; healthy: number; degraded: number; unavailable: number;
  catalogsRefreshed: number; catalogsFailed: number;
};

type ScanStatus = {
  state: ScanState;
  trigger: ScanTrigger | null;
  phase: ScanPhase | null;
  startedAt: string | null;
  due: number;            // streams to check in this scan
  checked: number;
  healthy: number; degraded: number; unavailable: number;   // this scan so far
  notice: string | null;  // e.g. "No internet connection — health was not changed"
  lastScan: ScanSummary | null;
};

type HealthReason =
  | "not_found" | "access_denied" | "http_error" | "rate_limited" | "server_error"
  | "timeout" | "connection_failed" | "dns_failed" | "blocked_address"
  | "too_many_redirects" | "invalid_address" | "not_media" | "unsupported_format"
  | "protected" | "slow" | "recently_unreachable";
type FailureKind = "temporary" | "confirmed";
type CheckStage = "address" | "safety" | "response" | "media" | "sample";
type HealthFilter = "playable" | "all" | "unavailable" | "unknown";
type HealthTotals = { healthy: number; degraded: number; unavailable: number; unknown: number };

// ChannelSummary gains:
//   lastCheckedAt: string | null; healthReason: HealthReason | null; failureKind: FailureKind | null
// ChannelDetail gains:
//   nextCheckAt: string | null;   // null when the source is off
//   recentChecks: HealthCheckEntry[]  // newest first, at most 5
type HealthCheckEntry = {
  checkedAt: string; status: "healthy" | "degraded" | "unavailable";
  stage: CheckStage | null; reason: HealthReason | null; failureKind: FailureKind | null;
  durationMs: number;
};

// ChannelPage gains: hiddenCount: number

type SourceKind = "file" | "web";
// SourceSummary gains:
//   kind: SourceKind;
//   catalogDisplay: string | null;      // web only: host + path
//   lastRefreshAt: string | null;       // web only
//   lastRefreshError: { reason: HealthReason | ImportRejectReason | "busy"; at: string } | null;
//   healthTotals: HealthTotals;

type RefreshOutcome =
  | { status: "updated"; source: SourceSummary; report: ImportReport }
  | { status: "not_modified"; source: SourceSummary };

// ImportRejectReason gains: "already_added" | "blocked_address" | "download_failed"
```

## Security notes

- `add_source_from_url` validates the address in Rust (research R2) before any network activity.
  The webview never gets a full catalog or stream address back.
- `start_scan`, `check_channel` and `refresh_source` always use `NetPolicy::strict()`.
  No command lets the webview widen the address policy.
- No new Tauri capabilities. Commands are app commands; events use `core:default`.

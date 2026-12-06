# Research: Stream Validation and Scan Lifecycle (003)

Decisions for [plan.md](plan.md). The Technical Context had no open questions after the spec
clarifications (Q1 = B, Q2 = A), so each item below records a design choice with its reason and the
alternatives considered.

## R1 — HTTP client

- **Decision**: `reqwest` 0.13 (already in the dependency tree through Tauri plugins), used as a
  direct dependency on Tauri's tokio runtime. One shared client is built with:
  - rustls TLS
  - no cookie store
  - **proxies disabled** (`no_proxy`), so every host name goes through our resolver (R2)
  - automatic decompression off (`Accept-Encoding: identity`), so size limits count real bytes
  - a manual redirect policy (R2)
  - a generic user agent: `StreamShelf/<version> (stream check)`
  - per-request timeouts from the **Network timeout** setting; catalog downloads use 60 s
- **Rationale**: async, mature, supports a custom DNS resolver and a custom redirect policy, which
  are both needed for the address-safety rules. Reusing the version already compiled adds little
  build time.
- **Alternatives**: `ureq` (blocking; one thread per check; no resolver hook), `hyper` directly
  (more code for redirects, TLS and timeouts), Tauri's HTTP plugin (meant for webview use; it would
  need webview capabilities).
- **Feature flags** are pinned during implementation, keeping TLS, HTTP/2 and nothing else.

## R2 — Address safety (SSRF, constitution Principle II)

- **Decision**: three layers, all in a Tauri-free `net/` module.
  1. **URL check** before any request: Phase 2 rules (http/https, host, no credentials, ≤ 2,048
     characters), plus: an IP-literal host is classified directly, and `localhost` / `*.localhost`
     are refused by name.
  2. **Filtering DNS resolver** (`reqwest::dns::Resolve`): resolves with the system resolver,
     drops every non-public address, and fails with `blocked_address` if none remain. reqwest then
     connects only to the addresses we returned, so DNS rebinding between "check" and "connect"
     is impossible.
  3. **Redirect policy**: at most 5 hops; every hop's URL goes through layer 1, and its host goes
     through layer 2 on connect.
- **Non-public addresses** (hand-written table, because `Ipv4Addr::is_global` is unstable):
  - IPv4: `0/8`, `10/8`, `100.64/10`, `127/8`, `169.254/16`, `172.16/12`, `192.0.0/24`,
    `192.168/16`, `198.18/15`, `224/4` and above, `255.255.255.255`.
  - IPv6: `::`, `::1`, `fc00::/7`, `fe80::/10`, `ff00::/8`; IPv4-mapped (`::ffff:0:0/96`) and NAT64
    (`64:ff9b::/96`) addresses are judged by their embedded IPv4 address.
- **Testability**: a `NetPolicy` value carries the rules. `NetPolicy::strict()` is the only
  constructor used by commands and the scanner. `NetPolicy::for_tests(host_map)` allows loopback
  and maps fake host names (`a.test`, `b.test`) to a local test server, so per-host rules can be
  tested. A unit test checks that the command layer builds a strict policy.
- **Alternatives**: checking the host once before the request (open to DNS rebinding); allowing
  proxies (the proxy resolves names, bypassing layer 2).

## R3 — What a check does (FR-001 to FR-005)

- **Decision**: stages run in order and stop at the first failure.
  1. **Address** and 2. **Safety**: R2.
  3. **Response**: GET, success status (2xx) after ≤ 5 redirects, within the Network timeout.
  4. **Media**: classify the first bytes read (up to 2 MB for text manifests):
     - **HLS** when the body starts with `#EXTM3U` (after a BOM or whitespace) and contains
       `#EXTINF`, `#EXT-X-STREAM-INF` or `#EXT-X-TARGETDURATION`.
       - Master playlist: take the **first** variant URI (resolved against the playlist URL) and
         fetch it.
       - Media playlist: take the **last** listed segment (the freshest one in a live window). If
         `#EXT-X-MAP` is present, fetch the map (init segment) instead.
       - `#EXT-X-KEY` with `METHOD=SAMPLE-AES` or `SAMPLE-AES-CTR`, or with a `KEYFORMAT` naming a
         DRM system (Widevine `urn:uuid:edef8ba9-…`, PlayReady `com.microsoft.playready`,
         FairPlay `com.apple.streamingkeydelivery`), means **Protected stream**.
       - `METHOD=AES-128` is standard, player-supported encryption: the segment is fetched, and a
         non-empty successful response passes stage 5 because encrypted bytes cannot be sniffed.
     - **DASH** when the body is XML whose root is `MPD` (parsed with `roxmltree`).
       - Any `ContentProtection` element means **Protected stream**.
       - Take the first video `AdaptationSet` (else the first audio one) and its first
         `Representation`. Resolve the init segment from `SegmentTemplate@initialization`
         (substituting `$RepresentationID$` and `$Bandwidth$`), `SegmentBase/Initialization`, or
         `BaseURL`, honouring `BaseURL` nesting.
       - If no init or media URL can be resolved: **Unsupported stream format** (confirmed). We
         never mark a stream Working without fetching media.
     - **Direct media** when the first bytes match a container signature (stage 5 is then already
       satisfied by these bytes).
     - Otherwise: **Not a video stream** (HTML, JSON, plain text, empty, unknown binary).
  5. **Media sample**: read at most 1 MB of the chosen segment and match a signature:
     - MPEG-TS: `0x47` at offsets 0 and 188 (allowing a leading ID3 tag)
     - fragmented MP4 / MP4: a box type of `ftyp`, `styp`, `moof`, `sidx` or `moov` in the
       first 8 bytes
     - WebM/Matroska: `1A 45 DF A3`
     - FLV: `FLV`
     - AAC ADTS: sync word `0xFFF`
     - MP3: `ID3` or frame sync
- **Content-Type** is recorded for diagnostics only. Decisions are made from the content, because
  many servers send wrong types.
- **Timing**: "time to first media data" runs from the start of the check to the first byte of the
  stage 5 sample (or of the direct stream). It decides Unstable "Slow to respond" (R4).
- **Total deadline**: one check, including every stage, the variant and segment fetches, the retry
  and host-gate waits, never runs longer than 2 × Network timeout. When the deadline is reached,
  the result is `timeout` (temporary).
- **Rationale**: this is the most a check can do without decoding video. It catches the common
  failure modes: dead hosts, error pages, expired playlists, and DRM.
- **Alternatives**: probing every variant (more load on hosts, little value); fetching the first
  segment instead of the last (often expired in live windows); using ffprobe (an external binary,
  heavy, and against the "no executables" spirit).

## R4 — Results, reasons and classification (FR-006 to FR-010)

| Situation | Reason code | Kind | User text |
|---|---|---|---|
| 404, 410 | `not_found` | confirmed | Stream not found |
| 401, 403 | `access_denied` | confirmed | Access denied (may be region-restricted) |
| Other 4xx (not 408, 429) | `http_error` | confirmed | The server refused the request |
| 408, 429 | `rate_limited` | temporary | The server is busy |
| 5xx | `server_error` | temporary | Server error |
| Timeout | `timeout` | temporary | Timed out |
| Connection refused, reset or TLS failure | `connection_failed` | temporary | Couldn't connect |
| Name lookup failed | `dns_failed` | temporary | Server not found |
| Blocked address (R2) | `blocked_address` | confirmed | Blocked: local network address |
| More than 5 redirects | `too_many_redirects` | confirmed | Too many redirects |
| Invalid address | `invalid_address` | confirmed | Invalid stream address |
| Empty or non-media content | `not_media` | confirmed | Not a video stream |
| DASH/HLS that cannot be probed | `unsupported_format` | confirmed | Unsupported stream format |
| DRM | `protected` | confirmed | Protected stream |
| Passed but slow | `slow` | — (Unstable) | Slow to respond |
| Passed, but a temporary failure in the last 3 checks | `recently_unreachable` | — (Unstable) | Recently unreachable |

- **Result**:
  - Working (`healthy`): every stage passed.
  - Unstable (`degraded`): every stage passed, but time to first media data was over half the
    Network timeout, or one of the previous 2 stored checks failed temporarily.
  - Not working (`unavailable`): any failure.
- **Retry**: a temporary failure is retried once after 2 s (still subject to host gates) before it
  is recorded.
- **Temporary banner**: a channel whose stored failure kind is `temporary` shows "May be
  temporary".
- **Alternatives**: a numeric score (hard to explain); marking a channel unavailable only after N
  failures (hides dead streams for days).

## R5 — Scheduling (FR-013)

- **Decision**: "due" is computed in Rust from stored fields (`health_status`, `last_checked_at`,
  `failure_kind`, `consecutive_failures`) and the **current** Check freshness value, rather than
  stored as a timestamp. This way changing the setting applies at once.
  - Never checked: due; priority 1.
  - Working/Unstable: due when last check ≤ now − TTL; priority 2.
  - Not working, temporary: interval = min(1 h × 2^(n−1), TTL); priority 3.
  - Not working, confirmed: interval = min(TTL × 2^(n−1), 7 days); priority 4.
  - Within a priority, oldest `last_checked_at` first.
- `next_check_at` shown in details uses the same function.
- **Force** (Check now on an up-to-date catalog, FR-014) checks every enabled channel, in the same
  priority order.
- **Load**: loading `(id, stream_key, status, kind, n, last_checked_at)` for 50,000 channels and
  filtering takes well under 100 ms.

## R6 — Scan engine (FR-011 to FR-021)

- **Decision**: a `ScanManager` (Tauri-free) held in `AppState` behind an `Arc`. Scans run as
  tokio tasks on `tauri::async_runtime`. Parts:
  - **One scan at a time**: a `Mutex<Option<RunningScan>>`. A second start returns the running
    scan's status (FR-014, US2-6).
  - **Cancellation**: a `tokio_util::sync::CancellationToken`. Every request runs under
    `select!` with the token, so Stop drops in-flight requests immediately (well under 5 s).
  - **Concurrency**: a global `Semaphore(max_concurrent_checks)`, read when the scan starts.
  - **Host gates**: a map from host name to `{Semaphore(2), next_allowed: Instant}`. Before each
    request (including variant and segment requests), a check takes the host permit and waits
    until `next_allowed`, which is then set to now + 0.5 s (FR-016). Gates are shared with
    Check again.
  - **Check slots** (amended in 004 validation, M1): before its clock starts, a check also waits
    for one of 2 check slots on its server (`HostGates::check_slot`). Without them, checks of a
    busy server queued for the host gate inside their own time, so healthy channels sharing a
    server were marked Unstable (slow), or Not working (timed out) when hundreds share one.
    The slow rule and the 2 × Network timeout limit now count only the check's own time.
  - **Duplicates**: due channels are grouped by `stream_key`. One check runs per group, and its
    result is written to every channel in the group (FR-021).
  - **Writer**: results go through an `mpsc` channel to one writer task. It batches up to 100
    results, or flushes every 500 ms, in one transaction that:
    - updates channels, `WHERE id = ? AND source_id IN (enabled sources)`, so channels of a source
      turned off or removed mid-scan are skipped (FR-020)
    - inserts `health_checks` rows
    - prunes history to the last 20 checks or 30 days per channel
  - **Offline guard** (FR-017): the first min(20, total) checks *started* are the sample; due
    streams are reordered so the sample uses as many different hosts as possible
    (`health::spread_hosts`). The writer holds every result until the whole sample has
    finished. If all sample results are `connection_failed` or `dns_failed` (results that made no request, `blocked_address` and `invalid_address`, are ignored, but at least one must fail to connect), it re-checks up to
    3 streams that were Working most recently, outside the sample (`health::recent_working`);
    their results are not stored. If none answers (or none exists), the scan is cancelled with
    outcome `offline` and the held results are discarded. Otherwise they are flushed and normal
    batching starts. *(Amended after manual run M3: counting the first 20 to finish, from
    neighbouring streams, let one dead server stall every scan.)*
  - **"Checking"** is in memory only: an in-flight set reported through events, never written to
    the database. A stop or an app close therefore needs no restore step; channels keep their
    stored health (FR-015).
  - **Catalog refresh first**: web catalogs due for refresh (R7) are refreshed one at a time
    (phase `refreshing_catalogs`) before checks are selected. A failed refresh is recorded and the
    scan continues (FR-034).
- **Check again** (FR-025): runs one check right away on the shared client and host gates
  (not the global semaphore), writes through the same transaction function, and returns the
  updated detail. It works during a scan.
- **Startup** (FR-012): the frontend asks for the startup scan once it has shown the stored data.
  The backend ignores the request after the first one per process, so a webview reload does not
  start a second startup scan.
- **Alternatives**: OS threads with a blocking client (no cheap cancellation); writing each result
  separately (database lock churn, and too many events).

## R7 — Web catalogs (FR-030 to FR-035)

- **Decision**:
  - **Add**: validate the address (R2 layer 1), refuse a duplicate (normalized WHATWG
    serialization compared against existing `location`), then download.
  - **Download**: the shared client with a 60 s total timeout, streamed into memory with a 20 MiB
    cap (exceeding it gives `file_too_large`). Then Phase 2 `parse_catalog` and `apply_import`
    (new target `NewWeb`), so the report and limits match a file import (SC-010).
  - **Stored**: `format = 'm3u'` (already allowed by the schema; `user_m3u` stays the file
    format). `location` holds the normalized full address, `ETag` and `Last-Modified` are kept,
    and the report's file name is the last path segment.
  - **Refresh**: send `If-None-Match` / `If-Modified-Since`. A `304` gives outcome
    `not_modified`: no parsing, no channel changes, and the UI shows "No changes". Any other
    success is applied like Update from file (`Target::Existing`).
  - **Due**: when the last successful refresh is older than Check freshness.
  - **Failures**: stored as `last_refresh_error` (a reason code from R4, or a Phase 2 reject
    reason) with its time. Channels are untouched.
  - **Display**: host + path only; logs show the host only (FR-035).
  - **Busy**: the Phase 2 import guard is shared. A refresh that finds an import running is
    skipped with reason `busy` and retried at the next scan.
- **Alternatives**: a separate refresh timer (the spec ties refresh to scans); storing only the
  redacted address (refreshes would break for token URLs).

## R8 — Events and frontend state (FR-018, FR-027)

- **Decision**: two Tauri events, each with a `v: 1` payload version:
  - `scan-status`: the full `ScanStatus` snapshot, sent on every state change and at most once per
    second while running.
  - `channel-health-updated`: batches of `{channelId, health, lastCheckedAt, reason}`, including
    transient `checking` entries. At most 200 per event, flushed with each writer batch (and every
    250 ms for checking markers).
- `src/lib/tauri.ts` gains typed `onScanStatus` / `onChannelHealthUpdated` wrappers around
  `listen`. The webview needs no new permission (`core:default` includes event listening).
- **Frontend**:
  - A `scanStore` (Zustand) holds the status and applies health updates.
  - The channel list patches rows it has loaded. A row whose new health no longer matches the
    filter stays visible until the next reload, so rows don't jump under the cursor; the hidden
    count updates on reload.
- **Alternatives**: polling `get_scan_status` (wasteful; delayed); one event per channel (floods
  the webview at 32 concurrent checks).

## R9 — First-scan notice (FR-026)

- **Decision**: a new settings key `scanNoticeAcknowledged` (boolean, default `false`). It isn't
  shown in the Settings form. Before any scan starts (startup or Check now), the frontend shows an
  AlertDialog when this key is `false`:
  - **Continue** sets it and starts the scan.
  - **Turn off automatic checks** sets it, turns Scan on startup off, and starts nothing (from
    Check now it starts the manual scan).
- **Rationale**: one persisted flag, using the existing settings storage, validation and tests.

## R10 — Persistence (data-model.md)

- **Decision**: migration `0003_scan_lifecycle` (schema v3). It is additive:
  - **`channels`**: `consecutive_failures`, `failure_kind`, and a filtered-paging index. The
    reason code goes in the existing `last_error` column.
  - **`health_checks`**: `failure_kind` (the reason goes in the existing `error` column).
  - **`sources`**: web catalog refresh fields, and a unique partial index on `location` for web
    catalogs.
  - **`scans`**: new table (last 50 kept).
- **Rationale**: it reuses Phase 1 columns wherever the meaning matches, and an upgrade test
  covers v2 → v3.

## R11 — Logging (FR-036, SC-008)

- **Decision**:
  - **Info**: scan start and end (trigger, outcome, counts, duration) and catalog refreshes (host
    only, outcome, report counts).
  - **Debug**: per-check host, reason code and duration.
  - URLs are never logged: the existing `stream_url::redact` / `host_of` helpers are reused, and a
    log-capture test asserts no `://` path, query string or credential appears.

## R12 — Test strategy (constitution Principle IV)

- **Rust**:
  - Unit tests for address classification, HLS/DASH parsing, signature sniffing, reason
    classification, scheduling, and the redirect policy.
  - Integration tests against `wiremock` servers using `NetPolicy::for_tests`. They cover
    working HLS, master playlists, DASH, HTML pages, 404s, slow responses, protected streams,
    redirects (including a redirect to a blocked address), temporary-then-success, offline, host
    limits (a recording responder logs request times to assert ≤ 2 concurrent and ≥ 0.5 s
    spacing), cancellation within 5 s, source-disabled-mid-scan, and web catalog add/refresh/304.
  - Media fixtures are tiny generated byte files (TS packets, an fMP4 `ftyp` box, an HTML page,
    an MPD with and without `ContentProtection`), with no real broadcast content.
- **Frontend**: Vitest with `mockIPC`, and events emitted through the mocked event API (or by
  mocking the `tauri.ts` event wrappers). Covers the status indicator, Check now/Stop, the notice,
  filters, Check again, the web catalog dialog and health chips.
- **No public internet in automated tests.** Manual scenarios use one documented public test
  stream (Apple's HLS example) plus deliberately broken addresses ([quickstart.md](quickstart.md)).

## Dependencies added

| Crate / package | Why | Notes |
|---|---|---|
| `reqwest` 0.13 | HTTP client with resolver and redirect hooks (R1, R2) | Already compiled transitively; direct dependency with TLS + HTTP/2 only |
| `tokio` 1 (`sync`, `time`, `macros`) | Semaphores, timers and `select!` for the scan engine (R6) | Already the Tauri runtime |
| `tokio-util` 0.7 | `CancellationToken` (R6) | Small, from the tokio project |
| `roxmltree` 0.20 | Read-only DASH MPD parsing (R3) | No unsafe code, no dependencies |
| `wiremock` 0.6 (dev) | Local HTTP test servers with delays and recorded requests (R12) | Tests only |

No new frontend packages. Icons come from the existing `lucide-react`.

# Feature Specification: Stream Validation and Scan Lifecycle

**Feature Branch**: `003-stream-validation-scan`

**Created**: 2026-12-04

**Status**: Draft

**Input**: User description: "Phase 3" (docs/StreamShelf_Product_Specification.md §13 Phase 3 — Validation and scan lifecycle: HTTP checks and media-aware probes where feasible; health states and timestamps; background startup scan; manual refresh and cancellation; cached results shown immediately. Acceptance: unhealthy streams are excluded from the default playable view, and scans do not freeze the UI.)

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Check channels and see honest health (Priority: P1)

A user who has imported sources chooses **Check now**. The app checks each enabled channel's stream: that the address can be reached, that it answers like a video stream rather than a web page or error, and that the first piece of media actually looks like playable video. Each channel ends up **Working**, **Unstable**, or **Not working**, with the time it was last checked and, when it failed, a plain reason ("Stream not found", "Couldn't connect — will retry", "Protected stream"). A channel list then shows only working and unstable channels by default; channels that are not working or not checked yet are hidden behind a clearly labelled filter, never deleted.

**Why this priority**: It is the phase's acceptance criterion and the product's core promise: reliability over quantity. Background scheduling (Story 2) and diagnostics (Story 3) build on the same check.

**Independent Test**: Against a local test server serving a valid live playlist, a page that is not video, a missing stream, a slow stream, and a protected stream, run Check now and compare each channel's resulting health, reason, and visibility in the default list with the expected values.

**Acceptance Scenarios**:

1. **Given** channels not checked yet, **When** the user runs Check now, **Then** each channel moves to Checking and then to Working, Unstable, or Not working, each with a last-checked time.
2. **Given** a stream address that answers successfully but returns a web page, an empty response, or non-video data, **When** it is checked, **Then** it is Not working. A successful response alone never makes a channel Working.
3. **Given** a live playlist whose first media segment downloads and looks like video, **When** it is checked, **Then** the channel is Working.
4. **Given** a checked source, **When** the user opens its channel list, **Then** by default only Working and Unstable channels are shown, with a visible count of hidden channels and a filter to show Not working and Not checked yet channels.
5. **Given** a channel that was Working, **When** a later check finds its stream gone, **Then** it becomes Not working and stays stored, and it reappears in the default list if a later check succeeds.
6. **Given** any channel, **When** its health is shown, **Then** it uses a text label and icon (not color alone) and never claims the stream is guaranteed to work.

---

### User Story 2 - Background scan that never gets in the way (Priority: P2)

When the user starts StreamShelf, the last known channels and their health appear immediately. A few moments later, if **Scan on startup** is on, a scan starts in the background: channels never checked come first, then channels whose results are older than the **Check freshness** setting, while channels that failed recently wait longer. A small status indicator shows progress ("Checking channels — 340 of 2,100") and offers **Stop**. Browsing, scrolling, and changing settings stay smooth during the scan, and results appear as they arrive. Stopping keeps every result found so far.

**Why this priority**: The phase acceptance requires that scans never freeze the UI and that cached results show immediately. It turns the one-off check from Story 1 into a lifecycle.

**Independent Test**: With a few thousand channels and a local test server that answers slowly, start the app with Scan on startup on; confirm cached results appear before any check finishes, the scan starts on its own, navigation stays responsive, Stop ends the scan within seconds while keeping finished results, and the next scan checks only what is due.

**Acceptance Scenarios**:

1. **Given** a previously checked catalog, **When** the app starts, **Then** channels and their last health appear before any network check finishes.
2. **Given** Scan on startup is on, **When** the app starts, **Then** a background scan begins without any user action. **Given** it is off, **Then** no scan starts until the user chooses Check now.
3. **Given** a scan is running, **When** the user navigates, scrolls, or edits settings, **Then** the app keeps responding normally.
4. **Given** a scan is running, **When** the user chooses Stop, **Then** the scan ends within 5 seconds, finished results are kept, and channels that were mid-check return to their previous health.
5. **Given** all channels were checked within the Check freshness period, **When** a new scan runs, **Then** only channels that are due (never checked, stale, or due for a retry) are checked.
6. **Given** a scan is already running, **When** the user chooses Check now again, **Then** no second scan starts; the existing scan's progress is shown.

---

### User Story 3 - Understand and recheck a channel (Priority: P3)

A user wonders why a channel isn't listed. They show Not working channels, open one, and see its health, when it was last checked, the reason in plain words, whether the problem looks temporary or permanent, and when it will be checked again. They can choose **Check again** to test that channel right away. In Settings, the existing scan settings (Check freshness, Maximum concurrent checks, Network timeout) now take effect, and the scan status shows when the last scan finished.

**Why this priority**: It makes the health system trustworthy and debuggable, but the core value is already delivered by Stories 1 and 2.

**Independent Test**: Make a test stream fail temporarily, then permanently, and confirm the channel's detail shows the correct reason, the temporary/permanent distinction, and the next check time; then fix the stream and use Check again to see it return to Working.

**Acceptance Scenarios**:

1. **Given** a Not working channel, **When** the user opens its details, **Then** they see the health, last-checked time, reason, whether the failure is temporary or confirmed, and the next scheduled check.
2. **Given** a channel, **When** the user chooses Check again, **Then** only that channel is checked and its result appears within twice the Network timeout.
3. **Given** the user changes Maximum concurrent checks or Network timeout, **When** the next scan runs, **Then** it uses the new values.
4. **Given** a completed scan, **When** the user looks at the scan status, **Then** it shows when the last scan finished and how many channels are Working, Unstable, Not working, and Not checked yet.

---

### User Story 4 - Add a catalog by web address (Priority: P4)

A user knows the web address of a public M3U catalog they are allowed to use. In Settings → Sources they choose **Add catalog from web address…**, paste the address, and optionally name it. The app downloads the catalog once, imports it with the same rules and report as a playlist file, and from then on refreshes it at the start of each scan when it is older than Check freshness. If a refresh fails (offline, server error, not a playlist), the existing channels stay as they are and the source shows when it was last refreshed and why the refresh failed.

**Why this priority**: It completes the product's "refresh source catalogs in the background" step, so catalogs stay current without the user re-downloading files. Checking channels (Stories 1–3) is valuable without it.

**Independent Test**: Serve a fixture catalog from a local test server, add it by address, and confirm the import report matches the file import. Change the served catalog and run a scan: the source updates with the expected added/updated/removed counts. Stop the server and scan again: the channels stay and the source shows a refresh error.

**Acceptance Scenarios**:

1. **Given** a valid catalog address, **When** the user adds it, **Then** the catalog is downloaded and imported with the same report as a file import, and the source shows its address (without any query string) and last refresh time.
2. **Given** an address that is not http/https, contains credentials, points to a local network address, is unreachable, is too large, or is not a playlist, **When** the user adds it, **Then** it is rejected with a clear message and no source is created.
3. **Given** a web catalog whose last refresh is older than Check freshness, **When** a scan starts, **Then** the catalog is refreshed first, applied like **Update from file…**, and the new and changed channels are checked in the same scan.
4. **Given** a web catalog that has not changed on the server, **When** it is refreshed, **Then** the source shows "No changes" with the refresh time, and no channel changes.
5. **Given** a refresh fails, **When** the scan continues, **Then** the source's channels are unchanged, the source shows the failure reason and last successful refresh, and the other sources are still scanned.
6. **Given** a web catalog, **When** the user chooses **Refresh now** on it, **Then** it is refreshed immediately without starting a full scan.

---

### Edge Cases

- A stream address redirects, possibly several times. Each redirect target is checked again against the safety rules; more than 5 redirects counts as Not working.
- A stream address (or a redirect, or the host's resolved address) points to the user's own computer or local network (`localhost`, `192.168.x.x`, `10.x.x.x`, link-local addresses). It is not contacted, and the channel is Not working with the reason "Blocked: local network address".
- A live playlist lists several quality variants. Only one variant (the first listed) is probed, not all of them.
- A live playlist points to media segments on a different host. The segment host is subject to the same safety and per-host rules.
- A playlist or segment is very large or never ends. Reading stops at the size limit and the response is judged on what was read.
- A stream is protected by DRM (for example Widevine, PlayReady, or FairPlay key systems). It is Not working with the reason "Protected stream" and is never decrypted or bypassed. Standard non-DRM encryption that ordinary players handle is allowed.
- A stream answers "forbidden" (often region restrictions). It is Not working with the reason "Access denied (may be region-restricted)"; no attempt is made to get around it.
- A stream answers "too many requests" or a server error, or the connection times out or drops. This is a temporary failure: it is retried within the scan, and if it still fails, the channel is marked as temporarily failing and rechecked sooner than a confirmed failure.
- The computer is offline when a scan starts. The scan detects that nothing is reachable, stops early with the message "No internet connection", and leaves existing health unchanged instead of marking everything Not working.
- Many channels share one host. Checks to that host are limited and spaced so the host is not overloaded, even when the overall concurrency setting is high.
- A source is turned off or removed during a scan. Its remaining channels are not checked, and its results are not stored.
- A source is updated from a file during a scan. Changed and new channels are checked in the next scan; removed channels' results are discarded.
- The app is closed during a scan. Finished results are kept; on the next start, channels left in Checking return to their previous health.
- The same stream appears in two sources. Each channel is checked separately, but the same stream is not checked twice within one scan.
- A web catalog address redirects, or its host resolves to a local address. The same redirect and safety rules as stream checks apply.
- A web catalog grows past the size or entry limits. The refresh is rejected as a whole and the existing channels stay unchanged.
- A web catalog address contains a token in its query string. The full address is stored so refreshes work, but only the host and path are shown, and none of it is logged.
- The same catalog address is added twice. The second add is refused with "This catalog is already added".

## Requirements *(mandatory)*

### Functional Requirements

#### Checking a stream

- **FR-001**: A check MUST run these stages in order, stopping at the first that fails:
  1. **Address**: only `http`/`https`, valid host, no credentials (reusing the import rules).
  2. **Safety**: the host and every resolved network address MUST NOT be loopback, private, link-local, or otherwise local; this MUST be re-verified for every redirect.
  3. **Response**: the server answers with a success status within the Network timeout, after at most 5 redirects.
  4. **Media**: the response is recognized as a live playlist (HLS), a streaming manifest (DASH), or a direct media stream, by content and not only by its declared type.
  5. **Media sample**: for playlists and manifests, the first media segment of one variant is fetched and recognized as audio/video data; for direct streams, the first bytes are recognized as a media container.
- **FR-002**: An HTTP success alone MUST NOT make a channel Working. A channel is Working only if all stages pass.
- **FR-003**: A check MUST NOT download whole streams. It MUST stop reading a playlist or manifest after 2 MB and a media sample after 1 MB, and MUST time out every request after the Network timeout setting.
- **FR-004**: A check MUST NOT bypass DRM, authentication, paywalls, or region restrictions. Streams using DRM key systems MUST be reported as "Protected stream".
- **FR-005**: Checks MUST NOT execute anything from a response and MUST NOT send cookies, stored credentials, or identifying data beyond what a standard request needs. Requests MUST identify the app with a generic user agent.

#### Health results

- **FR-006**: Each check MUST end in one of these results, stored with the check time:
  - **Working** (`healthy`): all stages passed within normal response times.
  - **Unstable** (`degraded`): all stages passed, but the stream was slow (first media data took more than half the Network timeout, not counting time spent waiting for a turn on a busy server) or it failed temporarily in one of its last 3 checks.
  - **Not working** (`unavailable`): a stage failed.

  While being checked, a channel is **Checking**; before its first check it is **Not checked yet** (`unknown`).
- **FR-007**: Every failure MUST be classified as **temporary** (timeout, connection failure, name lookup failure, too many requests, server error) or **confirmed** (not found or gone, access denied, not a media stream, protected stream, blocked address, too many redirects, invalid address). A channel with only temporary failures MUST show that the problem may be temporary.
- **FR-008**: Each failure MUST be recorded with a plain-language reason from a fixed list, shown in the channel details. The full stream address MUST NOT appear in reasons, the UI, or logs.
- **FR-009**: A temporary failure MUST be retried once within the same scan after a short pause before it is recorded.
- **FR-010**: Each check result MUST be kept in a check history per channel (time, result, failing stage, reason, duration). History older than 30 days or beyond the last 20 checks per channel MAY be discarded.

#### Scan lifecycle

- **FR-011**: On start-up the app MUST show the stored channels and health before any network activity completes.
- **FR-012**: If **Scan on startup** is on, a background scan MUST start automatically shortly after the main window is shown. If it is off, no automatic network activity happens.
- **FR-013**: A scan MUST check only enabled sources' channels that are due, in this order:
  1. never checked
  2. Working or Unstable channels whose last check is older than Check freshness
  3. Not working channels after a temporary failure, due after 1 hour, doubling with each consecutive failure up to Check freshness
  4. Not working channels after a confirmed failure, due after Check freshness, doubling with each consecutive failure up to 7 days
- **FR-014**: Users MUST be able to start a scan with **Check now** (Settings and the scan status indicator) and stop it with **Stop**. Check now on an up-to-date catalog MUST offer to check every enabled channel anyway.
- **FR-015**: Only one scan MAY run at a time. Stopping MUST end all checks within 5 seconds, keep finished results, and return channels still in Checking to their previous health. A channel's health MUST also be restored if the app closes mid-check.
- **FR-016**: Scans MUST respect the **Maximum concurrent checks** setting overall, at most 2 simultaneous checks per host, and at least 0.5 seconds between requests to the same host.
- **FR-017**: If every check among the first 20 started in a scan fails with a connection or name-lookup error (checks refused before any request, such as a blocked or invalid address, do not count either way, but at least one must fail to connect), the scan MUST re-check up to 3 channels that were Working most recently (other than those 20) without storing their results. Only if none of them answers (or none exists) MUST the scan stop with the message "No internet connection — health was not changed" and MUST NOT record those failures. The first 20 MUST be drawn from as many different servers as possible, so that a single dead server cannot stall every scan. *(Amended 2026-12-04 after manual run M3.)*
- **FR-018**: The scan MUST report progress (checked, total due, Working/Unstable/Not working counts so far) about once per second while running, and health changes MUST appear in open channel lists without reloading the page.
- **FR-019**: The app MUST remain responsive during a scan: navigation, scrolling, and settings changes respond within half a second.
- **FR-020**: Channels whose source is turned off or removed during a scan MUST NOT be checked or updated after that moment.
- **FR-021**: The same normalized stream appearing in several sources MUST be checked once per scan, with the result applied to each of those channels.

#### Default playable view and details

- **FR-022**: The per-source channel list MUST by default show only Working and Unstable channels, and MUST show how many channels are hidden. A filter MUST let the user show **All**, **Working & unstable** (default), **Not working**, or **Not checked yet**.
- **FR-023**: Channels MUST NEVER be deleted because a check failed.
- **FR-024**: Health MUST be shown with a label and icon, never by color alone, together with the last-checked time ("Checked 12 minutes ago"). Unstable channels MUST say why ("Slow to respond", "Recently unreachable").
- **FR-025**: Channel details MUST show health, last-checked time, reason, temporary or confirmed, next scheduled check, and the last 5 check results. They MUST offer **Check again**, which checks only that channel immediately, even during a scan. A single check never takes longer than twice the Network timeout.
- **FR-026**: Adding a source (a playlist file or a web catalog) means its channels may be checked automatically. The startup scan MUST cover every enabled source, and **Scan on startup** is the single switch that turns automatic checking off. The first time a scan is about to start, the app MUST show a one-time notice explaining that StreamShelf contacts each channel's stream server to check it, with options to continue or turn off Scan on startup. Check again on a single channel is an explicit user action and does not show the notice.

#### Scan status and settings

- **FR-027**: A scan status indicator, visible from every screen, MUST show: idle with the last scan time; running with progress and Stop; or stopped/failed with a short message. Its changes MUST be announced politely to assistive technology.
- **FR-028**: The existing settings Scan on startup, Check freshness, Maximum concurrent checks, and Network timeout MUST take effect, and the "Takes effect in a future update" hints MUST be removed from them. Changes apply to the next scan.
- **FR-029**: The Sources section MUST show per-source health totals (Working, Unstable, Not working, Not checked yet).
#### Web catalogs

- **FR-030**: Users MUST be able to add a source by entering the web address of an M3U/M3U8 catalog, with an optional display name (default: the last part of the address, made unique). The address MUST follow the stream address rules (http/https, no credentials, at most 2,048 characters), and the same safety rules as checks (FR-001 stage 2, redirects) MUST apply to the download.
- **FR-031**: A catalog download MUST use the Phase 2 import rules and limits (20 MB, 50,000 entries, per-entry skips, all-or-nothing) and MUST time out after 60 seconds. Adding the same address twice MUST be refused.
- **FR-032**: At the start of each scan, web catalogs whose last successful refresh is older than Check freshness MUST be refreshed before channel checks begin, and each refresh MUST be applied like **Update from file…** (Phase 2 FR-023). Users MUST also be able to **Refresh now** a single web catalog.
- **FR-033**: When the server reports that a catalog has not changed since the last download, the refresh MUST NOT download it again.
- **FR-034**: A failed refresh MUST leave the source's channels unchanged, MUST record the failure reason and time, and MUST NOT stop the rest of the scan. The source row MUST show the last successful refresh and, if the latest refresh failed, why.
- **FR-035**: A web catalog source MUST store its full address so it can be refreshed, but the UI MUST show only its host and path, and logs MUST show only its host. Web catalogs are user-provided sources; no catalog ships with the app or is enabled by default in this phase.

#### Safety, privacy and accessibility

- **FR-036**: Logs MUST record scan start and end, counts, durations, and failure reasons by host only. They MUST NEVER contain full stream addresses, query strings, credentials, or response contents.
- **FR-037**: No network activity other than the checks and web catalog downloads described here MAY happen. Logos are still not downloaded in this phase.
- **FR-038**: All new controls (Check now, Stop, filters, Check again, status indicator) MUST be keyboard operable and labelled for screen readers, and MUST follow the Phase 1 theme, contrast, and reduced-motion rules.

### Key Entities

- **Channel health** (existing fields, now used): current health, last-checked time, last failure reason, and whether the failure is temporary or confirmed; plus the consecutive-failure count used for scheduling, and the next due time (computed, not stored).
- **Health check**: one check of one channel: time, result, the stage that failed, reason, whether it was temporary, and duration. Kept as a short per-channel history.
- **Source** (existing, extended): a source is now either a playlist file or a web catalog. A web catalog also has its address, last successful refresh time, last refresh failure (time and reason), and the server's change marker used to skip unchanged downloads.
- **Scan**: one run of the scanner: when it started and ended, how it was started (startup or manual), how it ended (finished, stopped, offline, failed), and its counts. The last scan's summary is shown in the status indicator.
- **Scan settings** (existing): Scan on startup, Check freshness, Maximum concurrent checks, Network timeout.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Against the reference set of test streams (working, not video, missing, slow, protected, redirecting, local-address, temporarily failing), 100% of channels end in the expected health and reason.
- **SC-002**: No channel whose last check failed appears in the default channel list, and no channel ever shows as Working without passing every check stage.
- **SC-003**: With 10,000 channels stored, the app shows them with their stored health within 2 seconds of start-up, before any check completes.
- **SC-004**: During a scan of 2,000 channels, moving between sections and scrolling a channel list responds within half a second, every time.
- **SC-005**: After the user chooses Stop, the scan has ended within 5 seconds, and 100% of finished results are kept.
- **SC-006**: No host ever receives more than 2 simultaneous checks or requests less than 0.5 seconds apart during a scan.
- **SC-007**: A scan of a catalog that is entirely up to date makes no stream requests.
- **SC-008**: After a scan, no full stream address, query string, or credential appears in the application log.
- **SC-009**: Running a scan while offline leaves 100% of channel health values unchanged.
- **SC-010**: Adding the reference fixture catalog by web address gives exactly the same channels and report as importing it as a file, and refreshing an unchanged catalog changes nothing.
- **SC-011**: A failed web catalog refresh leaves 100% of that source's channels unchanged, and the rest of the scan still completes.

## Assumptions

- **What "feasible" media probing means:** a check reads at most one playlist, one variant playlist, and the beginning of one media segment, and recognizes the data format from its content. Actually decoding video, and recording whether playback starts (product spec §6.4 stage 6), arrive with playback in Phase 5.
- **Health labels:** the stored health values from Phase 1 (`unknown`, `checking`, `healthy`, `degraded`, `unavailable`) are shown to users as Not checked yet, Checking, Working, Unstable, and Not working.
- **Pause:** product spec §6.5 mentions "Pause scan". Because every finished result is kept and the next scan only checks what is due, **Stop** covers pausing; there is no separate pause.
- **Metered connections:** users who want no automatic network use turn off Scan on startup. Detecting metered connections is out of scope.
- **Local streams:** there is no setting yet to allow streams on the local network; all local addresses are blocked. A documented opt-in setting can be added later (constitution Principle II).
- **Where health shows:** in this phase health appears in the per-source channel list, channel details, the Sources section, and the scan status indicator. Browsing across sources, search, and filters by country/language/genre are Phase 4; playback is Phase 5.
- **Existing data:** the existing `health_checks` table and channel health columns from Phase 1 are reused; any new fields (failure kind, consecutive failures, next due time, scan history) are added by a data store migration that keeps existing data.
- **Consent to checks (Q2):** adding a source is consent to check its channels automatically. Constitution Principle II's rule "Imported URLs MUST NOT be fetched or played automatically" is read as applying to imported playlists (Phase 6), not to sources. Constitution v1.1.0 (2026-12-04) states this in Principle II, and Principle I now covers user-entered catalog addresses.
- **Web catalogs (Q1):** only user-entered catalog addresses are supported. No bundled or default-enabled catalog ships in this phase; choosing one (product spec §15.1) stays open. JSON catalog feeds remain out of scope.
- **Web catalog refresh:** refreshes happen only as part of a scan or through Refresh now; there is no separate timer.
- **Tests:** all automated tests use local test servers and fixtures, never live third-party streams (constitution Principle IV).
- **Product spec reference:** this feature follows docs/StreamShelf_Product_Specification.md §§4.2, 6.4, 6.5, 9, 10, 11 and §13 Phase 3, and constitution Principles II, III and VII.

# Feature Specification: Channel Playback

**Feature Branch**: `005-channel-playback`

**Created**: 2026-12-05

**Status**: Draft

**Input**: User description: "Phase 5" (docs/StreamShelf_Product_Specification.md §13 Phase 5 — Playback: embedded player for supported formats; playback error reporting; optional external-player fallback. Acceptance: a known-good test stream plays on the target Windows environment, and unsupported formats fail gracefully.)

## Clarifications

### Session 2026-12-05

- Q: Should StreamShelf offer an external-player fallback for streams the built-in player cannot play (product spec §15 open decision 2)? → A: No. The built-in player only, with a clear "not supported" message; launching other programs or handing out the stream address is out of scope.
- Q: Should the result of a playback count toward the channel's health? → A: No. Health comes only from checks; after a failed playback the player offers **Check again**.
- Q: Should the player be a full view that stops when the user leaves it, or a small player that keeps playing while browsing? → A: A full player view over the app; leaving it stops playback. A mini-player may come later.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Play a channel (Priority: P1)

A user finds a channel in Discover (or in a source's channel list), opens its details, and chooses **Play**. A full player view opens over the app and the stream starts within a few seconds, with the channel's name, its health, and a "Live" label shown. The user can pause and resume, change or mute the volume, switch to full screen and back, and close the player to return exactly where they were. Only one channel plays at a time: choosing Play on another channel replaces the current one.

**Why this priority**: Playing a channel is the phase's acceptance criterion and the reason users search for channels at all. Error reporting (Story 2) and history (Story 3) only matter once something can play.

**Independent Test**: Import a catalog containing a known-good public test stream, check it, choose Play from its details, and confirm that picture and sound start within 5 seconds, that pause, volume, mute, full screen, and close work with the mouse and with the keyboard, and that closing returns to the same Discover state.

**Acceptance Scenarios**:

1. **Given** a Working channel's details, **When** the user chooses Play, **Then** the player opens, shows the channel name, health label, and "Live", and starts picture and sound within 5 seconds on a normal broadband connection.
2. **Given** the player is playing, **When** the user pauses and resumes, **Then** playback continues from the live position (or from where it paused, if the stream allows it).
3. **Given** the player, **When** the user changes the volume or mutes, **Then** the sound follows, and the volume and mute choice are remembered for the next channel played.
4. **Given** the player, **When** the user chooses full screen, **Then** the video fills the screen; Escape or the same control returns to the window.
5. **Given** the player, **When** the user closes it, **Then** playback stops, the stream is no longer downloaded, and the user is back on the page they came from with its search, filters, and scroll position unchanged and focus on the Play button (or card) that opened the player.
6. **Given** a channel is playing, **When** the user chooses Play on another channel, **Then** the first stops and the second starts; two streams never play at once.
7. **Given** a Not working or Not checked yet channel, **When** the user chooses Play, **Then** playback is attempted, and the player says that the last check failed (or that it has not been checked) so a failure is not a surprise.

---

### User Story 2 - Clear errors when a stream cannot play (Priority: P1)

When a stream cannot play, the player says why in plain words instead of showing a black screen or spinning forever: the format or codec is not supported, the stream is protected (DRM) and cannot be played, the server refused it (for example geo-blocked or forbidden), the stream was not found, the address is a local or private network address, the server did not answer, or the stream stopped. Each message suggests what the user can do next (try again, check the channel, or choose another channel). If a stream stops in the middle, the player tries to reconnect once by itself before showing the message.

**Why this priority**: The acceptance criterion requires unsupported formats to "fail gracefully". Many catalog streams fail in practice, so clear errors are as important as playback itself.

**Independent Test**: Against local test servers, play a stream in an unsupported format, one with an unsupported codec, a protected stream, a missing stream, one that is refused, one that never answers, one that stops after a few seconds, and a channel at a private address; each ends with its specific message within 15 seconds, the app stays responsive, and no request ever reaches the private address.

**Acceptance Scenarios**:

1. **Given** a stream in a format or codec the player cannot handle, **When** the user plays it, **Then** the player says the format is not supported, without freezing or crashing, and offers no other way to open it.
2. **Given** a protected (DRM) stream, **When** the user plays it, **Then** the player says the stream is protected and cannot be played in StreamShelf, and makes no attempt to get around the protection.
3. **Given** a stream whose server refuses it, cannot find it, or does not answer within the time limit, **When** the user plays it, **Then** the player shows the matching message with **Try again** and **Check again** (which checks the channel as in Phase 3 and shows the result).
4. **Given** a playing stream that stops sending data, **When** it has been stalled for a few seconds, **Then** the player tries to reconnect once; if that fails, it shows "The stream stopped" with Try again.
5. **Given** a channel whose address is on the user's computer or local network, **When** the user plays it, **Then** the player refuses at once with the same "local network address" reason used by checks, and nothing is contacted.
6. **Given** any playback error, **When** it is shown, **Then** it is announced once to screen readers, and the user can reach every action it offers (Close, and Try again or Check again where offered) with the keyboard.

---

### User Story 3 - Recently Played (Priority: P3)

The **Recently Played** page lists the channels the user has played, newest first, with when each was last played and its current health. Choosing one opens its details or plays it again. History is kept only on this device, only while **Keep playback history** is on (the setting that already exists and today says "Takes effect in a future update"), and the user can clear it.

**Why this priority**: The Recently Played page and the Keep playback history setting already exist as placeholders, and history makes it quick to return to a channel. Playback works without it.

**Independent Test**: With Keep playback history on, play three channels, open Recently Played, and confirm they are listed newest first with times; play one again and confirm it moves to the top; clear the history; turn the setting off, play a channel, and confirm nothing is recorded.

**Acceptance Scenarios**:

1. **Given** Keep playback history is on, **When** the user plays channels, **Then** Recently Played lists them newest first, each once, with "Played … ago" and its current health.
2. **Given** Recently Played, **When** the user chooses an entry, **Then** the channel's details open, with Play available.
3. **Given** Recently Played, **When** the user chooses **Clear history** and confirms, **Then** the list is emptied.
4. **Given** Keep playback history is off, **When** the user plays a channel, **Then** nothing is recorded, and turning the setting off offers to delete the existing history.
5. **Given** a played channel that later disappears from all sources (or whose source is turned off), **When** Recently Played is shown, **Then** the entry is kept, marked as no longer available, and cannot be played.

---

### Edge Cases

- **Scan running**: a background scan, Check now, or Check again never stops, pauses, or slows playback on purpose; health changes during playback update the label in the player but do not interrupt it. Playback itself never changes a channel's health: a stream may fail to play here (for example an unsupported codec) while checks find it working.
- **Leaving the player**: the player is a full view over the app; the only ways out are Close, Escape (outside full screen), and closing the app, and each stops playback. Browsing while a channel plays is not possible in this phase.
- **Redirects**: a stream that redirects is followed only to public addresses; a redirect to a local or private address stops playback with the local-network message.
- **Address with credentials or tokens**: stream addresses may carry keys; they are never shown in full in the player, in messages, or in logs (hosts only).
- **Very slow start**: if no picture arrives within 15 seconds, the player stops trying and says the server did not answer in time, with Try again.
- **Audio-only or video-only streams**: an audio-only stream plays with a "Sound only" notice instead of a black picture; a stream with no sound plays without an error.
- **Window minimized or hidden**: playback continues with sound; restoring the window shows the live picture.
- **App closed while playing**: playback stops at once and no request continues after the window closes.
- **Lost connection**: the player shows "No internet connection" after the reconnect attempt fails, and never changes the channel's health because of it.
- **Many quality levels**: streams that offer several qualities adapt automatically to the connection; the user does not have to choose.
- **Channel removed meanwhile**: if the playing channel's source is removed or refreshed, the current playback continues until it ends or is closed; Play is then unavailable for it.

## Requirements *(mandatory)*

### Functional Requirements

**Starting and controlling playback**

- **FR-001**: The channel detail view (in Discover and in a source's channel list) MUST offer **Play** for every channel of a turned-on source, whatever its health.
- **FR-002**: Playback MUST start only when the user chooses Play (or Try again); nothing plays automatically, including at startup and after an import (constitution Principle II).
- **FR-003**: The player MUST play live streams in the HLS format and progressive MP4 and WebM streams whose codecs the built-in player supports on Windows 10 and 11, starting picture and sound within 5 seconds for a healthy stream on a normal broadband connection.
- **FR-004**: The player MUST open as a full view over the app and MUST show the channel name, its health label with icon, a "Live" label for live streams, and controls for play/pause, volume, mute, full screen, and close.
- **FR-005**: Only one stream MUST play at a time; starting another stops the current one.
- **FR-006**: Closing the player MUST stop playback and every download of the stream within 2 seconds, return to the page it was opened from with its state unchanged, and put focus back on the Play button (or card) that opened the player.
- **FR-007**: The volume level and mute choice MUST be remembered between channels and between launches.
- **FR-008**: Streams that offer several quality levels MUST adapt to the connection automatically.

**Errors**

- **FR-009**: When a stream cannot play, the player MUST show a specific plain-language reason, one of: format or codec not supported, protected (DRM), refused by the server, not found, local network address, server did not answer, stream stopped, or no internet connection, with a suggested next step, and MUST always offer **Close**. **Try again** MUST be offered wherever trying again can help: for refused, not found, server did not answer, stream stopped, and no internet connection; not for unsupported, protected, or local network address, where the same stream would fail the same way. **Check again** MUST be offered wherever a check can tell the user something new: for unsupported, refused, not found, server did not answer, and stream stopped; not for protected or local network address (a check would not change the outcome) or with no internet connection. The exact actions per reason are listed in the player contract.
- **FR-010**: The player MUST stop trying and show "server did not answer" if no media arrives within 15 seconds of choosing Play.
- **FR-011**: When a playing stream stalls, the player MUST try to reconnect once automatically; if that fails, it MUST show "The stream stopped" with **Try again**.
- **FR-012**: The app MUST NOT attempt to bypass DRM, authentication, subscriptions, paywalls, or geographic restrictions (constitution Principle I); protected streams MUST be reported as protected.
- **FR-013**: Errors MUST be announced to screen readers once, as an alert (interrupting is intended: playback has stopped), and MUST never claim that the channel will never work; health wording follows Phase 3.

**Safety and privacy**

- **FR-014**: Playback MUST follow the same address-safety rules as stream checks: only `http` and `https`; local, loopback, link-local, and private addresses MUST be refused before any request, also after every redirect and for every request the stream needs (playlists, segments, keys).
- **FR-015**: The player MUST NOT show the full stream address; logs MUST record only the host and an outcome code for playback starts and errors (constitution Principle II).
- **FR-016**: Playback MUST not be interrupted, paused, or slowed on purpose by scans, checks, catalog refreshes, or logo downloads (constitution Principle VII), and starting or stopping playback MUST NOT start, stop, or delay a scan.
- **FR-017**: Playback results MUST NOT change a channel's health or check history; health comes from checks only (Phase 3).

**Recently Played**

- **FR-018**: While **Keep playback history** is on, each successful playback start MUST be recorded locally with the channel and the time; replaying a channel moves it to the top instead of adding a second entry. While it is off, nothing is recorded.
- **FR-019**: The Recently Played page MUST list played channels newest first with "Played … ago" and their current health, open a channel's details when chosen, and offer **Clear history** with confirmation.
- **FR-020**: Turning Keep playback history off MUST offer to delete the existing history; the setting MUST no longer show "Takes effect in a future update".
- **FR-021**: A history entry whose channel no longer exists or belongs to a turned-off source MUST stay listed, marked as no longer available, without Play.

**Accessibility**

- **FR-022**: Every player control MUST be reachable and usable with the keyboard alone and have an accessible name; while the player has focus, Space toggles pause, M toggles mute, Up and Down change the volume, F toggles full screen, and Escape leaves full screen or closes the player.
- **FR-023**: Player controls MUST meet the app's contrast rules, never convey state by color alone, and respect reduced-motion preferences (no animated transitions when reduced motion is on).

### Key Entities *(include if feature involves data)*

- **Playback session**: the channel being played, its state (starting, playing, paused, reconnecting, stopped, failed), and, when failed, the reason. It exists only while the player is open; one at a time.
- **Playback error**: a reason from the fixed list in FR-009, with a plain message and a suggested next step.
- **Playback history entry**: a channel and the time it was last played, kept locally while Keep playback history is on.
- **Player preferences**: the volume level and mute choice, kept between launches.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On Windows 10 and 11, a known-good public HLS test stream shows moving picture with sound within 5 seconds of choosing Play, in 10 of 10 attempts on a normal broadband connection.
- **SC-002**: For a reference set of failing streams (unsupported format, unsupported codec, protected, not found, refused, never answering, stopping mid-stream, private address), 100% end with their specific message within 15 seconds, with the app responsive throughout.
- **SC-003**: During a full scan of 10,000 channels, a playing stream keeps playing for 5 minutes without stopping because of the scan.
- **SC-004**: Closing the player stops all network traffic for the stream within 2 seconds.
- **SC-005**: 0 requests are made to local, loopback, link-local, or private addresses during playback, including after redirects.
- **SC-006**: Logs written during playback contain 0 full stream addresses, paths, or query strings.
- **SC-007**: Every player control and every playback error can be reached and used with the keyboard alone and is announced with a meaningful name by a screen reader.
- **SC-008**: With Keep playback history on, Recently Played shows the last played channels newest first; with it off, playing channels records 0 entries.

## Assumptions

- **Formats:** HLS is the format most catalogs use, so it MUST play. Progressive MP4 and WebM play where Windows' built-in media support handles their codecs. Other formats (for example MPEG-DASH, raw MPEG-TS over HTTP, RTMP, RTSP) are reported as not supported unless the plan finds a safe, maintained way to play them within this phase.
- **External player (Q1 = A):** product spec §15 open decision 2 is answered for now: the built-in player only. Streams it cannot play get a clear "not supported" message. Opening another program or copying the stream address is not offered, because both need more permissions or expose addresses that may carry keys, and the address-safety rules could not apply outside the app.
- **Where Play appears:** Play is offered in the channel detail view (Discover, per-source list, Recently Played). Cards keep opening details, so the grid's keyboard model from Phase 4 does not change.
- **Health is not guessed from playback (Q2 = A):** playback results do not change a channel's health; health comes from checks only, as in Phase 3. A failed playback offers Check again instead. Showing "last played successfully" next to health may come later.
- **Player form (Q3 = A):** a full player view over the app; leaving it stops playback. A mini-player that keeps playing while browsing may come in a later phase.
- **Live only:** catalog channels are live streams; there is no seeking, recording, timeshift beyond what pause allows, subtitles, audio-track or quality selection, casting, or picture-in-picture in this phase.
- **Playlists:** Add to playlist arrives with playlists in Phase 6; the player and details do not offer it yet.
- **Home:** Home keeps its placeholder; "Continue watching" rows build on Recently Played later (Phase 6 or Phase 7).
- **Privacy:** playing a channel contacts the stream's server, which can see the user's IP address, as checks already do. Playing happens only on the user's request, so no new notice is needed beyond the existing first-scan notice and README.
- **Keep playback history:** the existing setting (default on) controls history. History is local only and never leaves the device.
- **Tests:** automated tests use local fixtures and local test servers only (constitution Principle IV). Playing a real public test stream is a manual check (SC-001).
- **Product spec reference:** this feature follows docs/StreamShelf_Product_Specification.md §§4.3, 5, 6.4, 6.9, 7.2, 7.3, 10 and §13 Phase 5, and constitution Principles I, II, III, VII.

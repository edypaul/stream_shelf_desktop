# Feature Specification: MPEG-TS Playback

**Feature Branch**: `010-mpegts-playback`

**Created**: 2026-12-24

**Status**: Draft

**Input**: User description: "MPEG-TS playback (follows specs/005-channel-playback, which left raw MPEG-TS out: "DASH, raw MPEG-TS and DRM-protected streams get a clear message instead"). Many channels in users' libraries are continuous MPEG transport streams served over plain HTTP: the channel address is often just a server and port with no file name, the server answers `video/mp2t` (or nothing useful) and sends an endless stream of 188-byte TS packets, usually H.264 video with AAC or MP2 audio. Channel checks already count these as Working because real media arrives, but pressing Play shows "This stream's format isn't supported.", which is misleading. In one real library about 2,350 of roughly 12,000 Working channels have addresses that are not HLS, MP4 or DASH, and a checked example (H.264 1080p + AAC, about 7.5 Mbit/s) fails this way. Add playback of live MPEG-TS over HTTP/HTTPS in the built-in player: detect it from the first bytes (TS sync pattern), never from the address or Content-Type; repackage it on the fly into something the app's web engine can play (as HLS is today), going through the local playback gateway with the same safety rules as other playback (no private or local addresses, no credentials in addresses, redirect and time limits, no request the user did not ask for, logs name hosts only); the gateway must stream an endless response with bounded memory and stop when the player closes, the user switches channel, or the stream stalls. Live only: no seeking, pause may resume at the live edge. Streams whose video or audio the web engine cannot decode (for example H.265/HEVC, MPEG-2 video, AC-3) must get an accurate, plain message naming the problem instead of the generic one, and must never be shown as playable by mistake. Also fix the mismatch between checks and playback: a channel whose check finds media the player cannot play should say so (for example "Working, but this format can't be played here") rather than a plain Working that then fails, without changing how health is computed for playable streams. One automatic reconnect on a dropped stream like HLS, the same failure reasons, keyboard control, screen-reader names, high contrast and 200% text as the 005 and 007 rules; Recently Played, playlists and the TV guide work unchanged. Automated tests never contact the internet (local test servers and generated TS fixtures). Out of scope: UDP/RTP/multicast addresses, RTMP/RTSP, DASH, DRM, recording or timeshift, transcoding codecs the web engine lacks, and an external player."

## Clarifications

### Session 2026-12-24

- Q: Should Discover's default view hide channels labelled "Working · Can't be played here", the way it already hides Not working channels? → A: Yes. They are hidden from default playable views like Not working, and reachable through a new "Can't be played here" choice in the health filter, in playlists, Recently Played and searches with that filter (decided by the assistant at the user's request).
- Q: Should raw audio streams (internet radio sent as plain MP3 or AAC over HTTP) play in this version, or only be labelled? → A: Play them, sound only; they use the same endless-stream path as transport streams. FLV stays "Can't be played here" (decided by the assistant at the user's request).
- Q: How does a user reach channels that are hidden as "Can't be played here"? → A: Through a "Can't be played here" choice in Discover's health filter (and the browse pages that share it), listed after the existing choices; channels open and can still be played from there (decided by the assistant at the user's request).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Play a live MPEG-TS channel (Priority: P1)

A user chooses Play on a channel whose address sends a continuous MPEG transport stream, as many
IPTV servers do, and it plays in the built-in player like any HLS channel: picture and sound,
pause, volume, full screen, Close.

**Why this priority**: It is the feature. Today these channels pass their check and then always
fail with "This stream's format isn't supported", so a large share of a library is unusable.

**Independent Test**: Point a channel at a local test server that sends an endless transport
stream with H.264 video and AAC audio. Choose Play: moving picture with sound appears, the
controls work, and closing the player stops the download.

**Acceptance Scenarios**:

1. **Given** a channel whose address sends a continuous transport stream with H.264 video and AAC
   or MPEG audio, **When** the user chooses Play, **Then** picture and sound start and the player
   shows the same top bar, controls and keyboard shortcuts as for HLS.
2. **Given** such a stream is playing, **When** the user pauses and later resumes, **Then**
   playback resumes at the live edge (what is on now), not where it was paused.
3. **Given** such a stream is playing, **When** the user closes the player or plays another
   channel, **Then** the download from that server stops within 2 seconds.
4. **Given** the address answers with a transport stream regardless of what its address looks
   like or what type its server announces (for example no file name, `.ts`, `.php`, or a wrong
   or missing content type), **When** the user chooses Play, **Then** it is recognised from the
   data it sends and plays.
5. **Given** the stream stops sending data while playing, **When** it has stalled for a few
   seconds, **Then** the player reconnects once by itself; if that fails, it shows
   "The stream stopped" with **Try again**, as for HLS.
6. **Given** a stream with audio only (a radio channel sent as a transport stream), **When** it
   plays, **Then** the player shows its sound-only view, as it does for HLS audio.

---

### User Story 2 - Know why a stream can't play (Priority: P1)

When a transport stream uses a video or audio format the app's player cannot decode, the user is
told exactly that, in plain words, instead of the generic "format isn't supported" or a black
screen.

**Why this priority**: Some transport streams carry formats the player cannot decode (for
example H.265/HEVC or MPEG-2 video, or AC-3 audio). Without an accurate message the user cannot
tell a dead channel from one that only this app cannot show, and might keep retrying.

**Independent Test**: Serve transport streams whose program lists H.265 video, MPEG-2 video, and
H.264 video with AC-3 audio only. Each ends with its own plain message within 15 seconds; none
shows a black screen or plays silently without saying so.

**Acceptance Scenarios**:

1. **Given** a transport stream whose video the player cannot decode, **When** the user chooses
   Play, **Then** the player says the channel uses a video format StreamShelf can't play, naming
   it in plain words (for example "H.265 (HEVC) video"), with **Check again** and **Close**.
2. **Given** a transport stream with playable video but no playable audio track, **When** it
   plays, **Then** the picture plays and the player says the sound uses a format StreamShelf can't
   play, rather than playing silently without explanation.
3. **Given** a transport stream with several audio tracks of which at least one is playable,
   **When** it plays, **Then** a playable track is used and no warning is shown.
4. **Given** a response that is neither HLS, a supported file nor a transport stream, **When**
   the user chooses Play, **Then** the existing "This stream's format isn't supported" message is
   shown, with advice that now also names transport streams as playable.

---

### User Story 3 - Checks and labels tell the truth about playability (Priority: P2)

A channel whose check finds a live stream the player cannot show is labelled so, for example
"Working · Can't be played here", instead of a plain Working that fails on Play.

**Why this priority**: The current mismatch erodes trust in health labels (constitution
Principle III, Honest Health). Once transport streams play, the remaining cases are fewer (DASH,
FLV, unplayable codecs), but they must not look playable.

**Independent Test**: Check one channel of each kind (playable transport stream, transport stream
with H.265 video, DASH manifest, FLV stream, HLS). The playable ones show Working; the others show
Working with "Can't be played here" and its reason, in cards, details and the player, and are
hidden from Discover's default view until the health filter's "Can't be played here" choice is
picked.

**Acceptance Scenarios**:

1. **Given** a check finds a live stream in a form the player can play, **When** its result is
   shown, **Then** it is labelled exactly as today (Working or Unstable), with no extra note.
2. **Given** a check finds a live stream in a form the player cannot play (DASH, FLV, a transport
   stream whose video it cannot decode, and similar), **When** the result is shown in cards,
   details or Home, **Then** the label says it is reachable but can't be played here, with the
   reason in details, and the label is distinct from Working in text, not only in colour.
3. **Given** such a channel, **When** Home chooses a Featured channel or fills its genre rows,
   **Then** the channel is not featured and is not counted as playable.
4. **Given** such a channel, **When** the user opens Discover (or Countries, Languages, Genres)
   with the default health filter, **Then** it is not listed; **When** the user picks
   "Can't be played here" in the health filter, **Then** it is listed with its label and can be
   opened and played.
5. **Given** a channel that was checked before this version and stored as Working, **When** it is
   next checked, **Then** its label is updated by that check; until then it keeps its current
   label.
6. **Given** such a channel, **When** the user chooses Play anyway, **Then** the player shows the
   same specific reason without first trying to play.

---

### User Story 4 - Listen to internet radio streams (Priority: P3)

A user plays a channel whose address sends a plain endless MP3 or AAC audio stream, as most
internet radio stations do, and hears it in the player's sound-only view.

**Why this priority**: Checks already count these as Working, and the endless-stream support that
User Story 1 needs makes them cheap to add; without it they would only get the "Can't be played
here" label.

**Independent Test**: A local test server sends an endless MP3 stream, and another an endless AAC
(ADTS) stream. Each plays with sound in the sound-only view, pauses and resumes at the live edge,
and stops downloading within 2 seconds of closing.

**Acceptance Scenarios**:

1. **Given** a channel whose address sends an endless MP3 or AAC audio stream, **When** the user
   chooses Play, **Then** sound starts and the player shows its sound-only view with the usual
   controls.
2. **Given** such a stream stalls, **When** the reconnect attempt fails, **Then** the player shows
   "The stream stopped" with **Try again**, as for other streams.

---

### Edge Cases

- **Endless response**: the stream never ends; the app must keep memory use bounded however long
  it plays (hours), keeping only a short buffer.
- **Very high bitrate** (for example 20 Mbit/s and more): playback either keeps up or shows the
  normal stalled/stopped behaviour; memory stays bounded.
- **Server ignores the request for a part of the data** and sends the whole stream from the
  start: this is normal for live streams and must work.
- **Stream that starts mid-packet or with junk before the first packet**: recognised if regular
  188-byte packets follow within the first part of the data; otherwise the generic "format isn't
  supported" message.
- **192-byte or 204-byte packet variants** (timestamps or error-correction bytes added): treated
  as unsupported with the generic message unless the plan finds them easy to accept.
- **Program list missing or late**: the stream is not declared playable or unplayable until its
  program list has been seen; if none arrives within the start-up time, the generic message.
- **Several programs in one stream** (multi-program transport stream): the first program with
  playable video is used; if none has playable video but one has playable audio, it plays as
  sound only.
- **Encrypted transport stream** (scrambled packets): shown as protected ("This stream is
  protected and can't be played"), never as a codec problem.
- **Video format changes mid-stream** (for example the broadcaster switches to H.265): the player
  ends with the codec message rather than freezing.
- **Redirect to a private or local address**, or an address with a user name or password: refused
  exactly as for HLS, before any media is fetched.
- **The address is an HLS playlist whose segments are transport streams**: unchanged; it keeps
  playing through the HLS path.
- **A channel scan runs while a transport stream plays**: playback is not interrupted (as SC-003
  of 005).
- **Going offline while playing**: "No internet connection" after the reconnect attempt, and the
  channel's health is not changed.
- **Two channels from the same server played one after another**: the first download is stopped
  before or when the second starts; the app never keeps two live downloads open for one player.

## Requirements *(mandatory)*

### Functional Requirements

**Recognising and playing transport streams**

- **FR-001**: When the user chooses Play, the app MUST recognise a continuous MPEG transport
  stream from the data the address sends (regular packet structure), regardless of the address's
  form or the content type the server announces.
- **FR-002**: The app MUST play live transport streams over HTTP and HTTPS in the built-in player
  when their video is H.264 (AVC) and their audio is AAC or MPEG audio (MP2/MP3), or when they
  carry such audio only.
- **FR-002a**: The app MUST play endless plain audio streams (MP3, or AAC in ADTS framing) over
  HTTP and HTTPS in the sound-only view, recognised from their data like transport streams, under
  the same rules as FR-003 to FR-006.
- **FR-003**: Transport-stream playback MUST go through the same local playback path and safety
  rules as other playback (005): public addresses only (also after redirects), no user name or
  password in addresses, redirect and time limits, no request to anything but the channel's own
  address, and no change to the app's permissions.
- **FR-004**: The app MUST keep memory use bounded while a transport stream plays, however long
  it plays, and MUST stop reading from the server within 2 seconds of the player closing, another
  channel starting, or playback failing.
- **FR-005**: Transport-stream playback MUST be live only: no seeking back beyond the short live
  buffer, and resuming after pause returns to the live edge.
- **FR-006**: A stalled transport stream MUST get one automatic reconnect, then "The stream
  stopped" with **Try again**, as for HLS (005 FR-011). Going offline MUST show "No internet
  connection" and MUST NOT change the channel's health.
- **FR-007**: HLS playlists, including those whose segments are transport streams, MUST keep
  playing exactly as before; MP4 and WebM files likewise.

**Unplayable formats**

- **FR-008**: Before declaring a transport stream playable, the app MUST read its program list
  and decide from the video and audio formats it declares. A stream whose video format the
  player cannot decode MUST end with a specific message naming that format in plain words (for
  example "H.265 (HEVC) video", "MPEG-2 video") within 15 seconds of choosing Play.
- **FR-009**: When the video is playable but no audio track is, the app MUST play the picture and
  show a non-blocking note that the sound uses a format StreamShelf can't play (naming it, for
  example "AC-3 (Dolby Digital) audio"). When at least one audio track is playable, it MUST be
  used.
- **FR-010**: Scrambled (encrypted) transport streams MUST be reported with the existing
  "protected" message.
- **FR-011**: The generic "format isn't supported" message MUST remain for data that is none of
  the playable kinds, and its advice MUST list transport streams among the playable kinds.

**Honest labels (checks)**

- **FR-012**: A channel check MUST additionally record whether the live media it found can be
  played by the built-in player (playable; or not playable, with a reason such as DASH, FLV,
  unsupported video format, protected). Health status (Working, Unstable, Not working, Not
  checked yet) and how it is computed MUST NOT change.
- **FR-013**: Everywhere a channel's health is shown (cards, details, Home, player, playlists,
  Recently Played), a channel that is reachable but not playable MUST be labelled so in words, for
  example "Working · Can't be played here", with the reason in its details. The difference MUST
  NOT rely on colour alone.
- **FR-014**: Home MUST NOT feature a channel that is not playable, and genre rows and "playable"
  counts MUST exclude such channels. Discover and the browse pages that share its health filter
  MUST hide such channels in their default view, as Not working channels are hidden, and the
  health filter MUST offer a "Can't be played here" choice that lists them. Playlists and Recently
  Played keep showing them with their label.
- **FR-015**: Choosing Play on a channel recorded as not playable MUST still be allowed (the
  recording may be out of date) and MUST show the specific reason if the stream is still not
  playable.
- **FR-016**: Channels checked before this version keep their stored label until their next
  check; the upgrade MUST NOT re-check channels or contact any server by itself.

**Unchanged behaviour and quality rules**

- **FR-017**: Recently Played, playlists, the TV guide (Now and Next in the player) and the
  player's keyboard shortcuts MUST work the same for transport streams as for HLS.
- **FR-018**: All new labels, notes and messages MUST meet the 007 rules: reachable and usable by
  keyboard, announced with meaningful names by screen readers, readable in Windows High Contrast,
  and readable without cut-off at 200% text size.
- **FR-019**: Logs MUST NOT contain full stream addresses, paths or query strings (host only),
  as in 005.
- **FR-020**: Automated tests MUST use generated transport-stream data and local test servers
  only; no test contacts the internet.

### Key Entities *(include if feature involves data)*

- **Playback kind**: how a stream is played; gains new kinds, *live transport stream* and *live
  audio stream*, beside HLS and progressive file.
- **Stream formats**: the video and audio formats a transport stream declares in its program list
  (for example H.264, H.265, MPEG-2 video; AAC, MPEG audio, AC-3), used to decide playability and
  to word messages. Not stored per channel beyond the check result below.
- **Playability** (per channel, from its latest check): playable, or not playable with a reason
  (DASH, FLV, unsupported video format with its name, protected, another video format). Stored
  with the check result alongside health; absent for channels not yet checked by this version.
- **Playback session**: unchanged from 005 (one at a time, exists only while the player is open),
  with the new kind and a possible "sound can't be played" note.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A known-good live transport stream with H.264 video and AAC audio shows moving
  picture with sound within 5 seconds of choosing Play, in 10 of 10 attempts on a normal broadband
  connection (the same target as HLS in 005).
- **SC-002**: Of a user's channels that are Working but whose address sends a transport stream
  with H.264 video, at least 90% that play in a common media player also play in StreamShelf
  (checked on a sample of 20 from a real library).
- **SC-003**: A transport stream plays for 2 hours with the app's memory use staying within 50 MB
  of its use after the first minute.
- **SC-004**: Closing the player, or starting another channel, stops all network traffic for the
  previous stream within 2 seconds.
- **SC-004a**: A plain MP3 and a plain AAC radio stream each start playing sound within 5 seconds
  of choosing Play, in 10 of 10 attempts against local test servers.
- **SC-005**: For a reference set of unplayable streams (H.265 video, MPEG-2 video, AC-3-only
  audio, scrambled, a non-media response), 100% end with their specific message or note within
  15 seconds; none shows an unexplained black screen or silent picture.
- **SC-006**: After this version checks a library, 0 channels labelled plain Working fail on Play
  with a format or codec message (any such failure shows "Can't be played here" beforehand).
- **SC-007**: 0 requests go to local, loopback, link-local or private addresses during
  transport-stream playback, including after redirects; logs contain 0 full stream addresses.
- **SC-008**: HLS, MP4 and WebM playback behave as before: all existing playback tests pass
  unchanged, and the HLS start-up target of 005 still holds.
- **SC-009**: Every new label, note and message is reachable and announced correctly with
  keyboard and screen reader, and readable in High Contrast and at 200% text size.

## Assumptions

- **Codecs**: what the built-in player can decode is what the app's web engine (WebView2 on
  Windows 10 and 11) decodes without extra installs: H.264 video and AAC or MPEG audio. H.265,
  MPEG-2 video, AC-3 and E-AC-3 are treated as not playable even if some PCs could decode them,
  so the result is the same on every PC. Transcoding is out of scope.
- **Repackaging**: the stream is repackaged on the fly into a form the web engine plays, without
  re-encoding; the choice of method belongs to the plan. No external program is installed or run.
- **Live edge**: a short buffer (seconds, not minutes) is kept; there is no timeshift.
- **Checks**: deciding playability reuses the bytes a check already reads (for transport streams,
  the first part of the stream including its program list); checks do not download more than
  today by more than a small, fixed amount, and their per-host limits and spacing are unchanged.
- **Other check-found formats**: FLV streams are labelled "Can't be played here" in this version;
  plain MP3/AAC audio streams play (User Story 4).
- **Data**: playability is stored with each channel's check result (a schema change with the
  usual backup before upgrade); channels keep their health and history.
- **Scope**: UDP, RTP and multicast addresses, RTMP and RTSP, DASH playback, DRM, recording,
  timeshift and an external player are out of scope.
- **Tests**: automated tests use generated transport-stream data and local test servers only
  (constitution Principle IV). Playing real public streams is a manual check (SC-001, SC-002).

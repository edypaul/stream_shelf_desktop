# Contract: UI (Phase 5)

Extends [004 contracts/ui.md](../../004-discovery-experience/contracts/ui.md). Wording follows
Phase 3: never "guaranteed", "live and working" or "online"; "Live" only labels a live stream.

## Play in the channel detail panel

- A **Play** button (accent filled button, `Play` icon) at the top of the detail panel, before
  Check again, in Discover, the per-source list and Recently Played.
- **When offered**: for every channel of a turned-on source, whatever its health (FR-001). Hidden
  for a missing channel.
- **Not working or Not checked yet**: a short line under the button: "The last check failed: it
  may not play." or "Not checked yet: it may not play." (US1-7).

## Player view

```text
┌──────────────────────────────────────────────────────────────────────┐
│ ←  Euronews HD          ● Working · Checked 3 min ago      LIVE       │  ← top bar
│                                                                      │
│                          [ video, letterboxed ]                      │
│                                                                      │
│ ▶/❚❚   🔊 ━━━━━━○━━   ⛶ Full screen                         ✕ Close   │  ← control bar
└──────────────────────────────────────────────────────────────────────┘
```

- **Layout**: a `dialog` (modal, `aria-label="Player: ‹channel name›"`) that covers the whole
  window, black background. The page under it stays mounted and `inert`.
- **Top bar**:
  - Back arrow (`aria-label="Close player"`), the channel name (`dir="auto"`)
  - the health chip with check time (updates live from `channel-health-updated`)
  - a "LIVE" badge for live HLS (text, not color alone)
- **Control bar**:
  - Play/Pause toggle (`aria-label` "Pause" / "Play", `aria-pressed` not used)
  - Mute toggle ("Mute" / "Unmute")
  - Volume slider (`role="slider"`, "Volume", 0–100, `aria-valuetext="70 %"`)
  - Full screen toggle ("Full screen" / "Exit full screen")
  - Close
- **Starting**: a spinner (motion-safe) and "Starting…" (polite live region).
- **Sound only**: when the stream has no video, "Sound only" text over a dark background.
- **Controls auto-hide**: after 3 s of no pointer movement while playing. They show again on
  pointer movement or any key, and stay while a control has focus, while paused, starting or
  failed. With reduced motion they appear and hide without fading.
- **Focus**: on open, focus goes to the Play/Pause button. On close, focus returns to the element
  that opened the player (FR-006).

## Player keyboard (FR-022)

| Key | Action |
|---|---|
| Space or K | Pause / play (when focus is not on a button, where Space activates the button) |
| M | Mute / unmute |
| Up / Down | Volume +10 % / −10 % (when focus is not on the slider, which handles its own arrows) |
| F | Full screen on / off |
| Escape | Leave full screen; when not full screen, close the player |
| Tab / Shift+Tab | Move between controls (focus stays inside the player) |

## Playback errors

Shown in the middle of the player as a panel (`role="alert"`, announced once, FR-013), with the reason,
the advice, and actions. Focus moves to the first action. This table is the authority for which
actions each reason offers (FR-009).

| Failure | Message | Advice | Actions |
|---|---|---|---|
| `unsupported` | This stream's format isn't supported. | StreamShelf can play HLS streams and common MP4 or WebM video. | Check again, Close |
| `protected` | This stream is protected and can't be played in StreamShelf. | Protected (DRM) streams need the broadcaster's own app. | Close |
| `refused` | The stream's server refused to play it. | It may be limited to some countries or need a subscription. | Try again, Check again, Close |
| `not_found` | The stream wasn't found on its server. | The channel may have moved. Checking it updates its status. | Try again, Check again, Close |
| `blocked_address` | This stream is on a local network address, so it can't be played. | StreamShelf only plays streams from public internet addresses. | Close |
| `no_answer` | The stream's server didn't answer in time. | It may be busy or down. Try again in a moment. | Try again, Check again, Close |
| `stream_stopped` | The stream stopped. | StreamShelf tried to reconnect once. | Try again, Check again, Close |
| `offline` | No internet connection. | Check your connection, then try again. The channel's status was not changed. | Try again, Close |

- **Check again**: runs `check_channel` (Phase 3) and shows the result line under the message
  ("Checked just now: Working"). Playback itself never changes health (FR-017).
- **Try again**: starts a new session.

## Recently Played (`/recent`)

- **Layout**:
  - Heading "Recently Played"
  - a list (`aria-label="Recently Played"`) of rows, newest first. Each row has logo or
    initials, name, country, health chip, and "Played 5 minutes ago".
  - Paged as the user scrolls (≤ 200 per request).
- **Choosing a row**: opens the shared detail panel with Play (FR-019).
- **Unavailable entries**: shown at 60 % opacity with "No longer available" and no health; they
  cannot be opened or played (FR-021).
- **Clear history**: a button opening an `alertdialog` ("Clear playback history?" / "Recently
  Played will be emptied. Channels are not affected." / Cancel, Clear).
- **Empty**: "No channels played yet", plus "Channels you play appear here." When the setting is
  off: "Playback history is off", with a link to Settings.

## Settings → Keep playback history (changed)

- **Future hint**: the "Takes effect in a future update" hint is removed.
- **Description**: "Remember the channels you play on this device, for Recently Played."
- **Turning it off**: when there is history, an `alertdialog` appears ("Delete playback history
  too?" / "Recently Played has N channels." / Keep history, Delete). Either way the setting is
  saved as off (FR-020).

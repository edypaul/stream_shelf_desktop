// Player state (specs/005-channel-playback data-model.md "States"): one playback at a time,
// opened from a Play button and closed back to it (FR-005, FR-006). Volume and mute are the
// settings `playerVolume` and `playerMuted` (data-model.md), remembered between channels
// and launches (FR-007).
import { create } from "zustand";
import {
  errorMessage,
  isAppError,
  setPlayerFullscreen,
  startPlayback,
  stopPlayback,
  updateSettings,
  type PlaybackFailure,
  type PlaybackKind,
  type PlayerChannel,
} from "../../lib/tauri";
import { useSettingsStore } from "../../stores/settingsStore";

export type PlayerStatus = "idle" | "starting" | "playing" | "paused" | "reconnecting" | "failed";

/** What the Play button knows before the backend answers. */
export type PlayRequest = { id: string; name: string };

type PlayerState = {
  status: PlayerStatus;
  /** The channel as the backend reported it, or as the Play button named it. */
  channel: (PlayerChannel | PlayRequest) | null;
  sessionId: string | null;
  kind: PlaybackKind | null;
  src: string | null;
  failure: PlaybackFailure | null;
  /** A command error that is not a playback failure (for example a missing channel). */
  error: string | null;
  soundOnly: boolean;
  fullscreen: boolean;
  volume: number;
  muted: boolean;
  /** Where focus returns when the player closes (FR-006). */
  opener: HTMLElement | null;
  play: (channel: PlayRequest, opener: HTMLElement | null) => Promise<void>;
  close: () => void;
  markPlaying: () => void;
  setSoundOnly: (soundOnly: boolean) => void;
  fail: (failure: PlaybackFailure) => void;
  togglePause: () => void;
  setVolume: (volume: number) => void;
  changeVolume: (delta: number) => void;
  toggleMute: () => void;
  setFullscreen: (on: boolean) => void;
};

const clampVolume = (v: number) => Math.max(0, Math.min(100, Math.round(v)));

/** Each Play gets a number; answers for an older one are ignored. */
let request = 0;
let saveTimer: ReturnType<typeof setTimeout> | null = null;
export const VOLUME_SAVE_DELAY_MS = 400;

function scheduleSave(volume: number, muted: boolean) {
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    saveTimer = null;
    void updateSettings({ playerVolume: volume, playerMuted: muted }).then(
      (settings) => useSettingsStore.setState({ settings }),
      () => {
        // Not saved: the choice still applies to this playback.
      },
    );
  }, VOLUME_SAVE_DELAY_MS);
}

function storedSound() {
  const settings = useSettingsStore.getState().settings;
  return settings
    ? { volume: settings.playerVolume, muted: settings.playerMuted }
    : { volume: 100, muted: false };
}

export const initialPlayerState = {
  status: "idle" as PlayerStatus,
  channel: null,
  sessionId: null,
  kind: null,
  src: null,
  failure: null,
  error: null,
  soundOnly: false,
  fullscreen: false,
  volume: 100,
  muted: false,
  opener: null,
};

export const usePlayerStore = create<PlayerState>()((set, get) => ({
  ...initialPlayerState,

  async play(channel, opener) {
    const mine = ++request;
    const previous = get().sessionId;
    useSettingsStore.getState().ensureLoaded();
    set({
      ...initialPlayerState,
      ...storedSound(),
      status: "starting",
      channel,
      // A Try again keeps the original opener.
      opener: opener ?? get().opener,
      fullscreen: get().fullscreen,
    });
    if (previous) void stopPlayback(previous).catch(() => {});
    try {
      const result = await startPlayback(channel.id);
      if (mine !== request) {
        // Closed or replaced meanwhile: stop what this start created.
        if (result.status === "ready") void stopPlayback(result.sessionId).catch(() => {});
        return;
      }
      if (result.status === "ready") {
        set({
          channel: result.channel,
          sessionId: result.sessionId,
          kind: result.kind,
          src: result.src,
        });
      } else {
        set({ status: "failed", channel: result.channel, failure: result.failure });
      }
    } catch (e: unknown) {
      if (mine !== request) return;
      // `busy`: a newer Play or a Close replaced this start; that one decides.
      if (isAppError(e) && e.code === "busy") return;
      set({ status: "failed", error: errorMessage(e) });
    }
  },

  close() {
    if (get().status === "idle") return;
    request++;
    const { sessionId, fullscreen, opener } = get();
    void stopPlayback(sessionId).catch(() => {});
    if (fullscreen) void setPlayerFullscreen(false).catch(() => {});
    set({ ...initialPlayerState, volume: get().volume, muted: get().muted });
    // After the dialog unmounts, so its own focus handling does not override this.
    queueMicrotask(() => {
      if (opener?.isConnected) opener.focus();
    });
  },

  markPlaying() {
    const { status } = get();
    if (status === "starting" || status === "reconnecting") set({ status: "playing" });
  },

  setSoundOnly(soundOnly) {
    set({ soundOnly });
  },

  fail(failure) {
    if (get().status === "idle") return;
    set({ status: "failed", failure });
  },

  togglePause() {
    const { status } = get();
    if (status === "playing") set({ status: "paused" });
    else if (status === "paused") set({ status: "playing" });
  },

  setVolume(volume) {
    const v = clampVolume(volume);
    // Changing the volume while muted also unmutes, as most media players do.
    const muted = get().muted && v === get().volume;
    set({ volume: v, muted });
    scheduleSave(v, muted);
  },

  changeVolume(delta) {
    get().setVolume(get().volume + delta);
  },

  toggleMute() {
    const muted = !get().muted;
    set({ muted });
    scheduleSave(get().volume, muted);
  },

  setFullscreen(on) {
    if (get().fullscreen === on) return;
    set({ fullscreen: on });
    void setPlayerFullscreen(on).catch(() => set({ fullscreen: !on }));
  },
}));

/** Reset between tests. */
export function resetPlayerStore() {
  request++;
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = null;
  usePlayerStore.setState(initialPlayerState);
}

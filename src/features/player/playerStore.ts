// Player state (specs/005-channel-playback data-model.md "States"): one playback at a time,
// opened from a Play button and closed back to it (FR-005, FR-006). Volume and mute are the
// settings `playerVolume` and `playerMuted` (data-model.md), remembered between channels
// and launches (FR-007). Failures (US2): a 15 s start limit (FR-010), one automatic
// reconnect (FR-011, research.md R9), and the reason from the gateway (research.md R8).
import { create } from "zustand";
import {
  errorMessage,
  isAppError,
  playbackFailure,
  playbackStarted,
  setPlayerFullscreen,
  playPlaylistEntry,
  startPlayback,
  stopPlayback,
  updateSettings,
  type PlaybackFailure,
  type PlaybackKind,
  type PlayerChannel,
} from "../../lib/tauri";
import { useSettingsStore } from "../../stores/settingsStore";
import type { EngineFailureHint } from "./engine";

export type PlayerStatus = "idle" | "starting" | "playing" | "paused" | "reconnecting" | "failed";

/** A playlist entry played from its playlist (specs/006 research.md R12). */
export type PlaylistEntryRef = { playlistId: string; entryId: string };

/** What the Play button knows before the backend answers. `entry` plays a playlist entry
 *  through `play_playlist_entry` instead of `start_playback`. */
export type PlayRequest = { id: string; name: string; entry?: PlaylistEntryRef };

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
  /** 010: the format named by an `unsupported_video` failure. */
  detail: string | null;
  /** 010: the sound format that can't play while the picture does (research.md R6). */
  soundNote: string | null;
  soundOnly: boolean;
  fullscreen: boolean;
  volume: number;
  muted: boolean;
  /** Automatic reconnects used in this playback: at most one (FR-011). */
  reconnects: number;
  /** Bumped to make the player load the session again (the reconnect). */
  attempt: number;
  /** The playlist entry being played, if it was started from a playlist. */
  entry: PlaylistEntryRef | null;
  /** Where focus returns when the player closes (FR-006). */
  opener: HTMLElement | null;
  /** Bumped each time the backend has recorded a play, so Recently Played can refresh. */
  historyVersion: number;
  play: (channel: PlayRequest, opener: HTMLElement | null) => Promise<void>;
  /** Play the same channel again (Try again); focus still returns to the first opener. */
  retry: () => Promise<void>;
  close: () => void;
  markPlaying: () => void;
  setSoundOnly: (soundOnly: boolean) => void;
  dismissSoundNote: () => void;
  fail: (failure: PlaybackFailure) => void;
  /** Nothing new played for a while, or the stream broke mid-play (research.md R9). */
  stall: () => void;
  /** The engine gave up. */
  engineFailed: (hint: EngineFailureHint) => void;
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
let startTimer: ReturnType<typeof setTimeout> | null = null;
export const VOLUME_SAVE_DELAY_MS = 400;
/** Play must show a picture, or a reason, within this long (FR-010). */
export const START_LIMIT_MS = 15_000;

function clearStartTimer() {
  if (startTimer) clearTimeout(startTimer);
  startTimer = null;
}

const isOffline = () => typeof navigator !== "undefined" && navigator.onLine === false;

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
  detail: null as string | null,
  soundNote: null as string | null,
  soundOnly: false,
  fullscreen: false,
  volume: 100,
  muted: false,
  reconnects: 0,
  attempt: 0,
  opener: null,
  entry: null,
  historyVersion: 0,
};

export const usePlayerStore = create<PlayerState>()((set, get) => {
  /**
   * End this playback with the reason the gateway recorded, or `fallback` (research.md R8).
   * No network wins over both; after the reconnect, `stallOnly` keeps a stall a stall
   * unless every request found no network.
   */
  async function failFromSession(fallback: PlaybackFailure, stallOnly = false) {
    const mine = request;
    clearStartTimer();
    if (isOffline()) {
      get().fail("offline");
      return;
    }
    const { sessionId } = get();
    let recorded: PlaybackFailure | null = null;
    if (sessionId) {
      try {
        recorded = await playbackFailure(sessionId);
      } catch {
        recorded = null;
      }
    }
    if (mine !== request) return;
    if (stallOnly) get().fail(recorded === "offline" ? "offline" : fallback);
    else get().fail(recorded ?? fallback);
  }

  return {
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
        entry: channel.entry ?? null,
        // A Try again keeps the original opener.
        opener: opener ?? get().opener,
        fullscreen: get().fullscreen,
      });
      if (previous) void stopPlayback(previous).catch(() => {});
      clearStartTimer();
      startTimer = setTimeout(() => {
        startTimer = null;
        if (mine !== request || get().status !== "starting") return;
        // Still nothing: stop the start (or the session) and say why (FR-010).
        if (get().sessionId) {
          void failFromSession("no_answer");
        } else {
          request++;
          void stopPlayback(null).catch(() => {});
          get().fail(isOffline() ? "offline" : "no_answer");
        }
      }, START_LIMIT_MS);
      try {
        const result = channel.entry
          ? await playPlaylistEntry(channel.entry.playlistId, channel.entry.entryId)
          : await startPlayback(channel.id);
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
            soundNote: result.soundNote,
          });
        } else {
          clearStartTimer();
          set({
            status: "failed",
            channel: result.channel,
            failure: result.failure,
            detail: result.detail,
          });
        }
      } catch (e: unknown) {
        if (mine !== request) return;
        // `busy`: a newer Play or a Close replaced this start; that one decides.
        if (isAppError(e) && e.code === "busy") return;
        clearStartTimer();
        set({ status: "failed", error: errorMessage(e) });
      }
    },

    async retry() {
      const { channel, entry } = get();
      if (channel) {
        await get().play({ id: channel.id, name: channel.name, entry: entry ?? undefined }, null);
      }
    },

    close() {
      if (get().status === "idle") return;
      request++;
      clearStartTimer();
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
      const { status, sessionId } = get();
      if (status === "starting" || status === "reconnecting") {
        clearStartTimer();
        set({ status: "playing" });
        // The first frame of this session counts as played (research.md R12); the backend
        // records it only while Keep playback history is on.
        if (status === "starting" && sessionId) {
          playbackStarted(sessionId).then(
            () => set((s) => ({ historyVersion: s.historyVersion + 1 })),
            () => {},
          );
        }
      }
    },

    dismissSoundNote() {
      set({ soundNote: null });
    },

    setSoundOnly(soundOnly) {
      set({ soundOnly });
    },

    fail(failure) {
      if (get().status === "idle") return;
      clearStartTimer();
      set({ status: "failed", failure });
    },

    stall() {
      const { status, reconnects } = get();
      if (status !== "playing" && status !== "reconnecting") return;
      if (reconnects === 0 && !isOffline()) {
        // The one automatic reconnect: load the session again from the live edge.
        set({ status: "reconnecting", reconnects: 1, attempt: get().attempt + 1 });
        return;
      }
      void failFromSession("stream_stopped", true);
    },

    engineFailed(hint) {
      const { status, reconnects } = get();
      if (status === "idle" || status === "failed") return;
      if (hint === "unsupported") {
        get().fail("unsupported");
        return;
      }
      // A network failure mid-stream gets the one reconnect, like a stall.
      if (hint === "network" && reconnects === 0 && (status === "playing" || status === "paused")) {
        set({ status: "playing" });
        get().stall();
        return;
      }
      if (reconnects > 0) {
        void failFromSession("stream_stopped");
        return;
      }
      void failFromSession(hint === "media" ? "unsupported" : "no_answer");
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
  };
});

/** Reset between tests. */
export function resetPlayerStore() {
  request++;
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = null;
  clearStartTimer();
  usePlayerStore.setState(initialPlayerState);
}

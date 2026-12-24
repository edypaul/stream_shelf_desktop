// Scan state for every screen (specs/003-stream-validation-scan, research.md R8): the live
// `ScanStatus`, per-channel health patches from `channel-health-updated`, the first-scan
// notice (FR-026) and polite announcements. One subscription per app run.
import { create } from "zustand";
import {
  cancelScan,
  errorMessage,
  getScanStatus,
  getSettings,
  onChannelHealthUpdated,
  onScanStatus,
  startScan,
  updateSettings,
  type ChannelHealthUpdate,
  type ScanStatus,
  type ScanTrigger,
  type Settings,
} from "../lib/tauri";
import { useSettingsStore } from "./settingsStore";
import { useSourcesStore } from "./sourcesStore";
import { liveCannotPlay } from "../lib/health";

export const NOTHING_DUE = "All channels were checked recently.";

/** A stored row with the newest live health applied (research.md R8). */
export function patchChannel<
  T extends {
    id: string;
    healthStatus: ChannelHealthUpdate["health"];
    lastCheckedAt: string | null;
    healthReason: ChannelHealthUpdate["reason"];
    failureKind: ChannelHealthUpdate["failureKind"];
    cannotPlay: ChannelHealthUpdate["cannotPlay"];
  },
>(channel: T, live: ReadonlyMap<string, ChannelHealthUpdate>): T {
  const u = live.get(channel.id);
  if (!u) return channel;
  return {
    ...channel,
    healthStatus: u.health,
    lastCheckedAt: u.lastCheckedAt ?? channel.lastCheckedAt,
    healthReason: u.reason,
    failureKind: u.failureKind,
    // 010: a "checking" marker keeps the stored label until the result.
    cannotPlay: liveCannotPlay(u, channel.cannotPlay),
  };
}

type Pending = { trigger: ScanTrigger; force: boolean };

type ScanState = {
  status: ScanStatus | null;
  /** Newest health per channel seen in this run, applied over loaded rows. */
  live: ReadonlyMap<string, ChannelHealthUpdate>;
  /** Text for the polite live region (start, end, notices; never per-second progress). */
  announcement: string;
  /** The first-scan notice is open, holding the scan it would start. */
  notice: Pending | null;
  /** A start or stop request is in flight. */
  busy: boolean;
  error: string | null;
  subscribed: boolean;
  startupRequested: boolean;
  /** Subscribe to scan events and load the current status (idempotent). */
  init: () => Promise<void>;
  /** Start a scan, showing the first-scan notice first if it was never acknowledged. */
  requestScan: (trigger: ScanTrigger, force: boolean) => Promise<void>;
  /** Once per app run, after stored data is shown (FR-016). */
  requestStartupScan: () => Promise<void>;
  checkNow: (force?: boolean) => Promise<void>;
  stop: () => Promise<void>;
  /** Notice: Continue. */
  acceptNotice: () => Promise<void>;
  /** Notice: Turn off automatic checks. */
  declineNotice: () => Promise<void>;
  /** Notice: Escape. Nothing is started or saved. */
  dismissNotice: () => void;
  applyUpdates: (updates: ChannelHealthUpdate[]) => void;
};

export const initialScanState = {
  status: null,
  live: new Map<string, ChannelHealthUpdate>(),
  announcement: "",
  notice: null,
  busy: false,
  error: null,
  subscribed: false,
  startupRequested: false,
} as const;

const count = (n: number) => n.toLocaleString();

/** "Check finished: 1,820 working, 90 unstable, 190 not working". */
export function endAnnouncement(status: ScanStatus): string {
  if (status.notice) return status.notice;
  const s = status.lastScan;
  if (!s) return "Check finished.";
  return `Check finished: ${count(s.healthy)} working, ${count(s.degraded)} unstable, ${count(s.unavailable)} not working`;
}

/**
 * A command's reply can arrive after later `scan-status` events: Tauri does not order replies
 * against events. A running or stopping reply for a scan that has already ended is out of date.
 */
export function isStale(incoming: ScanStatus, current: ScanStatus | null): boolean {
  return (
    incoming.state !== "idle" &&
    current?.state === "idle" &&
    incoming.startedAt !== null &&
    current.lastScan?.startedAt === incoming.startedAt
  );
}

async function currentSettings(): Promise<Settings | null> {
  const cached = useSettingsStore.getState().settings;
  if (cached) return cached;
  try {
    const settings = await getSettings();
    useSettingsStore.setState({ settings });
    return settings;
  } catch {
    return null;
  }
}

export const useScanStore = create<ScanState>()((set, get) => {
  function onStatus(status: ScanStatus) {
    const before = get().status;
    if (isStale(status, before)) return;
    const wasRunning = before !== null && before.state !== "idle";
    let announcement = get().announcement;
    if (status.state === "running" && !wasRunning) announcement = "Checking channels started";
    if (status.state === "idle" && wasRunning) {
      announcement = endAnnouncement(status);
      // Source health totals changed; refresh them if the Sources list is loaded.
      if (useSourcesStore.getState().sources) void useSourcesStore.getState().load();
    }
    set({ status, announcement });
  }

  async function start(trigger: ScanTrigger, force: boolean) {
    set({ busy: true, error: null });
    try {
      const status = await startScan(trigger, force);
      if (status) onStatus(status);
    } catch (error: unknown) {
      set({ error: errorMessage(error), announcement: errorMessage(error) });
    } finally {
      set({ busy: false });
    }
  }

  async function saveSettings(patch: Parameters<typeof updateSettings>[0]) {
    try {
      useSettingsStore.setState({ settings: await updateSettings(patch) });
      return true;
    } catch (error: unknown) {
      set({ error: errorMessage(error), announcement: errorMessage(error) });
      return false;
    }
  }

  return {
    ...initialScanState,

    init: async () => {
      if (get().subscribed) return;
      set({ subscribed: true });
      // When the sources list changes (a source added, updated, turned on or off, removed),
      // the backend drops "All channels were checked recently.": read the status again so the
      // sidebar and Home follow (found in specs/008 H2).
      useSourcesStore.subscribe((now, before) => {
        if (now.sources === before.sources || !now.sources || !before.sources) return;
        if (get().status?.state !== "idle") return;
        getScanStatus().then(
          (status) => {
            if (status && !isStale(status, get().status)) set({ status });
          },
          () => {},
        );
      });
      try {
        await onScanStatus(onStatus);
        await onChannelHealthUpdated((updates) => get().applyUpdates(updates));
      } catch {
        // No event bridge (for example in tests without mocked events): status still loads.
      }
      try {
        const status = await getScanStatus();
        if (status && !isStale(status, get().status)) set({ status });
      } catch {
        // Keep the indicator in its neutral state.
      }
    },

    requestScan: async (trigger, force) => {
      const settings = await currentSettings();
      // Without settings the notice cannot be honoured, so nothing starts.
      if (!settings) return;
      if (trigger === "startup" && !settings.scanOnStartup) return;
      if (!settings.scanNoticeAcknowledged) {
        set({ notice: { trigger, force } });
        return;
      }
      await start(trigger, force);
    },

    requestStartupScan: async () => {
      if (get().startupRequested) return;
      set({ startupRequested: true });
      await get().init();
      await get().requestScan("startup", false);
    },

    checkNow: (force = false) => get().requestScan("manual", force),

    stop: async () => {
      set({ busy: true });
      try {
        const status = await cancelScan();
        if (status) onStatus(status);
      } catch (error: unknown) {
        set({ error: errorMessage(error), announcement: errorMessage(error) });
      } finally {
        set({ busy: false });
      }
    },

    acceptNotice: async () => {
      const pending = get().notice;
      set({ notice: null });
      if (!pending) return;
      if (await saveSettings({ scanNoticeAcknowledged: true })) {
        await start(pending.trigger, pending.force);
      }
    },

    declineNotice: async () => {
      set({ notice: null });
      if (await saveSettings({ scanOnStartup: false })) {
        set({ announcement: "Automatic checks turned off" });
      }
    },

    dismissNotice: () => set({ notice: null }),

    applyUpdates: (updates) => {
      if (updates.length === 0) return;
      set((s) => {
        const live = new Map(s.live);
        for (const u of updates) {
          const prev = live.get(u.channelId);
          // A "checking" marker keeps the last known check time and playability.
          live.set(u.channelId, {
            ...u,
            lastCheckedAt: u.lastCheckedAt ?? prev?.lastCheckedAt ?? null,
            cannotPlay: u.health === "checking" ? (prev?.cannotPlay ?? null) : u.cannotPlay,
          });
        }
        return { live };
      });
    },
  };
});

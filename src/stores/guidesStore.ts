// TV guides (specs/009-tv-guide contracts/ui.md "Settings → TV guide"): the list, one read at a
// time, refusals as plain messages, and polite announcements of results.
import { create } from "zustand";
import {
  addGuideFromFile,
  addGuideFromSource,
  addGuideFromUrl,
  errorMessage,
  listGuides,
  refreshGuide,
  removeGuide,
  renameGuide,
  setGuideEnabled,
  updateGuideFromFile,
  type GuideOutcome,
  type GuideSummary,
} from "../lib/tauri";

/** `reading` while a new guide is added (no ID yet). */
export const NEW_GUIDE = "new";

type GuidesState = {
  guides: GuideSummary[] | null;
  loadError: string | null;
  /** The guide being read (or {@link NEW_GUIDE}); other reads wait. */
  reading: string | null;
  /** The last refusal or failure, shown as an alert. */
  error: string | null;
  /** Text for the polite live region. */
  announcement: string;
  /** Bumped by every change, so Now/Next can read again (research.md R12). */
  version: number;
  load: () => Promise<void>;
  addFile: (name?: string) => Promise<void>;
  /** Returns the refusal or error message, or null when the guide was read. */
  addUrl: (url: string, name?: string) => Promise<string | null>;
  /** The guide a source's playlist names; returns the refusal or error message, if any. */
  addFromSource: (sourceId: string) => Promise<string | null>;
  update: (guideId: string) => Promise<void>;
  refresh: (guideId: string) => Promise<void>;
  rename: (guideId: string, name: string) => Promise<string | null>;
  setEnabled: (guideId: string, enabled: boolean) => Promise<void>;
  remove: (guideId: string) => Promise<void>;
};

export const initialGuidesState = {
  guides: null,
  loadError: null,
  reading: null,
  error: null,
  announcement: "",
  version: 0,
} as const;

const upsert = (list: GuideSummary[] | null, guide: GuideSummary) => {
  const rest = (list ?? []).filter((g) => g.id !== guide.id);
  return [...rest, guide].sort((a, b) =>
    a.addedAt === b.addedAt ? a.id.localeCompare(b.id) : a.addedAt.localeCompare(b.addedAt),
  );
};

const n = (v: number) => v.toLocaleString();

export const useGuidesStore = create<GuidesState>()((set, get) => {
  /** Apply an outcome; returns its refusal message, if any. */
  function apply(outcome: GuideOutcome): string | null {
    switch (outcome.status) {
      case "cancelled":
        return null;
      case "read":
        set((s) => ({
          guides: upsert(s.guides, outcome.guide),
          error: null,
          announcement: `Guide read: ${n(outcome.report.programmesKept)} programmes, ${n(
            outcome.report.matchedChannels,
          )} of your channels matched.`,
          version: s.version + 1,
        }));
        return null;
      case "not_modified":
        set((s) => ({
          guides: upsert(s.guides, outcome.guide),
          error: null,
          announcement: "The guide hasn't changed.",
        }));
        return null;
      case "refused":
        set({ error: outcome.message, announcement: outcome.message });
        return outcome.message;
    }
  }

  async function run(id: string, action: () => Promise<GuideOutcome>): Promise<string | null> {
    if (get().reading) return null;
    set({ reading: id, error: null });
    try {
      const message = apply(await action());
      // A refused refresh records its reason on the guide: show it on the row.
      if (message && id !== NEW_GUIDE) await get().load();
      return message;
    } catch (e: unknown) {
      const message = errorMessage(e);
      set({ error: message, announcement: message });
      return message;
    } finally {
      set({ reading: null });
    }
  }

  return {
    ...initialGuidesState,
    load: async () => {
      try {
        set({ guides: await listGuides(), loadError: null });
      } catch (e: unknown) {
        set({ loadError: errorMessage(e) });
      }
    },
    addFile: async (name) => {
      await run(NEW_GUIDE, () => addGuideFromFile(name));
    },
    addUrl: (url, name) => run(NEW_GUIDE, () => addGuideFromUrl(url, name)),
    addFromSource: (sourceId) => run(NEW_GUIDE, () => addGuideFromSource(sourceId)),
    update: async (guideId) => {
      await run(guideId, () => updateGuideFromFile(guideId));
    },
    refresh: async (guideId) => {
      await run(guideId, () => refreshGuide(guideId));
    },
    rename: async (guideId, name) => {
      try {
        const guide = await renameGuide(guideId, name);
        set((s) => ({ guides: upsert(s.guides, guide) }));
        return null;
      } catch (e: unknown) {
        return errorMessage(e);
      }
    },
    setEnabled: async (guideId, enabled) => {
      try {
        const guide = await setGuideEnabled(guideId, enabled);
        set((s) => ({ guides: upsert(s.guides, guide), version: s.version + 1 }));
      } catch (e: unknown) {
        set({ error: errorMessage(e) });
      }
    },
    remove: async (guideId) => {
      try {
        await removeGuide(guideId);
        set((s) => ({
          guides: (s.guides ?? []).filter((g) => g.id !== guideId),
          announcement: "Guide removed.",
          version: s.version + 1,
        }));
      } catch (e: unknown) {
        set({ error: errorMessage(e) });
      }
    },
  };
});

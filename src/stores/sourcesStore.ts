import { create } from "zustand";
import {
  addSourceFromFile,
  addSourceFromUrl,
  errorMessage,
  listSources,
  refreshSource,
  removeSource,
  renameSource,
  setSourceEnabled,
  updateSourceFromFile,
  type ImportReport,
  type SourceSummary,
} from "../lib/tauri";

export type ImportResult = "imported" | "cancelled" | "error";

type SourcesState = {
  sources: SourceSummary[] | null;
  loadError: string | null;
  /** An import or update is running (one at a time; research.md R10). */
  importing: boolean;
  /** Source being updated, or null while adding a new one. */
  importingSourceId: string | null;
  /** Web sources whose last Refresh now found nothing new ("No changes"). */
  unchanged: ReadonlySet<string>;
  /** Most recent finished import, shown under the Sources heading. */
  lastOutcome: { sourceId: string; report: ImportReport } | null;
  /** Rejection or failure message shown in an alert. */
  error: string | null;
  /** Text for the polite live region. */
  announcement: string;
  load: () => Promise<void>;
  add: (displayName?: string) => Promise<ImportResult>;
  update: (sourceId: string) => Promise<ImportResult>;
  /** Add a web catalog. Resolves to an error message, or null on success. */
  addFromUrl: (url: string, displayName?: string) => Promise<string | null>;
  /** Refresh a web catalog now. */
  refresh: (sourceId: string) => Promise<void>;
  /** Resolves to an error message, or null on success. */
  rename: (sourceId: string, displayName: string) => Promise<string | null>;
  setEnabled: (sourceId: string, enabled: boolean) => Promise<void>;
  remove: (sourceId: string) => Promise<void>;
};

export const initialSourcesState = {
  sources: null,
  loadError: null,
  importing: false,
  importingSourceId: null,
  unchanged: new Set<string>(),
  lastOutcome: null,
  error: null,
  announcement: "",
} as const;

const byName = (a: SourceSummary, b: SourceSummary) =>
  a.displayName.localeCompare(b.displayName, undefined, { sensitivity: "base" }) ||
  a.id.localeCompare(b.id);

const upsert = (list: SourceSummary[] | null, source: SourceSummary) =>
  [...(list ?? []).filter((s) => s.id !== source.id), source].sort(byName);

const skippedTotal = (report: ImportReport) => report.skipped.reduce((sum, s) => sum + s.count, 0);

const plural = (n: number, one: string, many: string) =>
  `${n.toLocaleString()} ${n === 1 ? one : many}`;

export const useSourcesStore = create<SourcesState>()((set, get) => {
  /** Shared add/update flow. The store, not the component, owns the request, so it
   *  finishes even if the dialog closes or the user navigates away. */
  async function runImport(
    sourceId: string | null,
    request: () => ReturnType<typeof addSourceFromFile>,
  ): Promise<ImportResult> {
    set({ importing: true, importingSourceId: sourceId, error: null });
    try {
      const outcome = await request();
      if (outcome.status === "cancelled") return "cancelled";
      const { source, report } = outcome;
      const skipped = skippedTotal(report);
      const announcement = sourceId
        ? `Updated ${source.displayName}: ${report.added} added, ${report.updated} updated, ${report.removed} removed. ${plural(skipped, "entry", "entries")} skipped.`
        : `Imported ${plural(report.added, "channel", "channels")} from ${report.fileName}. ${plural(skipped, "entry", "entries")} skipped.`;
      set((s) => ({
        sources: upsert(s.sources, source),
        lastOutcome: { sourceId: source.id, report },
        announcement,
      }));
      return "imported";
    } catch (error: unknown) {
      const message = errorMessage(error);
      set({ error: message, announcement: message });
      return "error";
    } finally {
      set({ importing: false, importingSourceId: null });
    }
  }

  return {
    ...initialSourcesState,

    load: async () => {
      try {
        const sources = await listSources();
        set({ sources: Array.isArray(sources) ? [...sources].sort(byName) : [], loadError: null });
      } catch (error: unknown) {
        set({ loadError: errorMessage(error) });
      }
    },

    add: (displayName) => {
      if (get().importing) return Promise.resolve("error");
      const name = displayName?.trim() ? displayName.trim() : undefined;
      return runImport(null, () => addSourceFromFile(name));
    },

    update: (sourceId) => {
      if (get().importing) return Promise.resolve("error");
      return runImport(sourceId, () => updateSourceFromFile(sourceId));
    },

    addFromUrl: async (url, displayName) => {
      if (get().importing) return "Another import is running. Try again when it finishes.";
      const name = displayName?.trim() ? displayName.trim() : undefined;
      set({ importing: true, importingSourceId: null, error: null });
      try {
        const outcome = await addSourceFromUrl(url.trim(), name);
        if (outcome.status === "imported") {
          const { source, report } = outcome;
          const skipped = skippedTotal(report);
          set((s) => ({
            sources: upsert(s.sources, source),
            lastOutcome: { sourceId: source.id, report },
            announcement: `Imported ${plural(report.added, "channel", "channels")} from ${source.displayName}. ${plural(skipped, "entry", "entries")} skipped.`,
          }));
        }
        return null;
      } catch (error: unknown) {
        // Shown inline in the dialog, which stays open.
        return errorMessage(error);
      } finally {
        set({ importing: false, importingSourceId: null });
      }
    },

    refresh: async (sourceId) => {
      if (get().importing) return;
      set({ importing: true, importingSourceId: sourceId, error: null });
      const without = (ids: ReadonlySet<string>) => {
        const next = new Set(ids);
        next.delete(sourceId);
        return next;
      };
      try {
        const outcome = await refreshSource(sourceId);
        const { source } = outcome;
        if (outcome.status === "not_modified") {
          set((s) => ({
            sources: upsert(s.sources, source),
            unchanged: new Set(s.unchanged).add(sourceId),
            announcement: `${source.displayName}: no changes`,
          }));
        } else {
          const { report } = outcome;
          set((s) => ({
            sources: upsert(s.sources, source),
            unchanged: without(s.unchanged),
            lastOutcome: { sourceId: source.id, report },
            announcement: `Refreshed ${source.displayName}: ${report.added} added, ${report.updated} updated, ${report.removed} removed.`,
          }));
        }
      } catch (error: unknown) {
        const message = errorMessage(error);
        set((s) => ({ error: message, announcement: message, unchanged: without(s.unchanged) }));
        // The failure is recorded on the source (Last refresh failed …).
        await get().load();
      } finally {
        set({ importing: false, importingSourceId: null });
      }
    },

    rename: async (sourceId, displayName) => {
      try {
        const source = await renameSource(sourceId, displayName);
        set((s) => ({
          sources: upsert(s.sources, source),
          announcement: `Renamed to ${source.displayName}`,
        }));
        return null;
      } catch (error: unknown) {
        return errorMessage(error);
      }
    },

    setEnabled: async (sourceId, enabled) => {
      try {
        const source = await setSourceEnabled(sourceId, enabled);
        set((s) => ({
          sources: upsert(s.sources, source),
          announcement: `${source.displayName} turned ${enabled ? "on" : "off"}`,
        }));
      } catch (error: unknown) {
        set({ error: errorMessage(error), announcement: errorMessage(error) });
      }
    },

    remove: async (sourceId) => {
      const name = get().sources?.find((s) => s.id === sourceId)?.displayName ?? "Source";
      try {
        await removeSource(sourceId);
        set((s) => ({
          sources: (s.sources ?? []).filter((x) => x.id !== sourceId),
          lastOutcome: s.lastOutcome?.sourceId === sourceId ? null : s.lastOutcome,
          announcement: `${name} removed`,
        }));
      } catch (error: unknown) {
        set({ error: errorMessage(error), announcement: errorMessage(error) });
      }
    },
  };
});

// Discover state for the session (specs/004-discovery-experience research.md R10): the query,
// loaded pages, totals, scroll position and the "results may be out of date" flag. Kept in a
// module-level store, so leaving Discover and coming back restores everything (FR-013).
import { create } from "zustand";
import {
  discoverChannels,
  discoverFacets,
  errorMessage,
  type BrowseKind,
  type ChannelCard,
  type DiscoverFacets,
  type DiscoverQuery,
  type ScanStatus,
  type SourceSummary,
} from "../lib/tauri";
import { useScanStore } from "./scanStore";
import { useSourcesStore } from "./sourcesStore";

/** Cards per request (research.md R11). */
export const PAGE_SIZE = 120;
/** Wait after the last keystroke before searching (research.md R4). */
export const TYPING_DELAY_MS = 150;

export const DEFAULT_QUERY: DiscoverQuery = {
  text: "",
  countries: [],
  languages: [],
  genres: [],
  sources: [],
  health: "playable",
  sort: "name",
};

type DiscoverState = {
  query: DiscoverQuery;
  /** Loaded cards by page number. */
  pages: ReadonlyMap<number, ChannelCard[]>;
  /** Matches with the chosen health; null before the first result. */
  total: number | null;
  hiddenByHealth: number;
  /** Counts per filter value, asked for after each first page (research.md R4). */
  facets: DiscoverFacets | null;
  /** A reload is in flight (old cards stay, dimmed). */
  loading: boolean;
  error: string | null;
  /** Health or sources changed since these results were loaded (FR-021). */
  stale: boolean;
  /** Channels found to be gone (FR-017). */
  missing: ReadonlySet<string>;
  /** Grid scroll offset and focused card, restored on return (FR-013). */
  scrollTop: number;
  focusIndex: number;
  /** Text for the polite live region: once per result, never per keystroke. */
  announcement: string;
  /** Bumped by every reload, so the grid starts again at the top. */
  version: number;
  /** Load the first page if nothing was loaded yet, and watch scans and sources. */
  init: () => void;
  /** Change the search text; results follow 150 ms after typing stops. */
  setText: (text: string) => void;
  /** Change any part of the query and reload at once. */
  setQuery: (patch: Partial<DiscoverQuery>) => void;
  /** Only this filter value: search empty, health default, sort kept (FR-019). */
  showOnly: (kind: BrowseKind, value: string) => void;
  /** Default filters with this sort, and this health choice when given (008 research.md R10). */
  showSorted: (sort: DiscoverQuery["sort"], health?: DiscoverQuery["health"]) => void;
  /** Reload from offset 0 with the current query. */
  reload: () => Promise<void>;
  /** Load page `page`, if it is not loaded or loading. */
  ensurePage: (page: number) => void;
  markMissing: (channelId: string) => void;
  setScroll: (scrollTop: number) => void;
  setFocusIndex: (index: number) => void;
};

export const initialDiscoverState = {
  query: DEFAULT_QUERY,
  pages: new Map<number, ChannelCard[]>(),
  total: null,
  hiddenByHealth: 0,
  facets: null,
  loading: false,
  error: null,
  stale: false,
  missing: new Set<string>(),
  scrollTop: 0,
  focusIndex: 0,
  announcement: "",
  version: 0,
} as const;

/** Request bookkeeping lives outside the state: it never affects rendering. */
let generation = 0;
let requested = new Set<number>();
let typingTimer: ReturnType<typeof setTimeout> | undefined;
let watching = false;

/** Tests start from a clean slate. */
export function resetDiscoverStore() {
  generation += 1;
  requested = new Set();
  clearTimeout(typingTimer);
  typingTimer = undefined;
  useDiscoverStore.setState({ ...initialDiscoverState, pages: new Map(), missing: new Set() });
}

const plural = (n: number) => `${n.toLocaleString()} channel${n === 1 ? "" : "s"}`;

/** A scan that checked channels or refreshed catalogs has just ended. */
function scanChangedHealth(before: ScanStatus | null, after: ScanStatus | null): boolean {
  if (!before || !after || before.state === "idle" || after.state !== "idle") return false;
  const s = after.lastScan;
  return s !== null && (s.checked > 0 || s.catalogsRefreshed > 0);
}

/** What about the sources can change Discover's results. */
const sourcesSignature = (sources: SourceSummary[] | null) =>
  sources
    ?.map((s) => [s.id, s.enabled, s.channelCount, s.lastImportedAt, s.lastRefreshAt].join("|"))
    .join(";") ?? null;

export const useDiscoverStore = create<DiscoverState>()((set, get) => {
  function fetchPage(page: number, gen: number) {
    requested.add(page);
    discoverChannels(get().query, page * PAGE_SIZE, PAGE_SIZE).then(
      (result) => {
        if (gen !== generation) return; // an older query
        set((s) => ({
          pages: new Map(s.pages).set(page, result.items),
          total: result.total,
          hiddenByHealth: result.hiddenByHealth,
        }));
      },
      (error: unknown) => {
        if (gen !== generation) return;
        requested.delete(page);
        set({ error: errorMessage(error) });
      },
    );
  }

  /** Facets follow the cards, so the cards come first. A failure keeps the old counts. */
  function fetchFacets(gen: number) {
    discoverFacets(get().query).then(
      (facets) => {
        if (gen === generation) set({ facets });
      },
      () => {},
    );
  }

  function watch() {
    if (watching) return;
    watching = true;
    useScanStore.subscribe((s, prev) => {
      if (scanChangedHealth(prev.status, s.status) && get().total !== null) set({ stale: true });
    });
    useSourcesStore.subscribe((s, prev) => {
      const before = sourcesSignature(prev.sources);
      if (before !== null && before !== sourcesSignature(s.sources) && get().total !== null) {
        set({ stale: true });
      }
    });
  }

  return {
    ...initialDiscoverState,

    init: () => {
      watch();
      if (get().total === null && !get().loading) void get().reload();
    },

    setText: (text) => {
      set((s) => ({ query: { ...s.query, text } }));
      clearTimeout(typingTimer);
      typingTimer = setTimeout(() => void get().reload(), TYPING_DELAY_MS);
    },

    setQuery: (patch) => {
      clearTimeout(typingTimer);
      set((s) => ({ query: { ...s.query, ...patch } }));
      void get().reload();
    },

    showOnly: (kind, value) => {
      const query: DiscoverQuery = { ...DEFAULT_QUERY, sort: get().query.sort };
      if (kind === "country") query.countries = [value];
      else if (kind === "language") query.languages = [value];
      else query.genres = [value as DiscoverQuery["genres"][number]];
      clearTimeout(typingTimer);
      set({ query });
      void get().reload();
    },

    showSorted: (sort, health) => {
      const query: DiscoverQuery = {
        ...DEFAULT_QUERY,
        sort,
        health: health ?? DEFAULT_QUERY.health,
      };
      clearTimeout(typingTimer);
      set({ query });
      void get().reload();
    },

    reload: async () => {
      clearTimeout(typingTimer);
      generation += 1;
      const gen = generation;
      requested = new Set([0]);
      set({ loading: true, error: null });
      try {
        const result = await discoverChannels(get().query, 0, PAGE_SIZE);
        if (gen !== generation) return;
        set((s) => ({
          version: s.version + 1,
          pages: new Map([[0, result.items]]),
          total: result.total,
          hiddenByHealth: result.hiddenByHealth,
          loading: false,
          stale: false,
          missing: new Set<string>(),
          scrollTop: 0,
          focusIndex: 0,
          announcement: result.total === 0 ? "No channels found" : `${plural(result.total)} found`,
        }));
        fetchFacets(gen);
      } catch (error: unknown) {
        if (gen !== generation) return;
        requested = new Set();
        const message = errorMessage(error);
        set({ loading: false, error: message, announcement: message });
      }
    },

    ensurePage: (page) => {
      if (page < 0 || requested.has(page) || get().total === null) return;
      if (page * PAGE_SIZE >= (get().total ?? 0)) return;
      fetchPage(page, generation);
    },

    markMissing: (channelId) => set((s) => ({ missing: new Set(s.missing).add(channelId) })),

    setScroll: (scrollTop) => set({ scrollTop }),

    setFocusIndex: (focusIndex) => set({ focusIndex }),
  };
});

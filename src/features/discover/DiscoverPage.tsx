// `#/discover` (specs/004-discovery-experience contracts/ui.md "Discover"): search, counts, the
// virtual card grid, empty, loading and error states, and the update notice.
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Link, useLocation } from "react-router";
import { Compass, Search, SearchX } from "lucide-react";
import type { ChannelCard } from "../../lib/tauri";
import { DEFAULT_QUERY, PAGE_SIZE, useDiscoverStore } from "../../stores/discoverStore";
import { patchChannel, useScanStore } from "../../stores/scanStore";
import { useSourcesStore } from "../../stores/sourcesStore";
import { ChannelDetailPanel } from "../../components/ChannelDetailPanel";
import { ChannelGrid, focusCard } from "./ChannelGrid";
import { FilterBar } from "./FilterBar";
import { UpdateNotice } from "./UpdateNotice";

const plural = (n: number) => `${n.toLocaleString()} channel${n === 1 ? "" : "s"}`;
const linkButton = "text-text underline underline-offset-2 hover:text-accent";
const button =
  "rounded-md border border-border px-3 py-1.5 text-sm font-semibold text-text hover:bg-surface-2";

function Empty({
  icon: Icon,
  title,
  message,
  children,
}: {
  icon: typeof Compass;
  title: string;
  message?: string;
  children?: ReactNode;
}) {
  return (
    <section className="mx-auto mt-12 flex max-w-md flex-col items-center rounded-2xl border border-border bg-surface px-8 py-10 text-center">
      <Icon aria-hidden="true" className="mb-4 h-12 w-12 text-muted" />
      <h2 className="text-xl font-semibold text-text">{title}</h2>
      {message && <p className="mt-2 text-muted">{message}</p>}
      {children && <div className="mt-5 flex flex-wrap justify-center gap-3">{children}</div>}
    </section>
  );
}

function SkeletonGrid() {
  return (
    <div aria-busy="true" aria-label="Loading channels" className="mt-6 flex flex-wrap gap-4">
      {Array.from({ length: 8 }, (_, i) => (
        <span
          key={i}
          className="h-[248px] w-[176px] rounded-xl border border-border bg-surface motion-safe:animate-pulse"
        />
      ))}
    </div>
  );
}

export function DiscoverPage() {
  const query = useDiscoverStore((s) => s.query);
  const pages = useDiscoverStore((s) => s.pages);
  const total = useDiscoverStore((s) => s.total);
  const hidden = useDiscoverStore((s) => s.hiddenByHealth);
  const loading = useDiscoverStore((s) => s.loading);
  const error = useDiscoverStore((s) => s.error);
  const stale = useDiscoverStore((s) => s.stale);
  const missing = useDiscoverStore((s) => s.missing);
  const announcement = useDiscoverStore((s) => s.announcement);
  const version = useDiscoverStore((s) => s.version);
  const scrollTop = useDiscoverStore((s) => s.scrollTop);
  const focusIndex = useDiscoverStore((s) => s.focusIndex);
  const { init, setText, setQuery, reload, ensurePage, markMissing, setScroll, setFocusIndex } =
    useDiscoverStore.getState();
  const live = useScanStore((s) => s.live);
  const sources = useSourcesStore((s) => s.sources);
  const loadSources = useSourcesStore((s) => s.load);

  const searchRef = useRef<HTMLInputElement>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  const [openId, setOpenId] = useState<string | null>(null);

  useEffect(() => {
    init();
    if (!useSourcesStore.getState().sources) void loadSources();
  }, [init, loadSources]);

  // Ctrl+F focuses the search box while Discover is shown (and keeps WebView2's find bar shut).
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // Ctrl+F from another page opens Discover with this state (007 T037, AppShell).
  const { state: navState } = useLocation();
  useEffect(() => {
    if ((navState as { focusSearch?: boolean } | null)?.focusSearch) {
      searchRef.current?.focus();
      searchRef.current?.select();
    }
  }, [navState]);

  const cardAt = useCallback(
    (index: number): ChannelCard | undefined => {
      const card = pages.get(Math.floor(index / PAGE_SIZE))?.[index % PAGE_SIZE];
      return card && patchChannel(card, live);
    },
    [pages, live],
  );
  const isMissing = useCallback((id: string) => missing.has(id), [missing]);

  const text = query.text.trim();
  const filtered =
    query.countries.length + query.languages.length + query.genres.length + query.sources.length >
    0;
  const noSources = sources !== null && sources.every((s) => !s.enabled || s.channelCount === 0);

  let body: ReactNode = null;
  if (total === null) {
    body = error ? null : <SkeletonGrid />;
  } else if (total > 0) {
    body = (
      <div ref={gridRef} className="mt-4 flex min-h-0 flex-1 flex-col">
        <ChannelGrid
          key={version}
          label="Channels"
          total={total}
          pageSize={PAGE_SIZE}
          cardAt={cardAt}
          isMissing={isMissing}
          onNeedPage={ensurePage}
          onOpen={(card) => setOpenId(card.id)}
          initialScrollTop={scrollTop}
          focusIndex={focusIndex}
          onFocusIndex={setFocusIndex}
          onLeave={setScroll}
          dimmed={loading}
        />
      </div>
    );
  } else if (hidden > 0 && query.health !== "all") {
    body = (
      <Empty
        icon={SearchX}
        title={
          query.health === "playable"
            ? "No working channels match"
            : "No channels match this health filter"
        }
      >
        <button type="button" className={button} onClick={() => setQuery({ health: "all" })}>
          Show all {plural(hidden)}
        </button>
      </Empty>
    );
  } else if (!text && !filtered && (noSources || sources === null)) {
    body = (
      <Empty
        icon={Compass}
        title="No channels yet"
        message="Channels come from the sources you add."
      >
        <Link to="/settings" className={button}>
          Go to Settings → Sources
        </Link>
      </Empty>
    );
  } else {
    body = (
      <Empty
        icon={SearchX}
        title={text ? `No channels match "${text}"` : "No channels match these filters"}
      >
        {text && (
          <button type="button" className={button} onClick={() => setQuery({ text: "" })}>
            Clear search
          </button>
        )}
        <button
          type="button"
          className={button}
          onClick={() =>
            setQuery({
              text: "",
              countries: [],
              languages: [],
              genres: [],
              sources: [],
              health: DEFAULT_QUERY.health,
            })
          }
        >
          Clear all filters
        </button>
      </Empty>
    );
  }

  return (
    <div className="flex h-full flex-col px-10 py-8">
      <h1 className="font-display text-3xl font-bold tracking-tight">Discover</h1>

      <div className="relative mt-4 max-w-xl">
        <Search
          aria-hidden="true"
          className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-muted"
        />
        <input
          ref={searchRef}
          type="search"
          aria-label="Search channels"
          aria-keyshortcuts="Control+F"
          placeholder="Search channels, countries, languages…"
          maxLength={200}
          value={query.text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape" && query.text) {
              e.preventDefault();
              setQuery({ text: "" });
            }
          }}
          className="w-full rounded-lg border border-border bg-surface py-2 pl-9 pr-3 text-text placeholder:text-muted"
        />
      </div>

      <FilterBar />

      <p className="mt-3 min-h-6 text-sm text-muted">
        {total !== null && total > 0 && <span>{plural(total)}</span>}
        {total !== null && total > 0 && hidden > 0 && " · "}
        {total !== null && hidden > 0 && query.health !== "all" && total > 0 && (
          <button type="button" className={linkButton} onClick={() => setQuery({ health: "all" })}>
            {hidden.toLocaleString()} hidden by health filter
          </button>
        )}
      </p>

      {stale && <UpdateNotice onUpdate={() => void reload()} />}

      {error && (
        <div
          role="alert"
          className="mt-4 flex flex-wrap items-center gap-3 rounded-md border border-danger/50 bg-danger/10 px-4 py-3 text-danger"
        >
          <span>{error}</span>
          <button type="button" className={button} onClick={() => void reload()}>
            Try again
          </button>
        </div>
      )}

      <p role="status" aria-live="polite" className="sr-only">
        {announcement}
      </p>

      {body}

      <ChannelDetailPanel
        channelId={openId}
        onClose={() => setOpenId(null)}
        onMissing={markMissing}
        onReturnFocus={() => {
          focusCard(gridRef.current, useDiscoverStore.getState().focusIndex);
        }}
      />
    </div>
  );
}

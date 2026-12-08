// `#/` — Home (specs/008-home-screen contracts/ui.md). The hero, then the rows, from one
// `get_home` read (research.md R1). Rows change only when Home loads again (R8).
import { useEffect, useRef, useState } from "react";
import { Info, Tv } from "lucide-react";
import { ChannelDetailPanel } from "../../components/ChannelDetailPanel";
import type { HomeRow as Row, RecentEntry } from "../../lib/tauri";
import { RecentEntryContent } from "../recent/RecentPage";
import { usePlayerStore } from "../player/playerStore";
import { HomeHero } from "./HomeHero";
import { HomeRow, type RowItemProps } from "./HomeRow";
import { useHomeStore } from "./homeStore";

const wideItem =
  "flex h-full w-full items-center gap-3 rounded-xl border border-border bg-surface px-4 py-3 text-left hover:bg-surface-2";

function RecentItem({
  entry,
  item,
  onOpen,
}: {
  entry: RecentEntry;
  item: RowItemProps;
  onOpen: (channelId: string, opener: HTMLElement) => void;
}) {
  const channelId = entry.channelId;
  return (
    <button
      type="button"
      tabIndex={item.tabbable ? 0 : -1}
      onFocus={item.onFocus}
      // Unavailable entries stay in the row and in its keyboard order, but open nothing
      // (as on Recently Played, FR-021 of 005).
      aria-disabled={channelId ? undefined : true}
      data-unavailable={channelId ? undefined : "true"}
      onClick={(e) => channelId && onOpen(channelId, e.currentTarget)}
      className={wideItem}
    >
      <RecentEntryContent entry={entry} />
    </button>
  );
}

/** Placeholder for the states US4 (T015) replaces. */
function Welcome() {
  return (
    <>
      <section
        aria-labelledby="home-hero-title"
        className="relative overflow-hidden rounded-2xl border border-border bg-gradient-to-br from-surface-2 via-surface to-bg px-10 py-16"
      >
        <Tv aria-hidden="true" className="mb-6 h-12 w-12 text-accent" />
        <h2
          id="home-hero-title"
          className="font-display max-w-2xl text-4xl font-bold tracking-tight lg:text-5xl"
        >
          Welcome to StreamShelf
        </h2>
        <p className="mt-4 max-w-xl text-lg text-muted">
          Free live TV from public catalogs — checked, organized, and ready to play.
        </p>
      </section>
      <p className="mt-6 flex items-center gap-2 text-sm text-muted">
        <Info aria-hidden="true" className="h-4 w-4" />
        <span>No channel sources loaded yet</span>
        <span aria-hidden="true">·</span>
        <span>Channel discovery arrives in a future update.</span>
      </p>
    </>
  );
}

export function HomePage() {
  const view = useHomeStore((s) => s.view);
  const load = useHomeStore((s) => s.load);
  const [openId, setOpenId] = useState<string | null>(null);
  const opener = useRef<HTMLElement | null>(null);

  useEffect(() => {
    void load();
  }, [load]);

  // A play anywhere, or Clear history, changes Recently Played and Continue watching.
  const historyVersion = usePlayerStore((s) => s.historyVersion);
  const firstVersion = useRef(historyVersion);
  useEffect(() => {
    if (historyVersion !== firstVersion.current) void load();
  }, [historyVersion, load]);

  function openDetails(channelId: string, from: HTMLElement) {
    opener.current = from;
    setOpenId(channelId);
  }

  function renderRow(row: Row) {
    switch (row.kind) {
      case "recently_played":
        return (
          <HomeRow
            key={row.kind}
            title="Recently Played"
            seeAll={{ to: "/recent" }}
            items={row.items}
            itemKey={(e) => e.id}
            variant="wide"
            renderItem={(entry, item) => (
              <RecentItem entry={entry} item={item} onOpen={openDetails} />
            )}
          />
        );
      default:
        return null;
    }
  }

  const ready = view?.state === "ready";
  const hero = ready && view.hero && view.hero.kind !== "none" ? view.hero : null;

  return (
    <div className="px-10 py-8">
      <h1 className="sr-only">Home</h1>
      {!ready && <Welcome />}
      {hero && <HomeHero hero={hero} onDetails={openDetails} />}
      {view?.rows.map(renderRow)}
      <ChannelDetailPanel
        channelId={openId}
        onClose={() => setOpenId(null)}
        onReturnFocus={() => {
          if (opener.current?.isConnected) opener.current.focus();
        }}
        onMissing={() => void load()}
      />
    </div>
  );
}

// `#/` — Home (specs/008-home-screen contracts/ui.md). The hero, then the rows, from one
// `get_home` read (research.md R1). Rows change only when Home loads again (R8).
import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { ListVideo, PowerOff, Search, Tv } from "lucide-react";
import { ChannelDetailPanel } from "../../components/ChannelDetailPanel";
import { GENRE_LABEL } from "../../lib/genres";
import type {
  ChannelCard as Card,
  HomeRow as Row,
  LibrarySummary,
  PlaylistSummary,
  RecentEntry,
} from "../../lib/tauri";
import type { FocusSectionState } from "../../lib/useFocusSection";
import { useDiscoverStore } from "../../stores/discoverStore";
import { patchChannel, useScanStore } from "../../stores/scanStore";
import { ChannelCard } from "../discover/ChannelCard";
import { RecentEntryContent } from "../recent/RecentPage";
import { usePlayerStore } from "../player/playerStore";
import { HomeHero } from "./HomeHero";
import { HomeRow, type RowItemProps } from "./HomeRow";
import { HomeStatus } from "./HomeStatus";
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

const panel =
  "relative overflow-hidden rounded-2xl border border-border bg-gradient-to-br from-surface-2 via-surface to-bg px-10 py-12 forced-colors:bg-none";
const primaryLink =
  "inline-flex items-center gap-2 rounded-md bg-accent-button px-4 py-2 text-sm font-semibold text-on-accent hover:bg-accent-button-hover";
const textLink = "text-sm text-text underline underline-offset-2 hover:text-accent";

const SOURCES: FocusSectionState = { focusSection: "settings-sources" };
const GETTING_STARTED: FocusSectionState = { focusSection: "help-getting-started-title" };

/** No source at all (contracts/ui.md "States" `no_sources`). */
function Welcome() {
  return (
    <section aria-labelledby="home-welcome-title" className={panel}>
      <Tv aria-hidden="true" className="mb-6 h-12 w-12 text-accent" />
      <h2
        id="home-welcome-title"
        className="font-display max-w-2xl text-4xl font-bold tracking-tight lg:text-5xl"
      >
        Welcome to StreamShelf
      </h2>
      <p className="mt-4 max-w-xl text-lg text-muted">
        StreamShelf comes with no channels. Add playlists of free channels you&apos;re allowed to
        watch, from a file or a web address.
      </p>
      <div className="mt-8 flex flex-wrap items-center gap-6">
        <Link to="/settings" state={SOURCES} className={primaryLink}>
          Add a source
        </Link>
        <Link to="/help" state={GETTING_STARTED} className={textLink}>
          How it works
        </Link>
      </div>
    </section>
  );
}

/** Sources exist, none turned on (`all_off`). */
function AllOff() {
  return (
    <section aria-labelledby="home-all-off-title" className={panel}>
      <PowerOff aria-hidden="true" className="mb-4 h-10 w-10 text-muted" />
      <h2 id="home-all-off-title" className="text-xl font-semibold">
        All your sources are turned off, so no channels are shown.
      </h2>
      <Link to="/settings" state={SOURCES} className={`${primaryLink} mt-6`}>
        Manage sources
      </Link>
    </section>
  );
}

/** Ready, but nothing to resume and no Working channel (hero `none`). */
function NothingToFeature({ library }: { library: LibrarySummary }) {
  const showSorted = useDiscoverStore((s) => s.showSorted);
  return (
    <section aria-labelledby="home-none-title" className={panel}>
      <Search aria-hidden="true" className="mb-4 h-10 w-10 text-muted" />
      <h2 id="home-none-title" className="text-xl font-semibold">
        {library.checked > 0
          ? "No channel worked at the last check."
          : "Your channels haven't been checked yet."}
      </h2>
      <Link
        to="/discover"
        onClick={() => showSorted("name", "all")}
        className={`${primaryLink} mt-6`}
      >
        Browse all channels
      </Link>
    </section>
  );
}

/** A Discover card in a Home row, with the newest live health (research.md R8). */
function CardItem({
  card,
  item,
  onOpen,
}: {
  card: Card;
  item: RowItemProps;
  onOpen: (channelId: string, opener: HTMLElement) => void;
}) {
  const live = useScanStore((s) => s.live);
  return (
    <ChannelCard
      card={patchChannel(card, live)}
      index={item.index}
      missing={false}
      tabbable={item.tabbable}
      onFocus={item.onFocus}
      onOpen={() => {
        const button = document.activeElement;
        onOpen(card.id, button instanceof HTMLElement ? button : document.body);
      }}
    />
  );
}

/** One playlist in the My Playlists row: its name and number of channels. */
function PlaylistItem({ playlist, item }: { playlist: PlaylistSummary; item: RowItemProps }) {
  const count = playlist.entryCount;
  return (
    <Link
      to={`/playlists/${playlist.id}`}
      tabIndex={item.tabbable ? 0 : -1}
      onFocus={item.onFocus}
      className={wideItem}
    >
      <ListVideo aria-hidden="true" className="h-8 w-8 shrink-0 text-muted" />
      <span className="min-w-0 flex-1">
        <span dir="auto" className="block truncate font-semibold text-text">
          {playlist.name}
        </span>
        <span className="mt-1 block text-sm text-muted">
          {count.toLocaleString()} {count === 1 ? "channel" : "channels"}
        </span>
      </span>
    </Link>
  );
}

export function HomePage() {
  const view = useHomeStore((s) => s.view);
  const load = useHomeStore((s) => s.load);
  const showOnly = useDiscoverStore((s) => s.showOnly);
  const showSorted = useDiscoverStore((s) => s.showSorted);
  const [openId, setOpenId] = useState<string | null>(null);
  const opener = useRef<HTMLElement | null>(null);

  // Said once when Home reloads while open (FR-020); never per health update.
  const [announcement, setAnnouncement] = useState("");

  useEffect(() => {
    void load();
  }, [load]);

  // Sources and playlists change on other pages, and Home loads each time it is shown. While
  // it is open, two things change it (research.md R8): a play, which changes Recently Played
  // and Continue watching, and the end of a check, which can change every row.
  const historyVersion = usePlayerStore((s) => s.historyVersion);
  const seenVersion = useRef(historyVersion);
  const scanState = useScanStore((s) => s.status?.state);
  const seenScan = useRef(scanState);
  useEffect(() => {
    const played = historyVersion !== seenVersion.current;
    const checkEnded =
      (seenScan.current === "running" || seenScan.current === "stopping") && scanState === "idle";
    seenVersion.current = historyVersion;
    seenScan.current = scanState;
    if (!played && !checkEnded) return;
    void load().then(() => setAnnouncement("Home updated."));
  }, [historyVersion, scanState, load]);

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
      case "playlists":
        return (
          <HomeRow
            key={row.kind}
            title="My Playlists"
            seeAll={{ to: "/playlists" }}
            items={row.items}
            itemKey={(p) => p.id}
            variant="wide"
            renderItem={(playlist, item) => <PlaylistItem playlist={playlist} item={item} />}
          />
        );
      case "genre": {
        const title = GENRE_LABEL[row.genre];
        return (
          <HomeRow
            key={`genre-${row.genre}`}
            title={title}
            seeAll={{ to: "/discover", onClick: () => showOnly("genre", row.genre) }}
            items={row.items}
            itemKey={(c) => c.id}
            renderItem={(c, item) => <CardItem card={c} item={item} onOpen={openDetails} />}
          />
        );
      }
      case "recently_added":
        return (
          <HomeRow
            key={row.kind}
            title="Recently added"
            seeAll={{ to: "/discover", onClick: () => showSorted("recently_added") }}
            items={row.items}
            itemKey={(c) => c.id}
            renderItem={(c, item) => <CardItem card={c} item={item} onOpen={openDetails} />}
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
      {view?.state === "no_sources" && <Welcome />}
      {view?.state === "all_off" && <AllOff />}
      {ready && view.hero?.kind === "none" && <NothingToFeature library={view.library} />}
      {hero && <HomeHero hero={hero} onDetails={openDetails} />}
      {ready && (
        <HomeStatus library={view.library} showNothingWorked={view.hero?.kind !== "none"} />
      )}
      {view?.rows.map(renderRow)}
      <p role="status" aria-live="polite" className="sr-only">
        {announcement}
      </p>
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

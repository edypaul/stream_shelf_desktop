// One playlist (specs/006-playlists-portability contracts/ui.md "Playlist page"): its entries in
// saved order, in a virtual list paged at 200, with Play, Remove (with Undo) and the details.
import { useCallback, useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { useVirtualizer } from "@tanstack/react-virtual";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import {
  AlertTriangle,
  ArrowLeft,
  CloudOff,
  Download,
  GripVertical,
  ListVideo,
  MoreHorizontal,
  Pencil,
  Play,
} from "lucide-react";
import { ChannelDetailPanel } from "../../components/ChannelDetailPanel";
import { ChannelLogo } from "../../components/ChannelLogo";
import { EmptyState } from "../../components/EmptyState";
import { CheckedAgo, HealthChip } from "../../components/HealthChip";
import { menuContent, menuItem, menuSeparator } from "../../components/menuStyles";
import { showToast } from "../../components/toastStore";
import {
  deletePlaylist,
  errorMessage,
  getPlaylist,
  isAppError,
  listPlaylistEntries,
  movePlaylistEntry,
  removeFromPlaylist,
  undoRemoveFromPlaylist,
  updatePlaylist,
  type PlaylistEntry,
  type PlaylistSummary,
} from "../../lib/tauri";
import { absoluteTime, relativeTime } from "../../lib/time";
import { useScanStore } from "../../stores/scanStore";
import { usePlayerStore } from "../player/playerStore";
import { buttonSecondary, pill } from "../settings/sources/styles";
import { DeletePlaylistDialog, PlaylistNameDialog } from "./PlaylistDialogs";
import { channelCount } from "./PlaylistsPage";
import { SavedEntryPanel } from "./SavedEntryPanel";
import { exportToFile, exportToM3u } from "./exportPlaylists";
import { usePointerReorder } from "./usePointerReorder";
import { liveCannotPlay } from "../../lib/health";

/** Entries per request (contracts/commands.md `list_playlist_entries`, at most 200). */
export const ENTRY_PAGE_SIZE = 200;
const ROW_HEIGHT = 72;

const iconButton = "rounded-md p-2 text-muted hover:bg-border hover:text-text";

function EntryStatus({ entry }: { entry: PlaylistEntry }) {
  const live = useScanStore((s) => s.live);
  if (entry.channelId === null) {
    return (
      <>
        <span className={`${pill} gap-1 border-muted text-muted`}>
          <CloudOff aria-hidden="true" className="h-3 w-3" />
          Not in your sources
        </span>
        {entry.sourceName && <span dir="auto">Saved from {entry.sourceName}</span>}
      </>
    );
  }
  const update = live.get(entry.channelId);
  const health = update?.health ?? entry.healthStatus;
  const checkedAt = update?.lastCheckedAt ?? entry.lastCheckedAt;
  const cannotPlay = liveCannotPlay(update, entry.cannotPlay);
  return (
    <>
      {health && <HealthChip status={health} cannotPlay={cannotPlay} />}
      {checkedAt && <CheckedAgo at={checkedAt} />}
      {health === "unavailable" && (
        <span className="inline-flex items-center gap-1 text-text">
          <AlertTriangle aria-hidden="true" className="h-3.5 w-3.5" />
          Not working — this channel failed its last check
        </span>
      )}
    </>
  );
}

/** Move rows `from` → `to` in the loaded pages; `null` when a row in between is not loaded. */
function reorderPages(
  pages: Map<number, PlaylistEntry[]>,
  count: number,
  from: number,
  to: number,
): Map<number, PlaylistEntry[]> | null {
  const at = (i: number) => pages.get(Math.floor(i / ENTRY_PAGE_SIZE))?.[i % ENTRY_PAGE_SIZE];
  const low = Math.min(from, to);
  const high = Math.max(from, to);
  const span: PlaylistEntry[] = [];
  for (let i = low; i <= high; i++) {
    const row = at(i);
    if (!row || i >= count) return null;
    span.push(row);
  }
  const [moved] = span.splice(from - low, 1);
  span.splice(to - low, 0, moved);
  const next = new Map(pages);
  span.forEach((row, k) => {
    const i = low + k;
    const page = Math.floor(i / ENTRY_PAGE_SIZE);
    const rows = [...(next.get(page) ?? [])];
    rows[i % ENTRY_PAGE_SIZE] = { ...row, position: i };
    next.set(page, rows);
  });
  return next;
}

type Moves = { up: number; down: number; top: number; bottom: number };

function EntryMenu({
  entry,
  moves,
  onMove,
  onRemove,
}: {
  entry: PlaylistEntry;
  moves: Moves;
  onMove: (target: number) => void;
  onRemove: () => void;
}) {
  return (
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger aria-label={`More actions for ${entry.name}`} className={iconButton}>
        <MoreHorizontal aria-hidden="true" className="h-5 w-5" />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content align="end" sideOffset={4} className={menuContent}>
          <DropdownMenu.Item className={menuItem} onSelect={() => onMove(moves.up)}>
            Move up
          </DropdownMenu.Item>
          <DropdownMenu.Item className={menuItem} onSelect={() => onMove(moves.down)}>
            Move down
          </DropdownMenu.Item>
          <DropdownMenu.Item className={menuItem} onSelect={() => onMove(moves.top)}>
            Move to top
          </DropdownMenu.Item>
          <DropdownMenu.Item className={menuItem} onSelect={() => onMove(moves.bottom)}>
            Move to bottom
          </DropdownMenu.Item>
          <DropdownMenu.Separator className={menuSeparator} />
          <DropdownMenu.Item className={menuItem} onSelect={onRemove}>
            Remove from playlist
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

/** `#/playlists/:id` — one playlist. */
export function PlaylistPage() {
  const { id = "" } = useParams();
  const navigate = useNavigate();
  const [playlist, setPlaylist] = useState<PlaylistSummary | null>(null);
  const [total, setTotal] = useState<number | null>(null);
  const [pages, setPages] = useState<Map<number, PlaylistEntry[]>>(new Map());
  const [notFound, setNotFound] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
  /** An entry no turned-on source lists, shown in the saved-details panel. */
  const [savedEntry, setSavedEntry] = useState<PlaylistEntry | null>(null);
  const [renaming, setRenaming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const requested = useRef(new Set<number>());
  /** Bumped by reloads, so answers for an older list are dropped. */
  const generation = useRef(0);
  /** The newest generation whose entries have arrived. */
  const [loadedGeneration, setLoadedGeneration] = useState(0);
  /** A row to focus once the reload `generation` has arrived and the row is rendered (after
   *  a remove or an Undo). */
  const focusAfter = useRef<{ index: number; generation: number } | null>(null);
  const opener = useRef<HTMLElement | null>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const renameButton = useRef<HTMLButtonElement>(null);
  const moreButton = useRef<HTMLButtonElement>(null);
  /** Reorder messages (contracts/ui.md "Reordering"); `n` makes a repeated message new. */
  const [announcement, setAnnouncement] = useState({ text: "", n: 0 });
  const announce = (text: string) => setAnnouncement((a) => ({ text, n: a.n + 1 }));
  const hintId = useId();

  const failed = useCallback((e: unknown) => {
    if (isAppError(e) && e.code === "not_found") setNotFound(true);
    else setError(errorMessage(e));
  }, []);

  const fetchPage = useCallback(
    (page: number) => {
      if (requested.current.has(page)) return;
      requested.current.add(page);
      const mine = generation.current;
      listPlaylistEntries(id, page * ENTRY_PAGE_SIZE, ENTRY_PAGE_SIZE).then(
        (result) => {
          if (mine !== generation.current) return;
          setTotal(result.total);
          setPages((prev) => new Map(prev).set(page, result.items));
          setLoadedGeneration(mine);
        },
        (e: unknown) => {
          requested.current.delete(page);
          if (mine === generation.current) failed(e);
        },
      );
    },
    [id, failed],
  );

  /** Read the header and the loaded pages again; rows stay shown until replaced. Returns the
   *  new generation. */
  const reload = useCallback(() => {
    const mine = ++generation.current;
    const loaded = [...requested.current];
    requested.current = new Set();
    getPlaylist(id).then((p) => {
      setPlaylist(p);
      setNotFound(false);
    }, failed);
    for (const page of loaded.length > 0 ? loaded : [0]) fetchPage(page);
    return mine;
  }, [id, failed, fetchPage]);

  // Start over when the route points at another playlist.
  useEffect(() => {
    generation.current++;
    requested.current = new Set();
    setPages(new Map());
    setTotal(null);
    setPlaylist(null);
    setNotFound(false);
    setError(null);
    reload();
  }, [reload]);

  useEffect(() => {
    window.addEventListener("focus", reload);
    return () => window.removeEventListener("focus", reload);
  }, [reload]);

  const count = total ?? 0;
  const virtualizer = useVirtualizer({
    count,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
  });
  const items = virtualizer.getVirtualItems();

  // Load whichever pages the visible rows need.
  const first = items[0]?.index;
  const last = items[items.length - 1]?.index;
  useEffect(() => {
    if (first === undefined || last === undefined) return;
    for (
      let p = Math.floor(first / ENTRY_PAGE_SIZE);
      p <= Math.floor(last / ENTRY_PAGE_SIZE);
      p++
    ) {
      fetchPage(p);
    }
  }, [first, last, fetchPage]);

  const entryAt = (index: number) =>
    pages.get(Math.floor(index / ENTRY_PAGE_SIZE))?.[index % ENTRY_PAGE_SIZE];

  // Move focus to a pending row once it is rendered with its new contents.
  useEffect(() => {
    const pending = focusAfter.current;
    if (!pending || loadedGeneration < pending.generation) return;
    if (count === 0) {
      focusAfter.current = null;
      return;
    }
    const index = Math.min(pending.index, count - 1);
    const row = scrollRef.current?.querySelector<HTMLElement>(`[data-row="${index}"]`);
    if (row) {
      focusAfter.current = null;
      row.focus();
    } else {
      virtualizer.scrollToIndex(index);
    }
  });

  async function remove(entry: PlaylistEntry, index: number) {
    const name = playlist?.name ?? "";
    try {
      const updated = await removeFromPlaylist(id, entry.entryId);
      setPlaylist(updated);
      focusAfter.current = { index, generation: reload() };
      showToast({
        message: `Removed ${entry.name} from ${name}`,
        action: {
          label: "Undo",
          run: () => {
            undoRemoveFromPlaylist(id, entry.entryId).then(
              (p) => {
                setPlaylist(p);
                focusAfter.current = { index: entry.position, generation: reload() };
              },
              (e: unknown) => showToast({ message: errorMessage(e), tone: "error" }),
            );
          },
        },
      });
    } catch (e: unknown) {
      failed(e);
    }
  }

  /** Play an entry: its channel when connected, else its saved address (research.md R12). */
  function play(entry: PlaylistEntry, from: HTMLElement) {
    void usePlayerStore.getState().play(
      {
        id: entry.channelId ?? entry.entryId,
        name: entry.name,
        entry: { playlistId: id, entryId: entry.entryId },
      },
      from,
    );
  }

  /** Move the row at `from` towards `target` (clamped), keeping focus on it (research.md R6).
   *  The list changes at once and goes back if saving fails. */
  async function move(entry: PlaylistEntry, from: number, target: number) {
    const to = Math.max(0, Math.min(count - 1, target));
    if (to === from) {
      announce(target <= from ? "Already at the top" : "Already at the bottom");
      return;
    }
    const before = pages;
    const optimistic = reorderPages(pages, count, from, to);
    if (optimistic) {
      setPages(optimistic);
      focusAfter.current = { index: to, generation: 0 };
    }
    try {
      const result = await movePlaylistEntry(id, entry.entryId, to);
      announce(`Moved to ${result.position + 1} of ${result.total}`);
      getPlaylist(id).then(setPlaylist, failed);
      if (!optimistic) focusAfter.current = { index: result.position, generation: reload() };
    } catch (e: unknown) {
      if (optimistic) setPages(before);
      focusAfter.current = { index: from, generation: 0 };
      showToast({ message: errorMessage(e), tone: "error" });
      if (isAppError(e) && e.code === "not_found") reload();
    }
  }

  const movesFor = (index: number): Moves => ({
    up: index - 1,
    down: index + 1,
    top: 0,
    bottom: count - 1,
  });

  function onRowKeyDown(e: KeyboardEvent<HTMLDivElement>, entry: PlaylistEntry, index: number) {
    if (!e.altKey || e.ctrlKey || e.metaKey) return;
    const moves = movesFor(index);
    const target = {
      ArrowUp: moves.up,
      ArrowDown: moves.down,
      Home: moves.top,
      End: moves.bottom,
    }[e.key];
    if (target === undefined) return;
    e.preventDefault();
    void move(entry, index, target);
  }

  const { drag, handleProps } = usePointerReorder({
    scrollRef,
    rowHeight: ROW_HEIGHT,
    count,
    onDrop: (from, to) => {
      const entry = entryAt(from);
      if (entry) void move(entry, from, to);
    },
  });

  async function confirmDelete() {
    try {
      await deletePlaylist(id);
      void navigate("/playlists");
    } catch (e: unknown) {
      failed(e);
    }
  }

  if (notFound) {
    return (
      <div className="max-w-3xl px-10 py-8">
        <h1 className="font-display text-3xl font-bold tracking-tight">
          This playlist no longer exists.
        </h1>
        <Link
          to="/playlists"
          className="mt-6 inline-flex items-center gap-2 text-text underline underline-offset-2"
        >
          <ArrowLeft aria-hidden="true" className="h-4 w-4" />
          Back to My Playlists
        </Link>
      </div>
    );
  }

  const name = playlist?.name ?? "…";

  return (
    <div className="flex h-full max-w-4xl flex-col px-10 py-8">
      <Link
        to="/playlists"
        className="inline-flex w-fit items-center gap-2 text-sm text-muted hover:text-text"
      >
        <ArrowLeft aria-hidden="true" className="h-4 w-4" />
        My Playlists
      </Link>
      <div className="mt-3 flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0">
          <h1 dir="auto" className="break-words font-display text-3xl font-bold tracking-tight">
            {name}
          </h1>
          {playlist?.description && (
            <p dir="auto" className="mt-2 whitespace-pre-line text-text">
              {playlist.description}
            </p>
          )}
          {playlist && (
            <p className="mt-1 text-muted">
              {channelCount(playlist.entryCount)} ·{" "}
              <time dateTime={playlist.updatedAt} title={absoluteTime(playlist.updatedAt)}>
                Updated {relativeTime(playlist.updatedAt)}
              </time>
            </p>
          )}
        </div>
        {playlist && (
          <div className="flex gap-2">
            <button
              ref={renameButton}
              type="button"
              className={buttonSecondary}
              onClick={() => setRenaming(true)}
            >
              <Pencil aria-hidden="true" className="h-4 w-4" />
              Rename
            </button>
            <button
              type="button"
              className={buttonSecondary}
              onClick={() => void exportToFile([playlist.id])}
            >
              <Download aria-hidden="true" className="h-4 w-4" />
              Export…
            </button>
            <DropdownMenu.Root modal={false}>
              <DropdownMenu.Trigger ref={moreButton} className={buttonSecondary}>
                <MoreHorizontal aria-hidden="true" className="h-4 w-4" />
                More
              </DropdownMenu.Trigger>
              <DropdownMenu.Portal>
                <DropdownMenu.Content align="end" sideOffset={4} className={menuContent}>
                  <DropdownMenu.Item
                    className={menuItem}
                    onSelect={() => void exportToM3u(playlist.id)}
                  >
                    Export as M3U…
                  </DropdownMenu.Item>
                  <DropdownMenu.Separator className={menuSeparator} />
                  <DropdownMenu.Item className={menuItem} onSelect={() => setDeleting(true)}>
                    Delete…
                  </DropdownMenu.Item>
                </DropdownMenu.Content>
              </DropdownMenu.Portal>
            </DropdownMenu.Root>
          </div>
        )}
      </div>

      {error && (
        <p
          role="alert"
          className="mt-4 rounded-md border border-danger/50 bg-danger/10 px-4 py-3 text-danger"
        >
          {error}
        </p>
      )}

      {total === 0 && (
        <EmptyState
          icon={ListVideo}
          title="This playlist is empty"
          message="Open a channel's details and choose Add to playlist."
        >
          <Link to="/discover" className="text-text underline underline-offset-2">
            Go to Discover
          </Link>
        </EmptyState>
      )}

      <p aria-live="polite" data-testid="reorder-status" className="sr-only">
        <span key={announcement.n}>{announcement.text}</span>
      </p>
      <p id={hintId} className="hidden">
        Press Alt with Up, Down, Home or End to move a channel.
      </p>

      {count > 0 && (
        <div
          ref={scrollRef}
          className="mt-6 min-h-64 flex-1 overflow-y-auto rounded-xl border border-border bg-surface"
          data-testid="entry-scroll"
        >
          <div
            role="list"
            aria-label={`${name} channels`}
            className="relative w-full"
            style={{ height: virtualizer.getTotalSize() }}
          >
            {drag && (
              <div
                aria-hidden="true"
                data-testid="drop-line"
                className="pointer-events-none absolute left-0 right-0 z-10 h-0.5 bg-accent forced-colors:bg-[Highlight]"
                style={{ top: Math.max(0, drag.gap * ROW_HEIGHT - 1) }}
              />
            )}
            {items.map((item) => {
              const entry = entryAt(item.index);
              const dragged = drag?.from === item.index;
              return (
                // Alt+arrow keys bubble up from any control of the row (research.md R6).
                // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions
                <div
                  key={item.key}
                  role="listitem"
                  onKeyDown={entry ? (e) => onRowKeyDown(e, entry, item.index) : undefined}
                  className={`absolute left-0 top-0 flex w-full items-center gap-1 border-b border-border pr-2 hover:bg-surface-2 motion-safe:transition-colors ${
                    dragged ? "bg-surface-2 outline outline-1 -outline-offset-1 outline-accent" : ""
                  }`}
                  style={{ height: item.size, transform: `translateY(${item.start}px)` }}
                >
                  {entry ? (
                    <>
                      <button
                        type="button"
                        aria-label={`Reorder ${entry.name}`}
                        aria-describedby={hintId}
                        className={`${iconButton} ml-1 cursor-grab touch-none`}
                        {...handleProps(item.index)}
                      >
                        <GripVertical aria-hidden="true" className="h-5 w-5" />
                      </button>
                      <button
                        type="button"
                        data-row={item.index}
                        onClick={(e) => {
                          opener.current = e.currentTarget;
                          if (entry.channelId === null) setSavedEntry(entry);
                          else setOpenId(entry.channelId);
                        }}
                        className="flex h-full min-w-0 flex-1 items-center gap-3 pr-4 text-left focus-visible:-outline-offset-2"
                      >
                        <span
                          aria-hidden="true"
                          className="w-8 shrink-0 text-right text-sm text-muted"
                        >
                          {item.index + 1}
                        </span>
                        <ChannelLogo
                          name={entry.name}
                          channelId={entry.channelId ?? undefined}
                          hasLogo={entry.channelId !== null && entry.hasLogo}
                          className="h-10 w-10 shrink-0 text-sm"
                        />
                        <span className="min-w-0 flex-1">
                          <span dir="auto" className="block truncate font-semibold text-text">
                            {entry.name}
                          </span>
                          <span className="mt-1 flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-sm text-muted">
                            {entry.countryName && <span>{entry.countryName}</span>}
                            {entry.channelId !== null && entry.sourceName && (
                              <span dir="auto">{entry.sourceName}</span>
                            )}
                            <EntryStatus entry={entry} />
                          </span>
                        </span>
                      </button>
                      <button
                        type="button"
                        aria-label={`Play ${entry.name}`}
                        className={iconButton}
                        onClick={(e) => play(entry, e.currentTarget)}
                      >
                        <Play aria-hidden="true" className="h-5 w-5" />
                      </button>
                      <EntryMenu
                        entry={entry}
                        moves={movesFor(item.index)}
                        onMove={(target) => void move(entry, item.index, target)}
                        onRemove={() => void remove(entry, item.index)}
                      />
                    </>
                  ) : (
                    <div className="h-full flex-1" aria-hidden="true" />
                  )}
                </div>
              );
            })}
          </div>
        </div>
      )}

      <ChannelDetailPanel
        channelId={openId}
        onClose={() => setOpenId(null)}
        onReturnFocus={() => {
          if (opener.current?.isConnected) opener.current.focus();
        }}
        onMissing={() => reload()}
      />
      <SavedEntryPanel
        entry={savedEntry}
        onClose={() => setSavedEntry(null)}
        onReturnFocus={() => {
          if (opener.current?.isConnected) opener.current.focus();
        }}
        onPlay={play}
        onRemove={(entry) => {
          setSavedEntry(null);
          void remove(entry, entry.position);
        }}
      />
      <PlaylistNameDialog
        open={renaming}
        variant="rename"
        initialName={playlist?.name ?? ""}
        initialDescription={playlist?.description ?? ""}
        onOpenChange={setRenaming}
        onReturnFocus={() => renameButton.current?.focus()}
        onSubmit={async ({ name: next, description }) => {
          setPlaylist(await updatePlaylist(id, { name: next, description }));
        }}
      />
      <DeletePlaylistDialog
        open={deleting}
        name={playlist?.name ?? ""}
        onOpenChange={setDeleting}
        onReturnFocus={() => moreButton.current?.focus()}
        onConfirm={() => void confirmDelete()}
      />
    </div>
  );
}

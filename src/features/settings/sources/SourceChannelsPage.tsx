import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Link, useParams } from "react-router";
import * as Dialog from "@radix-ui/react-dialog";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowLeft, X } from "lucide-react";
import {
  errorMessage,
  getChannel,
  isAppError,
  listSourceChannels,
  type ChannelDetail,
  type ChannelSummary,
  type Genre,
} from "../../../lib/tauri";
import { useSourcesStore } from "../../../stores/sourcesStore";
import { pill } from "./styles";

/** Rows fetched per request (contracts/commands.md `list_source_channels`, max 200). */
export const PAGE_SIZE = 200;
const ROW_HEIGHT = 64;

const GENRE_LABEL: Record<Genre, string> = {
  news: "News",
  sports: "Sports",
  movies: "Movies",
  entertainment: "Entertainment",
  kids: "Kids",
  music: "Music",
  documentary: "Documentary",
  general: "General",
  other: "Other",
};

const formatDate = (iso: string) => new Date(iso).toLocaleString();

/** Neutral health chip: Phase 2 never checks channels, so nothing suggests playability. */
function HealthChip() {
  return <span className={`${pill} border-border text-muted`}>Not checked yet</span>;
}

function ChannelRowContent({ channel }: { channel: ChannelSummary }) {
  const facts = [
    channel.countryName,
    channel.languages.map((l) => l.name).join(", "),
    channel.genres.map((g) => GENRE_LABEL[g]).join(", "),
  ].filter(Boolean);
  return (
    <>
      <span className="flex min-w-0 items-center gap-2">
        <span className="truncate font-semibold text-text">{channel.name}</span>
        {channel.quality && (
          <span className={`${pill} border-text/60 text-text`}>{channel.quality}</span>
        )}
        {channel.notes.map((note) => (
          <span key={note} className={`${pill} border-muted text-muted`}>
            {note}
          </span>
        ))}
      </span>
      <span className="mt-1 flex min-w-0 items-center gap-2 text-sm text-muted">
        <span className="truncate">{facts.join(" · ")}</span>
        <HealthChip />
      </span>
    </>
  );
}

function SkeletonRow() {
  return (
    <span className="block w-full" aria-hidden="true">
      <span className="block h-4 w-1/3 rounded bg-surface-2 motion-safe:animate-pulse" />
      <span className="mt-2 block h-3 w-1/2 rounded bg-surface-2 motion-safe:animate-pulse" />
    </span>
  );
}

function DetailPanel({
  channelId,
  onClose,
  onReturnFocus,
}: {
  channelId: string | null;
  onClose: () => void;
  /** The panel has no Trigger, so the page puts focus back on the row. */
  onReturnFocus: () => void;
}) {
  const [detail, setDetail] = useState<ChannelDetail | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!channelId) return;
    let live = true;
    setDetail(null);
    setError(null);
    getChannel(channelId).then(
      (d) => live && setDetail(d),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => {
      live = false;
    };
  }, [channelId]);

  const rows: [string, string][] = detail
    ? [
        ["Original name", detail.originalName],
        ["Group", detail.groupTitle ?? "—"],
        ["EPG ID", detail.epgId ?? "—"],
        ["Stream host", detail.streamHost],
        ["Source", detail.sourceName],
        ["First seen", formatDate(detail.createdAt)],
        ["Last updated", formatDate(detail.updatedAt)],
      ]
    : [];

  return (
    <Dialog.Root open={channelId !== null} onOpenChange={(open) => !open && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-black/60" />
        <Dialog.Content
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            onReturnFocus();
          }}
          className="fixed inset-y-0 right-0 w-[26rem] max-w-[90vw] overflow-y-auto border-l border-border bg-surface p-6 shadow-2xl"
        >
          <div className="flex items-start justify-between gap-4">
            <Dialog.Title className="text-lg font-semibold">
              {detail?.name ?? "Channel details"}
            </Dialog.Title>
            <Dialog.Close
              className="rounded p-1 text-muted hover:bg-surface-2 hover:text-text"
              aria-label="Close"
            >
              <X aria-hidden="true" className="h-5 w-5" />
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">
            Details from the playlist file. The full stream link is not shown.
          </Dialog.Description>

          {error && (
            <p role="alert" className="mt-4 text-danger">
              {error}
            </p>
          )}
          {!detail && !error && <p className="mt-4 text-muted">Loading…</p>}
          {detail && (
            <>
              <div className="mt-3 flex flex-wrap gap-2">
                {detail.quality && (
                  <span className={`${pill} border-text/60 text-text`}>{detail.quality}</span>
                )}
                {detail.notes.map((note) => (
                  <span key={note} className={`${pill} border-muted text-muted`}>
                    {note}
                  </span>
                ))}
                <HealthChip />
              </div>
              <dl className="mt-5 space-y-3 text-sm">
                {rows.map(([label, value]) => (
                  <div key={label}>
                    <dt className="text-muted">{label}</dt>
                    <dd className="m-0 break-words text-text">{value}</dd>
                  </div>
                ))}
              </dl>
              {detail.sameStreamSourceCount > 0 && (
                <p className="mt-4 text-sm text-text">
                  Also in {detail.sameStreamSourceCount} other source
                  {detail.sameStreamSourceCount === 1 ? "" : "s"}
                </p>
              )}
            </>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/** `#/settings/sources/:sourceId` — read-only channel list for one source (spec US2). */
export function SourceChannelsPage() {
  const { sourceId = "" } = useParams();
  const sources = useSourcesStore((s) => s.sources);
  const loadSources = useSourcesStore((s) => s.load);
  const source = sources?.find((s) => s.id === sourceId);

  const [total, setTotal] = useState<number | null>(null);
  const [pages, setPages] = useState<Map<number, ChannelSummary[]>>(new Map());
  const [notFound, setNotFound] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [active, setActive] = useState(0);
  const [openId, setOpenId] = useState<string | null>(null);
  const requested = useRef(new Set<number>());
  const focusPending = useRef(false);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!sources) void loadSources();
  }, [sources, loadSources]);

  const fetchPage = useCallback(
    (page: number) => {
      if (requested.current.has(page)) return;
      requested.current.add(page);
      listSourceChannels(sourceId, page * PAGE_SIZE, PAGE_SIZE).then(
        (result) => {
          setTotal(result.total);
          setPages((prev) => new Map(prev).set(page, result.items));
        },
        (e: unknown) => {
          requested.current.delete(page);
          if (isAppError(e) && e.code === "not_found") setNotFound(true);
          else setError(errorMessage(e));
        },
      );
    },
    [sourceId],
  );

  // Start over when the route points at another source.
  useEffect(() => {
    requested.current = new Set();
    setPages(new Map());
    setTotal(null);
    setNotFound(false);
    setError(null);
    setActive(0);
    fetchPage(0);
  }, [fetchPage]);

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
    for (let p = Math.floor(first / PAGE_SIZE); p <= Math.floor(last / PAGE_SIZE); p++) {
      fetchPage(p);
    }
  }, [first, last, fetchPage]);

  const channelAt = (index: number) =>
    pages.get(Math.floor(index / PAGE_SIZE))?.[index % PAGE_SIZE];

  // Move focus to the active row once it is rendered.
  useEffect(() => {
    if (!focusPending.current) return;
    const row = scrollRef.current?.querySelector<HTMLElement>(`[data-row="${active}"]`);
    if (row) {
      focusPending.current = false;
      row.focus();
    }
  });

  function moveTo(index: number) {
    const next = Math.max(0, Math.min(count - 1, index));
    focusPending.current = true;
    setActive(next);
    virtualizer.scrollToIndex(next);
  }

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    const moves: Record<string, number> = {
      ArrowDown: active + 1,
      ArrowUp: active - 1,
      Home: 0,
      End: count - 1,
    };
    if (e.key in moves && count > 0) {
      e.preventDefault();
      moveTo(moves[e.key]);
    }
  }

  const missing = notFound || (sources !== null && !source);
  if (missing) {
    return (
      <div className="max-w-3xl px-10 py-8">
        <h1 className="font-display text-3xl font-bold tracking-tight">Source not found</h1>
        <p className="mt-2 text-muted">It may have been removed.</p>
        <Link to="/settings" className="mt-6 inline-flex items-center gap-2 text-text underline">
          <ArrowLeft aria-hidden="true" className="h-4 w-4" />
          Back to Sources
        </Link>
      </div>
    );
  }

  const name = source?.displayName ?? "…";
  const enabled = source?.enabled ?? true;

  return (
    <div className="flex h-full max-w-4xl flex-col px-10 py-8">
      <Link
        to="/settings"
        className="inline-flex w-fit items-center gap-2 text-sm text-muted hover:text-text"
      >
        <ArrowLeft aria-hidden="true" className="h-4 w-4" />
        Sources
      </Link>
      <h1 className="mt-3 font-display text-3xl font-bold tracking-tight">{name}</h1>
      <p className="mt-1 text-muted">
        {total === null
          ? "Loading channels…"
          : `${total.toLocaleString()} channel${total === 1 ? "" : "s"} · Not checked yet`}
      </p>

      {error && (
        <p
          role="alert"
          className="mt-4 rounded-md border border-danger/50 bg-danger/10 px-4 py-3 text-danger"
        >
          {error}
        </p>
      )}

      {total === null && !error && (
        <div className="mt-6 space-y-2" aria-busy="true">
          {[0, 1, 2].map((i) => (
            <div key={i} className="rounded-md border border-border bg-surface px-4 py-3">
              <SkeletonRow />
            </div>
          ))}
        </div>
      )}

      {total === 0 && (
        <p className="mt-6 rounded-xl border border-dashed border-border px-6 py-8 text-center text-muted">
          {enabled
            ? "This source has no channels."
            : "This source is off. Turn it on in Settings to see its channels."}
        </p>
      )}

      {count > 0 && (
        <div
          ref={scrollRef}
          className="mt-6 min-h-64 flex-1 overflow-y-auto rounded-xl border border-border bg-surface"
          data-testid="channel-scroll"
        >
          {/* Arrow/Home/End keys bubble up from the focused row button (roving tabindex). */}
          {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions */}
          <div
            role="list"
            aria-label={`Channels in ${name}`}
            onKeyDown={onKeyDown}
            className="relative w-full"
            style={{ height: virtualizer.getTotalSize() }}
          >
            {items.map((item) => {
              const channel = channelAt(item.index);
              return (
                <div
                  key={item.key}
                  role="listitem"
                  className="absolute left-0 top-0 w-full border-b border-border"
                  style={{ height: item.size, transform: `translateY(${item.start}px)` }}
                >
                  {channel ? (
                    <button
                      type="button"
                      data-row={item.index}
                      tabIndex={item.index === active ? 0 : -1}
                      onClick={() => {
                        setActive(item.index);
                        setOpenId(channel.id);
                      }}
                      onFocus={() => setActive(item.index)}
                      className="flex h-full w-full flex-col justify-center px-4 text-left hover:bg-surface-2 focus-visible:-outline-offset-2"
                    >
                      <ChannelRowContent channel={channel} />
                    </button>
                  ) : (
                    <div className="flex h-full items-center px-4">
                      <SkeletonRow />
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      )}

      <DetailPanel
        channelId={openId}
        onClose={() => setOpenId(null)}
        onReturnFocus={() => {
          const row = scrollRef.current?.querySelector<HTMLElement>(`[data-row="${active}"]`);
          if (row) row.focus();
          else moveTo(active);
        }}
      />
    </div>
  );
}

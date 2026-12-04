import { useCallback, useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { Link, useParams } from "react-router";
import * as Dialog from "@radix-ui/react-dialog";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowLeft, Loader2, RefreshCw, X } from "lucide-react";
import { CheckedAgo, HealthChip, HealthSummary } from "../../../components/HealthChip";
import { HEALTH_LABEL, REASON_TEXT, healthReasonText } from "../../../lib/health";
import {
  checkChannel,
  errorMessage,
  getChannel,
  isAppError,
  listSourceChannels,
  type ChannelDetail,
  type ChannelSummary,
  type Genre,
  type HealthFilter,
} from "../../../lib/tauri";
import { absoluteTime, nextCheckText } from "../../../lib/time";
import { patchChannel, useScanStore } from "../../../stores/scanStore";
import { useSourcesStore } from "../../../stores/sourcesStore";
import { buttonSmall, pill } from "./styles";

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

/** contracts/ui.md "Channel list page": the "Show" options, default first. */
export const FILTERS: readonly { value: HealthFilter; label: string }[] = [
  { value: "playable", label: "Working & unstable" },
  { value: "all", label: "All" },
  { value: "unavailable", label: "Not working" },
  { value: "unknown", label: "Not checked yet" },
];

/** The filter is kept for the session (not stored). */
let sessionFilter: HealthFilter = "playable";

/** Tests start each case from the default. */
export function resetSessionFilter() {
  sessionFilter = "playable";
}

const formatDate = (iso: string) => new Date(iso).toLocaleString();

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
        {facts.length > 0 && <span className="truncate">{facts.join(" · ")}</span>}
        <HealthSummary
          status={channel.healthStatus}
          reason={channel.healthReason}
          failureKind={channel.failureKind}
          lastCheckedAt={channel.lastCheckedAt}
        />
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

/** Radio group labelled "Show"; arrow keys move and select (contracts/ui.md). */
function FilterGroup({
  value,
  onChange,
}: {
  value: HealthFilter;
  onChange: (next: HealthFilter) => void;
}) {
  const labelId = useId();
  const refs = useRef<(HTMLButtonElement | null)[]>([]);

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    const current = FILTERS.findIndex((f) => f.value === value);
    const last = FILTERS.length - 1;
    const moves: Record<string, number> = {
      ArrowRight: current === last ? 0 : current + 1,
      ArrowDown: current === last ? 0 : current + 1,
      ArrowLeft: current === 0 ? last : current - 1,
      ArrowUp: current === 0 ? last : current - 1,
      Home: 0,
      End: last,
    };
    if (e.key in moves) {
      e.preventDefault();
      const next = moves[e.key];
      onChange(FILTERS[next].value);
      refs.current[next]?.focus();
    }
  }

  return (
    <div className="mt-4 flex flex-wrap items-center gap-3">
      <span id={labelId} className="text-sm text-muted">
        Show
      </span>
      {/* Roving tabindex: the checked radio inside takes focus, not the group itself. */}
      {/* eslint-disable-next-line jsx-a11y/interactive-supports-focus */}
      <div
        role="radiogroup"
        aria-labelledby={labelId}
        onKeyDown={onKeyDown}
        className="inline-flex flex-wrap gap-1 rounded-lg border border-border bg-surface p-1"
      >
        {FILTERS.map((f, i) => {
          const checked = f.value === value;
          return (
            <button
              key={f.value}
              ref={(el) => {
                refs.current[i] = el;
              }}
              type="button"
              role="radio"
              aria-checked={checked}
              tabIndex={checked ? 0 : -1}
              onClick={() => onChange(f.value)}
              className={`rounded-md px-3 py-1 text-sm motion-safe:transition-colors ${
                checked
                  ? "bg-surface-2 font-semibold text-text underline decoration-2 underline-offset-4"
                  : "text-muted hover:text-text"
              }`}
            >
              {f.label}
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** Exported for Discover until the shared `ChannelDetailPanel` (004 tasks.md T035). */
export function DetailPanel({
  channelId,
  onClose,
  onReturnFocus,
  onMissing,
}: {
  channelId: string | null;
  onClose: () => void;
  /** The panel has no Trigger, so the page puts focus back on the row. */
  onReturnFocus: () => void;
  /** The channel is no longer in the sources (`not_found`). */
  onMissing?: (channelId: string) => void;
}) {
  const [loaded, setLoaded] = useState<ChannelDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const live = useScanStore((s) => s.live);
  const applyUpdates = useScanStore((s) => s.applyUpdates);
  const detail = loaded && patchChannel(loaded, live);

  useEffect(() => {
    if (!channelId) return;
    let alive = true;
    setLoaded(null);
    setError(null);
    setCheckError(null);
    setAnnouncement("");
    getChannel(channelId).then(
      (d) => alive && setLoaded(d),
      (e: unknown) => {
        if (!alive) return;
        if (isAppError(e) && e.code === "not_found") {
          setError("This channel is no longer in your sources.");
          onMissing?.(channelId);
        } else setError(errorMessage(e));
      },
    );
    return () => {
      alive = false;
    };
  }, [channelId, onMissing]);

  async function checkAgain() {
    if (!channelId) return;
    setChecking(true);
    setCheckError(null);
    setAnnouncement("Checking…");
    try {
      const d = await checkChannel(channelId);
      setLoaded(d);
      applyUpdates([
        {
          channelId: d.id,
          health: d.healthStatus,
          lastCheckedAt: d.lastCheckedAt,
          reason: d.healthReason,
          failureKind: d.failureKind,
        },
      ]);
      const reason = healthReasonText({
        status: d.healthStatus,
        reason: d.healthReason,
        failureKind: d.failureKind,
      });
      setAnnouncement(
        `Check finished: ${HEALTH_LABEL[d.healthStatus]}${reason ? `, ${reason}` : ""}`,
      );
    } catch (e: unknown) {
      setCheckError(errorMessage(e));
      setAnnouncement(errorMessage(e));
    } finally {
      setChecking(false);
    }
  }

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
  const reason = detail
    ? healthReasonText({
        status: detail.healthStatus,
        reason: detail.healthReason,
        failureKind: detail.failureKind,
      })
    : "";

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
            Details from the playlist and its latest checks. The full stream link is not shown.
          </Dialog.Description>
          <p role="status" aria-live="polite" className="sr-only">
            {announcement}
          </p>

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
              </div>

              <section aria-label="Health" className="mt-5 rounded-lg border border-border p-4">
                <div className="flex flex-wrap items-center gap-2 text-sm">
                  <HealthChip status={detail.healthStatus} />
                  {reason && <span className="text-text">{reason}</span>}
                </div>
                <p className="mt-2 text-sm text-muted">
                  {detail.lastCheckedAt ? (
                    <CheckedAgo at={detail.lastCheckedAt} />
                  ) : (
                    "Never checked"
                  )}
                  {" · "}
                  {detail.nextCheckAt ? (
                    <time dateTime={detail.nextCheckAt} title={absoluteTime(detail.nextCheckAt)}>
                      {nextCheckText(detail.nextCheckAt)}
                    </time>
                  ) : (
                    "Source is off"
                  )}
                </p>
                <button
                  type="button"
                  className={`${buttonSmall} mt-3`}
                  disabled={checking}
                  onClick={() => void checkAgain()}
                >
                  {checking ? (
                    <Loader2 aria-hidden="true" className="h-4 w-4 motion-safe:animate-spin" />
                  ) : (
                    <RefreshCw aria-hidden="true" className="h-4 w-4" />
                  )}
                  {checking ? "Checking…" : "Check again"}
                </button>
                {checkError && (
                  <p role="alert" className="mt-2 text-sm text-danger">
                    {checkError}
                  </p>
                )}

                <h3 className="mt-4 text-sm font-semibold">Recent checks</h3>
                {detail.recentChecks.length === 0 ? (
                  <p className="mt-1 text-sm text-muted">No checks yet.</p>
                ) : (
                  <ul className="mt-1 space-y-1 text-sm">
                    {detail.recentChecks.map((c) => (
                      <li key={`${c.checkedAt}-${c.status}`} className="flex flex-wrap gap-x-2">
                        <time dateTime={c.checkedAt} className="text-muted">
                          {formatDate(c.checkedAt)}
                        </time>
                        <span className="text-text">{HEALTH_LABEL[c.status]}</span>
                        {c.reason && <span className="text-muted">{REASON_TEXT[c.reason]}</span>}
                      </li>
                    ))}
                  </ul>
                )}
              </section>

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

/** `#/settings/sources/:sourceId` — channel list for one source with a health filter. */
export function SourceChannelsPage() {
  const { sourceId = "" } = useParams();
  const sources = useSourcesStore((s) => s.sources);
  const loadSources = useSourcesStore((s) => s.load);
  const source = sources?.find((s) => s.id === sourceId);
  const live = useScanStore((s) => s.live);

  const [filter, setFilterState] = useState<HealthFilter>(sessionFilter);
  const [total, setTotal] = useState<number | null>(null);
  const [hidden, setHidden] = useState(0);
  const [pages, setPages] = useState<Map<number, ChannelSummary[]>>(new Map());
  const [notFound, setNotFound] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [active, setActive] = useState(0);
  const [openId, setOpenId] = useState<string | null>(null);
  const requested = useRef(new Set<number>());
  const focusPending = useRef(false);
  const scrollRef = useRef<HTMLDivElement>(null);

  const setFilter = (next: HealthFilter) => {
    sessionFilter = next;
    setFilterState(next);
  };

  useEffect(() => {
    if (!sources) void loadSources();
  }, [sources, loadSources]);

  const fetchPage = useCallback(
    (page: number) => {
      if (requested.current.has(page)) return;
      requested.current.add(page);
      listSourceChannels(sourceId, page * PAGE_SIZE, PAGE_SIZE, filter).then(
        (result) => {
          setTotal(result.total);
          setHidden(result.hiddenCount);
          setPages((prev) => new Map(prev).set(page, result.items));
        },
        (e: unknown) => {
          requested.current.delete(page);
          if (isAppError(e) && e.code === "not_found") setNotFound(true);
          else setError(errorMessage(e));
        },
      );
    },
    [sourceId, filter],
  );

  // Start over when the route points at another source or the filter changes.
  useEffect(() => {
    requested.current = new Set();
    setPages(new Map());
    setTotal(null);
    setHidden(0);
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

  const channelAt = (index: number) => {
    const row = pages.get(Math.floor(index / PAGE_SIZE))?.[index % PAGE_SIZE];
    return row && patchChannel(row, live);
  };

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
  const unchecked = source?.healthTotals?.unknown ?? 0;

  let empty: string | null = null;
  if (total === 0) {
    if (!enabled) empty = "This source is off. Turn it on in Settings to see its channels.";
    else if (hidden === 0) empty = "This source has no channels.";
    else if (filter === "playable") {
      empty = `No working channels yet. ${
        unchecked > 0 ? "Check now to test them." : "Show Not working to see what failed."
      }`;
    } else empty = "No channels match this filter.";
  }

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
        {total === null ? (
          "Loading channels…"
        ) : (
          <>
            <span>{`${total.toLocaleString()} channel${total === 1 ? "" : "s"} shown`}</span>
            {hidden > 0 && (
              <>
                {" · "}
                <button
                  type="button"
                  className="text-text underline underline-offset-2 hover:text-accent"
                  onClick={() => setFilter("all")}
                >
                  {hidden.toLocaleString()} hidden by filter
                </button>
              </>
            )}
          </>
        )}
      </p>

      <FilterGroup value={filter} onChange={setFilter} />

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

      {empty && (
        <p className="mt-6 rounded-xl border border-dashed border-border px-6 py-8 text-center text-muted">
          {empty}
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

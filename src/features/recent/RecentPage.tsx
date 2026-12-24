// Recently Played (specs/005-channel-playback contracts/ui.md "Recently Played"): the channels
// played on this device, newest first, while Keep playback history is on (FR-018–FR-021).
import { useCallback, useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import * as AlertDialog from "@radix-ui/react-alert-dialog";
import { History, Trash2 } from "lucide-react";
import { ChannelDetailPanel } from "../../components/ChannelDetailPanel";
import { ChannelLogo } from "../../components/ChannelLogo";
import { EmptyState } from "../../components/EmptyState";
import { CheckedAgo, HealthChip } from "../../components/HealthChip";
import { clearPlaybackHistory, errorMessage, listRecent, type RecentEntry } from "../../lib/tauri";
import { relativeTime } from "../../lib/time";
import { useScanStore } from "../../stores/scanStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { usePlayerStore } from "../player/playerStore";
import { liveCannotPlay } from "../../lib/health";

/** Entries fetched per request (contracts/commands.md `list_recent`, at most 200). */
export const RECENT_PAGE_SIZE = 50;
/** Load the next page when the list is scrolled this close to its end. */
const LOAD_AHEAD_PX = 300;

const buttonBase =
  "inline-flex items-center gap-2 rounded-md px-4 py-2 text-sm font-semibold motion-safe:transition-colors disabled:opacity-50";
const buttonSecondary = `${buttonBase} border border-border bg-surface-2 text-text hover:bg-border`;
const buttonDanger = `${buttonBase} border border-danger/60 bg-surface-2 text-danger hover:bg-danger/10`;

function ClearHistory({ onConfirm }: { onConfirm: () => void }) {
  return (
    <AlertDialog.Root>
      <AlertDialog.Trigger className={buttonSecondary}>
        <Trash2 aria-hidden="true" className="h-4 w-4" />
        Clear history
      </AlertDialog.Trigger>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 bg-black/70" />
        <AlertDialog.Content className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto w-[28rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 shadow-2xl">
          <AlertDialog.Title className="text-lg font-semibold">
            Clear playback history?
          </AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-muted">
            Recently Played will be emptied. Channels are not affected.
          </AlertDialog.Description>
          <div className="mt-6 flex justify-end gap-3">
            <AlertDialog.Cancel className={buttonSecondary}>Cancel</AlertDialog.Cancel>
            <AlertDialog.Action className={buttonDanger} onClick={onConfirm}>
              Clear
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

/** One entry's logo, name, health and "Played … ago" (also used by Home's Recently Played row). */
export function RecentEntryContent({ entry }: { entry: RecentEntry }) {
  const live = useScanStore((s) => s.live);
  const update = entry.channelId ? live.get(entry.channelId) : undefined;
  const health = update?.health ?? entry.healthStatus;
  const checkedAt = update?.lastCheckedAt ?? entry.lastCheckedAt;
  const cannotPlay = liveCannotPlay(update, entry.cannotPlay);
  const available = entry.channelId !== null;
  return (
    <>
      {/* Unavailable rows are dimmed through the logo and muted text, not the row's opacity,
          so their text keeps enough contrast (FR-023). */}
      <span className={available ? "shrink-0" : "shrink-0 opacity-60"} data-testid="recent-logo">
        <ChannelLogo
          name={entry.name}
          channelId={entry.channelId ?? undefined}
          hasLogo={available && entry.hasLogo}
          className="h-10 w-10 text-sm"
        />
      </span>
      <span className="min-w-0 flex-1">
        <span
          dir="auto"
          className={`block truncate font-semibold ${available ? "text-text" : "text-muted"}`}
        >
          {entry.name}
        </span>
        <span className="mt-1 flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-sm text-muted">
          {available ? (
            <>
              {entry.countryName && <span>{entry.countryName}</span>}
              {health && <HealthChip status={health} cannotPlay={cannotPlay} />}
              {checkedAt && <CheckedAgo at={checkedAt} />}
            </>
          ) : (
            <span>No longer available</span>
          )}
          <span>Played {relativeTime(entry.lastPlayedAt)}</span>
        </span>
      </span>
    </>
  );
}

/** `#/recent` — Recently Played. */
export function RecentPage() {
  const settings = useSettingsStore((s) => s.settings);
  const ensureSettings = useSettingsStore((s) => s.ensureLoaded);
  const [items, setItems] = useState<RecentEntry[]>([]);
  const [total, setTotal] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
  const loading = useRef(false);
  /** Bumped by Clear and reloads, so answers for an older list are dropped. */
  const generation = useRef(0);
  const opener = useRef<HTMLElement | null>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    ensureSettings();
  }, [ensureSettings]);

  const loadFrom = useCallback((offset: number) => {
    if (loading.current) return;
    loading.current = true;
    const mine = generation.current;
    listRecent(offset, RECENT_PAGE_SIZE).then(
      (page) => {
        loading.current = false;
        if (mine !== generation.current) return;
        setTotal(page.total);
        setItems((prev) => [...prev.slice(0, offset), ...page.items]);
        setError(null);
      },
      (e: unknown) => {
        loading.current = false;
        if (mine === generation.current) setError(errorMessage(e));
      },
    );
  }, []);

  const reload = useCallback(() => {
    generation.current++;
    loading.current = false;
    setItems([]);
    setTotal(null);
    loadFrom(0);
  }, [loadFrom]);

  useEffect(() => {
    reload();
  }, [reload]);

  // A play from this page (or anywhere) moves its entry to the top. Refresh the rows already
  // shown in place, keyed by stream, so the scroll position and the row focus returns to stay.
  const historyVersion = usePlayerStore((s) => s.historyVersion);
  const shownRef = useRef(0);
  shownRef.current = items.length;
  const firstVersion = useRef(historyVersion);
  useEffect(() => {
    if (historyVersion === firstVersion.current) return;
    generation.current++;
    const mine = generation.current;
    const limit = Math.min(Math.max(shownRef.current, RECENT_PAGE_SIZE), 200);
    listRecent(0, limit).then(
      (page) => {
        if (mine !== generation.current) return;
        loading.current = false;
        setTotal(page.total);
        setItems(page.items);
        setError(null);
      },
      (e: unknown) => {
        if (mine === generation.current) setError(errorMessage(e));
      },
    );
  }, [historyVersion]);

  // Paged as the user scrolls (contracts/ui.md).
  function onScroll() {
    const el = scrollRef.current;
    if (!el || total === null || items.length >= total) return;
    if (el.scrollTop + el.clientHeight >= el.scrollHeight - LOAD_AHEAD_PX) {
      loadFrom(items.length);
    }
  }

  async function clear() {
    try {
      await clearPlaybackHistory();
      generation.current++;
      setItems([]);
      setTotal(0);
    } catch (e: unknown) {
      setError(errorMessage(e));
    }
  }

  const historyOff = settings?.keepPlaybackHistory === false;
  const empty = total === 0 && items.length === 0;

  return (
    <div className="flex h-full max-w-4xl flex-col px-10 py-8">
      <div className="flex items-center justify-between gap-4">
        <h1 className="font-display text-3xl font-bold tracking-tight">Recently Played</h1>
        {!empty && total !== null && <ClearHistory onConfirm={() => void clear()} />}
      </div>

      {error && (
        <p
          role="alert"
          className="mt-4 rounded-md border border-danger/50 bg-danger/10 px-4 py-3 text-danger"
        >
          {error}
        </p>
      )}

      {empty &&
        (historyOff ? (
          <div className="flex flex-col items-center">
            <EmptyState
              icon={History}
              title="Playback history is off"
              message="Turn on Keep playback history to list the channels you play here."
            />
            <Link to="/settings" className="mt-4 text-text underline underline-offset-2">
              Open Settings
            </Link>
          </div>
        ) : (
          <EmptyState
            icon={History}
            title="No channels played yet"
            message="Channels you play appear here."
          />
        ))}

      {items.length > 0 && (
        <div
          ref={scrollRef}
          onScroll={onScroll}
          className="mt-6 min-h-64 flex-1 overflow-y-auto rounded-xl border border-border bg-surface"
          data-testid="recent-scroll"
        >
          <ul aria-label="Recently Played" className="divide-y divide-border">
            {items.map((entry) => (
              <li key={entry.id}>
                {entry.channelId ? (
                  <button
                    type="button"
                    onClick={(e) => {
                      opener.current = e.currentTarget;
                      setOpenId(entry.channelId);
                    }}
                    className="flex w-full items-center gap-3 px-4 py-3 text-left hover:bg-surface-2 focus-visible:-outline-offset-2"
                  >
                    <RecentEntryContent entry={entry} />
                  </button>
                ) : (
                  // Unavailable: shown, but it cannot be opened or played (FR-021).
                  <div className="flex w-full items-center gap-3 px-4 py-3" data-unavailable="true">
                    <RecentEntryContent entry={entry} />
                  </div>
                )}
              </li>
            ))}
          </ul>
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
    </div>
  );
}

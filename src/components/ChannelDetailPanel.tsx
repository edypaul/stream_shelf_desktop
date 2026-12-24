// Channel detail side panel (specs/004-discovery-experience contracts/ui.md "Channel detail
// panel"), shared by Discover and the per-source channel list: every field, health with
// Check again, and every turned-on source that lists the stream.
import { useEffect, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { Loader2, Play, RefreshCw, X } from "lucide-react";
import { usePlayerStore } from "../features/player/playerStore";
import { AddToPlaylistMenu } from "./AddToPlaylistMenu";
import { GENRE_LABEL } from "../lib/genres";
import {
  CANNOT_PLAY_TEXT,
  HEALTH_LABEL,
  REASON_TEXT,
  healthLabel,
  healthReasonText,
  showsCannotPlay,
} from "../lib/health";
import {
  checkChannel,
  errorMessage,
  getChannel,
  isAppError,
  type ChannelDetail,
} from "../lib/tauri";
import { absoluteTime, nextCheckText } from "../lib/time";
import { patchChannel, useScanStore } from "../stores/scanStore";
import { NowNextDetails } from "./NowNext";
import { ChannelLogo } from "./ChannelLogo";
import { CheckedAgo, HealthChip } from "./HealthChip";

export const MISSING_CHANNEL = "This channel is no longer in your sources.";

const pill = "inline-flex items-center rounded border px-1.5 py-0.5 text-xs leading-none";
const smallButton =
  "inline-flex items-center gap-2 rounded-md border border-border px-3 py-1.5 text-sm font-semibold text-text hover:bg-surface-2 disabled:opacity-60";
const formatDate = (iso: string) => new Date(iso).toLocaleString();
const playButton =
  "inline-flex items-center gap-2 rounded-md bg-accent-button px-4 py-2 text-sm font-semibold text-on-accent hover:bg-accent-button-hover focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-text";
const addButton =
  "inline-flex items-center gap-2 rounded-md border border-border bg-surface-2 px-4 py-2 text-sm font-semibold text-text hover:bg-border";

/** Under Play for channels whose last check failed or that were never checked (US1-7). */
export const MAY_NOT_PLAY = {
  unavailable: "The last check failed: it may not play.",
  unknown: "Not checked yet: it may not play.",
} as const;

type ChannelDetailPanelProps = {
  /** The channel shown; null when closed. */
  channelId: string | null;
  onClose: () => void;
  /** The panel has no Trigger, so the page puts focus back on the card or row. */
  onReturnFocus: () => void;
  /** The channel is no longer in the sources (`not_found`, FR-017). */
  onMissing?: (channelId: string) => void;
  /** The per-source page also says how many other sources list the stream (Phase 3). */
  showOtherSourceCount?: boolean;
};

export function ChannelDetailPanel({
  channelId,
  onClose,
  onReturnFocus,
  onMissing,
  showOtherSourceCount = false,
}: ChannelDetailPanelProps) {
  const [loaded, setLoaded] = useState<ChannelDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [missing, setMissing] = useState(false);
  const [checking, setChecking] = useState(false);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const playRef = useRef<HTMLButtonElement>(null);
  const live = useScanStore((s) => s.live);
  const applyUpdates = useScanStore((s) => s.applyUpdates);
  const detail = loaded && patchChannel(loaded, live);

  useEffect(() => {
    if (!channelId) return;
    let alive = true;
    setLoaded(null);
    setError(null);
    setMissing(false);
    setCheckError(null);
    setAnnouncement("");
    getChannel(channelId).then(
      (d) => alive && setLoaded(d),
      (e: unknown) => {
        if (!alive) return;
        if (isAppError(e) && e.code === "not_found") {
          setMissing(true);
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
      // Cards and rows showing this channel update through the live health map.
      applyUpdates([
        {
          channelId: d.id,
          health: d.healthStatus,
          lastCheckedAt: d.lastCheckedAt,
          reason: d.healthReason,
          failureKind: d.failureKind,
          cannotPlay: d.cannotPlay,
        },
      ]);
      const reason = healthReasonText({
        status: d.healthStatus,
        reason: d.healthReason,
        failureKind: d.failureKind,
      });
      setAnnouncement(
        `Check finished: ${healthLabel(d.healthStatus, d.cannotPlay)}${reason ? `, ${reason}` : ""}`,
      );
    } catch (e: unknown) {
      if (isAppError(e) && e.code === "not_found") {
        setMissing(true);
        setAnnouncement(MISSING_CHANNEL);
        onMissing?.(channelId);
      } else {
        setCheckError(errorMessage(e));
        setAnnouncement(errorMessage(e));
      }
    } finally {
      setChecking(false);
    }
  }

  const fields: [string, string][] = detail
    ? [
        ["Country", detail.countryName ?? "Unknown"],
        [
          "Languages",
          detail.languages.length > 0 ? detail.languages.map((l) => l.name).join(", ") : "Unknown",
        ],
        [
          "Genres",
          detail.genres.length > 0
            ? detail.genres.map((g) => GENRE_LABEL[g]).join(", ")
            : "Unknown",
        ],
        ["Quality", detail.quality ?? "—"],
        ["Catalog group", detail.groupTitle ?? "—"],
        ["EPG ID", detail.epgId ?? "—"],
        ["Stream host", detail.streamHost],
        ["First seen", formatDate(detail.createdAt)],
        ["Last updated", formatDate(detail.updatedAt)],
      ]
    : [];
  // Play is offered for every channel of a turned-on source, whatever its health (FR-001).
  const playable = detail ? detail.sources.some((s) => s.sourceId === detail.sourceId) : false;
  const playHint =
    detail && (detail.healthStatus === "unavailable" || detail.healthStatus === "unknown")
      ? MAY_NOT_PLAY[detail.healthStatus]
      : null;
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
          <div className="flex items-start gap-4">
            {detail && !missing && (
              <ChannelLogo
                name={detail.name}
                channelId={detail.id}
                hasLogo={detail.hasLogo}
                className="h-16 w-16 text-xl"
              />
            )}
            <div className="min-w-0 flex-1">
              <Dialog.Title dir="auto" className="break-words text-lg font-semibold">
                {missing ? "Channel not found" : (detail?.name ?? "Channel details")}
              </Dialog.Title>
              {detail && !missing && detail.originalName !== detail.name && (
                <p dir="auto" className="mt-1 break-words text-sm text-muted">
                  Originally: {detail.originalName}
                </p>
              )}
            </div>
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

          {missing && (
            <div className="mt-6">
              <p className="text-text">{MISSING_CHANNEL}</p>
              <Dialog.Close className={`${smallButton} mt-4`}>Close</Dialog.Close>
            </div>
          )}
          {error && (
            <p role="alert" className="mt-4 text-danger">
              {error}
            </p>
          )}
          {!detail && !error && !missing && <p className="mt-4 text-muted">Loading…</p>}
          {detail && !missing && (
            <>
              <div className="mt-4 flex flex-wrap items-center gap-2">
                {playable && (
                  <button
                    ref={playRef}
                    type="button"
                    className={playButton}
                    onClick={() =>
                      void usePlayerStore
                        .getState()
                        .play({ id: detail.id, name: detail.name }, playRef.current)
                    }
                  >
                    <Play aria-hidden="true" className="h-4 w-4" />
                    Play
                  </button>
                )}
                <AddToPlaylistMenu channelId={detail.id} className={addButton} />
              </div>
              {playable && playHint && <p className="mt-2 text-sm text-muted">{playHint}</p>}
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
                  <HealthChip status={detail.healthStatus} cannotPlay={detail.cannotPlay} />
                  {reason && <span className="text-text">{reason}</span>}
                </div>
                {showsCannotPlay(detail.healthStatus, detail.cannotPlay) && (
                  <p className="mt-2 text-sm text-text">{CANNOT_PLAY_TEXT[detail.cannotPlay]}</p>
                )}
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
                  className={`${smallButton} mt-3`}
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
                {fields.map(([label, value]) => (
                  <div key={label}>
                    <dt className="text-muted">{label}</dt>
                    <dd dir="auto" className="m-0 break-words text-text">
                      {value}
                    </dd>
                  </div>
                ))}
              </dl>

              <NowNextDetails channelId={detail.id} />

              <section aria-label="Sources" className="mt-5">
                <h3 className="text-sm font-semibold">Sources</h3>
                {detail.sources.length === 0 ? (
                  <p className="mt-1 text-sm text-muted">No turned-on source lists this channel.</p>
                ) : (
                  <ul className="mt-1 space-y-1 text-sm">
                    {detail.sources.map((s) => (
                      <li key={s.sourceId} className="flex flex-wrap items-center gap-x-2">
                        <span dir="auto" className="text-text">
                          {s.sourceName}
                        </span>
                        {s.userProvided ? (
                          <span className={`${pill} border-muted text-muted`}>User-provided</span>
                        ) : (
                          s.attribution && <span className="text-muted">· {s.attribution}</span>
                        )}
                      </li>
                    ))}
                  </ul>
                )}
                {showOtherSourceCount && detail.sameStreamSourceCount > 0 && (
                  <p className="mt-3 text-sm text-text">
                    Also in {detail.sameStreamSourceCount} other source
                    {detail.sameStreamSourceCount === 1 ? "" : "s"}
                  </p>
                )}
              </section>
            </>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

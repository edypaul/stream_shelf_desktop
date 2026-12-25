// Full-window player (specs/005-channel-playback contracts/ui.md "Player view" and "Player
// keyboard"). A modal Radix dialog, so it stacks above the channel detail panel it is
// opened from: focus, Escape and pointer input go to the player while it is open.
import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import {
  ArrowLeft,
  CloudOff,
  Loader2,
  Maximize,
  Minimize,
  Pause,
  Play,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { AddToPlaylistMenu } from "../../components/AddToPlaylistMenu";
import { CheckedAgo, HealthChip } from "../../components/HealthChip";
import { NextLine, NowCompact } from "../../components/NowNext";
import { healthLabel, liveCannotPlay } from "../../lib/health";
import { checkChannel, errorMessage } from "../../lib/tauri";
import { relativeTime } from "../../lib/time";
import { useScanStore } from "../../stores/scanStore";
import { attachEngine, type Engine } from "./engine";
import { ACTION_LABEL, FAILURES, actionsFor, failureMessage, type FailureAction } from "./failures";
import { usePlayerStore } from "./playerStore";

/** Controls hide after this long without pointer movement while playing. */
export const CONTROLS_HIDE_MS = 3000;
/** Playback that does not move for this long has stalled (research.md R9). */
export const STALL_MS = 8000;

const controlButton =
  "inline-flex items-center gap-2 rounded-md px-3 py-2 text-sm font-semibold text-white hover:bg-white/15 focus-visible:outline focus-visible:outline-2 focus-visible:outline-white";

/** Keyboard focus keeps the controls up; focus a mouse user did not see does not. */
function focusVisible(el: EventTarget) {
  try {
    return el instanceof Element && el.matches(":focus-visible");
  } catch {
    return true;
  }
}

function useReducedMotion() {
  const query = "(prefers-reduced-motion: reduce)";
  const [reduced, setReduced] = useState(
    () => typeof window.matchMedia === "function" && window.matchMedia(query).matches,
  );
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    const mq = window.matchMedia(query);
    const onChange = () => setReduced(mq.matches);
    mq.addEventListener?.("change", onChange);
    return () => mq.removeEventListener?.("change", onChange);
  }, []);
  return reduced;
}

const panelButton =
  "rounded-md border border-white/40 px-3 py-2 text-sm font-semibold text-white hover:bg-white/15 focus-visible:outline focus-visible:outline-2 focus-visible:outline-white";

/** The failure in the middle of the player, with its actions (contracts/ui.md). */
function FailurePanel() {
  const { failure, error, detail, channel, retry, close } = usePlayerStore();
  const applyUpdates = useScanStore((st) => st.applyUpdates);
  const firstAction = useRef<HTMLButtonElement>(null);
  const [checking, setChecking] = useState(false);
  const [checked, setChecked] = useState("");

  useEffect(() => {
    firstAction.current?.focus();
  }, [failure, error]);

  const notInSources = channel !== null && "notInSources" in channel && channel.notInSources;
  const text = failure
    ? { ...FAILURES[failure], message: failureMessage(failure, detail) }
    : {
        message: error ?? "This stream can't be played.",
        advice: "",
        actions: ["close"] as FailureAction[],
      };

  async function checkAgain() {
    if (!channel) return;
    setChecking(true);
    setChecked("Checking…");
    try {
      // A health check only: playback itself never changes health (FR-017).
      const d = await checkChannel(channel.id);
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
      const when = d.lastCheckedAt ? relativeTime(d.lastCheckedAt) : "just now";
      setChecked(`Checked ${when}: ${healthLabel(d.healthStatus, d.cannotPlay)}`);
    } catch (e: unknown) {
      setChecked(errorMessage(e));
    } finally {
      setChecking(false);
    }
  }

  const run: Record<FailureAction, () => void> = {
    try: () => void retry(),
    check: () => void checkAgain(),
    close,
  };

  return (
    <div className="max-w-md rounded-lg bg-neutral-900/95 p-6 text-center shadow-xl">
      <div role="alert">
        <p className="font-semibold">{text.message}</p>
        {text.advice && <p className="mt-2 text-sm text-white/80">{text.advice}</p>}
      </div>
      <div className="mt-4 flex flex-wrap justify-center gap-2">
        {actionsFor(text.actions, notInSources).map((action, i) => (
          <button
            key={action}
            ref={i === 0 ? firstAction : undefined}
            type="button"
            className={panelButton}
            disabled={action === "check" && checking}
            onClick={run[action]}
          >
            {ACTION_LABEL[action]}
          </button>
        ))}
      </div>
      <p role="status" className="mt-3 min-h-5 text-sm text-white/80">
        {checked}
      </p>
    </div>
  );
}

export function PlayerView() {
  const s = usePlayerStore();
  const live = useScanStore((st) => st.live);
  const reducedMotion = useReducedMotion();
  const videoRef = useRef<HTMLVideoElement>(null);
  const playPauseRef = useRef<HTMLButtonElement>(null);
  const [controlsShown, setControlsShown] = useState(true);
  const [focusInControls, setFocusInControls] = useState(false);
  /** The Add to playlist menu or its dialog is open: the controls stay. */
  const [menuOpen, setMenuOpen] = useState(false);
  const hideTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const open = s.status !== "idle";
  const name = s.channel?.name ?? "";
  const channelHealth = s.channel && "healthStatus" in s.channel ? s.channel : null;
  const liveHealth = channelHealth ? live.get(channelHealth.id) : undefined;
  const health = liveHealth?.health ?? channelHealth?.healthStatus;
  const checkedAt = liveHealth?.lastCheckedAt ?? channelHealth?.lastCheckedAt ?? null;
  const cannotPlay = liveCannotPlay(liveHealth, channelHealth?.cannotPlay);
  const canAdd = channelHealth !== null && !channelHealth.notInSources;

  // The engine follows the session: a new `src` replaces it, closing destroys it.
  // A reconnect bumps `attempt`, which loads the session again from the live edge.
  const { src, kind, attempt, markPlaying, engineFailed, setSoundOnly, stall } = s;
  const engineRef = useRef<Engine | null>(null);
  useEffect(() => {
    const video = videoRef.current;
    if (!open || !video || !src || !kind) return;
    const engine = attachEngine(video, kind, src, {
      onFirstFrame: markPlaying,
      onFatal: engineFailed,
      onSoundOnly: setSoundOnly,
    });
    engineRef.current = engine;
    return () => {
      engineRef.current = null;
      engine.destroy();
    };
  }, [open, src, kind, attempt, markPlaying, engineFailed, setSoundOnly]);

  // Stall watchdog (research.md R9): playing, yet the position has not moved for 8 s.
  const watching = s.status === "playing" || s.status === "reconnecting";
  useEffect(() => {
    const video = videoRef.current;
    if (!video || !watching) return;
    let last = video.currentTime;
    let since = Date.now();
    const timer = setInterval(() => {
      if (video.currentTime !== last) {
        last = video.currentTime;
        since = Date.now();
      } else if (Date.now() - since >= STALL_MS) {
        since = Date.now();
        stall();
      }
    }, 1000);
    return () => clearInterval(timer);
  }, [watching, attempt, stall]);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    if (s.status === "paused") video.pause();
    else if (s.status === "playing" && video.paused) {
      // A live transport stream or radio resumes at the live edge (specs/010 FR-005).
      if (engineRef.current) engineRef.current.resume();
      else void video.play().catch(() => {});
    }
  }, [s.status]);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    video.volume = s.volume / 100;
    video.muted = s.muted;
  }, [s.volume, s.muted, src]);

  // Controls stay while paused, starting, failed or focused; otherwise they hide.
  const canHide = s.status === "playing" && !focusInControls && !menuOpen;
  const showControls = useCallback(() => {
    setControlsShown(true);
    if (hideTimer.current) clearTimeout(hideTimer.current);
    hideTimer.current = setTimeout(() => setControlsShown(false), CONTROLS_HIDE_MS);
  }, []);
  useEffect(() => {
    if (!canHide) {
      if (hideTimer.current) clearTimeout(hideTimer.current);
      setControlsShown(true);
    } else {
      showControls();
    }
  }, [canHide, showControls]);
  useEffect(
    () => () => {
      if (hideTimer.current) clearTimeout(hideTimer.current);
    },
    [],
  );
  const visible = controlsShown || !canHide;

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    showControls();
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const target = e.target as HTMLElement;
    const onButton = target.tagName === "BUTTON";
    const onSlider = target instanceof HTMLInputElement && target.type === "range";
    switch (e.key) {
      case " ":
        if (onButton) return; // Space activates the focused button.
        e.preventDefault();
        s.togglePause();
        break;
      case "k":
      case "K":
        e.preventDefault();
        s.togglePause();
        break;
      case "m":
      case "M":
        e.preventDefault();
        s.toggleMute();
        break;
      case "ArrowUp":
      case "ArrowDown":
        if (onSlider) return; // The slider handles its own arrows.
        e.preventDefault();
        s.changeVolume(e.key === "ArrowUp" ? 10 : -10);
        break;
      case "f":
      case "F":
        e.preventDefault();
        s.setFullscreen(!s.fullscreen);
        break;
    }
  }

  const paused = s.status === "paused";
  const fade = reducedMotion ? "" : "transition-opacity duration-200";
  const hidden = visible ? "opacity-100" : "pointer-events-none opacity-0";
  const barFocus = {
    onFocus: (e: { target: EventTarget }) => setFocusInControls(focusVisible(e.target)),
    onBlur: () => setFocusInControls(false),
  };
  const statusText =
    s.status === "starting" ? "Starting…" : s.status === "reconnecting" ? "Reconnecting…" : "";

  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && s.close()}>
      <Dialog.Portal>
        <Dialog.Content
          aria-describedby={undefined}
          data-testid="player"
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            playPauseRef.current?.focus();
          }}
          onCloseAutoFocus={(e) => e.preventDefault()}
          onEscapeKeyDown={(e) => {
            // Escape leaves full screen first; outside full screen it closes the player.
            if (s.fullscreen) {
              e.preventDefault();
              s.setFullscreen(false);
            }
          }}
          onKeyDown={onKeyDown}
          onPointerMove={showControls}
          className={`fixed inset-0 z-50 bg-black text-white ${visible ? "" : "cursor-none"}`}
        >
          <Dialog.Title className="sr-only">Player: {name}</Dialog.Title>
          {/* Live channels carry no caption tracks StreamShelf could offer: subtitles are out of
              scope for this phase (spec.md "Live only"). */}
          {/* eslint-disable-next-line jsx-a11y/media-has-caption */}
          <video
            ref={videoRef}
            className="absolute inset-0 h-full w-full object-contain"
            playsInline
            aria-hidden="true"
            data-testid="player-video"
          />

          {/* 010 research.md R6: the picture plays; the note never blocks the controls. It sits
              below the top bar (about 56 px), not over the channel's name and label (T6). */}
          {s.soundNote && s.status !== "failed" && (
            <div
              role="status"
              aria-live="polite"
              className="absolute left-1/2 top-16 z-10 flex max-w-[90%] -translate-x-1/2 items-center gap-3 rounded-md bg-neutral-900/90 px-4 py-2 text-sm forced-colors:border forced-colors:border-[CanvasText]"
            >
              <p>The sound uses {s.soundNote}, which StreamShelf can&apos;t play.</p>
              <button type="button" className={panelButton} onClick={s.dismissSoundNote}>
                Dismiss
              </button>
            </div>
          )}

          {/* 010 research.md R6: radio streams are sound only from the start. */}
          {(s.soundOnly || s.kind === "live_audio") && s.status !== "failed" && (
            <div className="absolute inset-0 flex items-center justify-center bg-neutral-900">
              {/* Above the spinner while it shows, so the two never overlap (T6). */}
              <p
                className={`text-lg ${s.status === "starting" || s.status === "reconnecting" ? "-translate-y-16" : ""}`}
              >
                Sound only
              </p>
            </div>
          )}

          <div className="absolute inset-0 flex items-center justify-center">
            {(s.status === "starting" || s.status === "reconnecting") && (
              <div className="flex flex-col items-center gap-3">
                <Loader2
                  aria-hidden="true"
                  data-testid="player-spinner"
                  className={`h-10 w-10 ${reducedMotion ? "" : "animate-spin"}`}
                />
                <p aria-hidden="true">{statusText}</p>
              </div>
            )}
            {s.status === "failed" && <FailurePanel />}
          </div>
          <p role="status" aria-live="polite" className="sr-only">
            {statusText}
          </p>

          <div
            {...barFocus}
            data-testid="player-top"
            className={`absolute inset-x-0 top-0 flex items-center gap-3 bg-gradient-to-b from-black/80 to-transparent px-4 py-3 ${fade} ${hidden}`}
          >
            <button
              type="button"
              aria-label="Close player"
              className={controlButton}
              onClick={s.close}
            >
              <ArrowLeft aria-hidden="true" className="h-5 w-5" />
            </button>
            <span dir="auto" className="min-w-0 truncate text-lg font-semibold">
              {name}
            </span>
            {channelHealth?.notInSources ? (
              <span className="inline-flex shrink-0 items-center gap-1 rounded border border-white/70 px-1.5 py-0.5 text-xs leading-none text-white">
                <CloudOff aria-hidden="true" className="h-3.5 w-3.5" />
                Not in your sources
              </span>
            ) : (
              health && (
                <span className="flex items-center gap-2 text-sm text-white/80">
                  <HealthChip status={health} cannotPlay={cannotPlay} />
                  {checkedAt && <CheckedAgo at={checkedAt} />}
                </span>
              )
            )}
            {/* 009 G6: below 768 CSS px (200% text on the smallest window) the bar has no room;
                the channel's details keep the full guide. The name keeps priority. */}
            {channelHealth && !channelHealth.notInSources && (
              <NowCompact
                channelId={channelHealth.id}
                className="hidden shrink-[3] text-white/80 md:block"
              />
            )}
            {/* An entry that is not in your sources has no channel to add (contracts/ui.md
                "Player"). */}
            {canAdd && (
              <span className="ml-auto">
                <AddToPlaylistMenu
                  channelId={channelHealth.id}
                  iconOnly
                  className={controlButton}
                  onOpenChange={setMenuOpen}
                />
              </span>
            )}
            {(s.kind === "hls" || s.kind === "live_ts" || s.kind === "live_audio") && (
              <span
                className={`${canAdd ? "" : "ml-auto "}rounded border border-white/70 px-1.5 py-0.5 text-xs font-bold tracking-wide`}
              >
                LIVE
              </span>
            )}
          </div>

          <div
            {...barFocus}
            data-testid="player-controls"
            className={`absolute inset-x-0 bottom-0 flex items-center gap-2 bg-gradient-to-t from-black/80 to-transparent px-4 py-3 ${fade} ${hidden}`}
          >
            <button
              ref={playPauseRef}
              type="button"
              aria-label={paused ? "Play" : "Pause"}
              className={controlButton}
              onClick={s.togglePause}
            >
              {paused ? (
                <Play aria-hidden="true" className="h-5 w-5" />
              ) : (
                <Pause aria-hidden="true" className="h-5 w-5" />
              )}
            </button>
            <button
              type="button"
              aria-label={s.muted ? "Unmute" : "Mute"}
              className={controlButton}
              onClick={s.toggleMute}
            >
              {s.muted ? (
                <VolumeX aria-hidden="true" className="h-5 w-5" />
              ) : (
                <Volume2 aria-hidden="true" className="h-5 w-5" />
              )}
            </button>
            <input
              type="range"
              min={0}
              max={100}
              step={5}
              value={s.volume}
              aria-label="Volume"
              aria-valuetext={`${s.volume} %`}
              onChange={(e) => s.setVolume(Number(e.target.value))}
              className="w-32 accent-white"
            />
            {/* The number on screen (O1); screen readers hear it through aria-valuetext. */}
            <span
              aria-hidden="true"
              className="w-11 text-sm tabular-nums"
              data-testid="volume-value"
            >
              {s.volume} %
            </span>
            <button
              type="button"
              className={controlButton}
              onClick={() => s.setFullscreen(!s.fullscreen)}
            >
              {s.fullscreen ? (
                <Minimize aria-hidden="true" className="h-5 w-5" />
              ) : (
                <Maximize aria-hidden="true" className="h-5 w-5" />
              )}
              {s.fullscreen ? "Exit full screen" : "Full screen"}
            </button>
            <span className="ml-auto flex min-w-0 justify-end">
              {channelHealth && !channelHealth.notInSources && (
                <NextLine channelId={channelHealth.id} className="hidden text-white/80 md:block" />
              )}
            </span>
            <button type="button" className={controlButton} onClick={s.close}>
              <X aria-hidden="true" className="h-5 w-5" />
              Close
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

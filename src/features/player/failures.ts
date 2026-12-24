// Playback error texts and actions (specs/005-channel-playback contracts/ui.md "Playback
// errors"). The table there is the authority for which actions each reason offers (FR-009).
import type { PlaybackFailure } from "../../lib/tauri";

export type FailureAction = "try" | "check" | "close";

export const ACTION_LABEL: Record<FailureAction, string> = {
  try: "Try again",
  check: "Check again",
  close: "Close",
};

export const FAILURES: Record<
  PlaybackFailure,
  { message: string; advice: string; actions: FailureAction[] }
> = {
  unsupported: {
    message: "This stream's format isn't supported.",
    advice: "StreamShelf can play HLS streams, MPEG-TS streams and common MP4 or WebM video.",
    actions: ["check", "close"],
  },
  // 010 (research.md R7). The player names the format from `detail` (see `failureMessage`).
  unsupported_video: {
    message: "This channel uses a video format StreamShelf can't play.",
    advice: "StreamShelf can play H.264 video with AAC or MP3 sound.",
    actions: ["check", "close"],
  },
  protected: {
    message: "This stream is protected and can't be played in StreamShelf.",
    advice: "Protected (DRM) streams need the broadcaster's own app.",
    actions: ["close"],
  },
  refused: {
    message: "The stream's server refused to play it.",
    advice: "It may be limited to some countries or need a subscription.",
    actions: ["try", "check", "close"],
  },
  not_found: {
    message: "The stream wasn't found on its server.",
    advice: "The channel may have moved. Checking it updates its status.",
    actions: ["try", "check", "close"],
  },
  blocked_address: {
    message: "This stream is on a local network address, so it can't be played.",
    advice: "StreamShelf only plays streams from public internet addresses.",
    actions: ["close"],
  },
  unreachable: {
    message: "The stream couldn't be reached.",
    advice: "Check the address in the source, or your internet connection.",
    actions: ["try", "check", "close"],
  },
  no_answer: {
    message: "The stream's server didn't answer in time.",
    advice: "It may be busy or down. Try again in a moment.",
    actions: ["try", "check", "close"],
  },
  stream_stopped: {
    message: "The stream stopped.",
    advice: "StreamShelf tried to reconnect once.",
    actions: ["try", "check", "close"],
  },
  offline: {
    message: "No internet connection.",
    advice: "Check your connection, then try again. The channel's status was not changed.",
    actions: ["try", "close"],
  },
};

/** The actions to offer: without Check again for a playlist entry that is not in your
 *  sources, which has no channel to store a result on (specs/006 research.md R12). */
export const actionsFor = (actions: FailureAction[], notInSources: boolean): FailureAction[] =>
  notInSources ? actions.filter((a) => a !== "check") : actions;

/** The message for a failure; `unsupported_video` names the format when the backend gave it
 *  (specs/010 contracts/ui.md "Player"). */
export const failureMessage = (failure: PlaybackFailure, detail: string | null): string =>
  failure === "unsupported_video" && detail
    ? `This channel uses ${detail}, which StreamShelf can't play.`
    : FAILURES[failure].message;

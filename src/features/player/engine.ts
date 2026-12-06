// The media engine behind the player (specs/005-channel-playback research.md R1, R9): hls.js
// on Media Source Extensions for HLS, the native <video> element for progressive MP4 and
// WebM. Every URL it loads is a stream-scheme URL from the gateway; it never sees a stream
// address. Tests mock this module (jsdom has no media pipeline).
import Hls, { ErrorDetails, type LoadPolicy } from "hls.js";
import type { PlaybackKind } from "../../lib/tauri";

/** What a fatal engine error suggests; the backend's recorded reason wins when it has one. */
export type EngineFailureHint = "unsupported" | "network" | "media";

export type EngineCallbacks = {
  /** The first frame (or first audio) is playing. */
  onFirstFrame: () => void;
  /** Playback cannot continue without help. */
  onFatal: (hint: EngineFailureHint) => void;
  /** The stream has sound but no picture. */
  onSoundOnly: (soundOnly: boolean) => void;
};

export type Engine = {
  destroy: () => void;
};

/** Two retries per playlist, key or fragment, so a failure shows within the 15 s limit (R9). */
function policy(timeoutMs: number): LoadPolicy {
  const retry = { maxNumRetry: 2, retryDelayMs: 500, maxRetryDelayMs: 2000 };
  return {
    default: {
      maxTimeToFirstByteMs: timeoutMs,
      maxLoadTimeMs: timeoutMs * 2,
      timeoutRetry: retry,
      errorRetry: retry,
    },
  };
}

const UNSUPPORTED_DETAILS = new Set<string>([
  ErrorDetails.MANIFEST_INCOMPATIBLE_CODECS_ERROR,
  ErrorDetails.BUFFER_ADD_CODEC_ERROR,
  ErrorDetails.BUFFER_INCOMPATIBLE_CODECS_ERROR,
]);

/** Load `src` into `video` and report what happens. */
export function attachEngine(
  video: HTMLVideoElement,
  kind: PlaybackKind,
  src: string,
  callbacks: EngineCallbacks,
): Engine {
  let started = false;
  const onPlaying = () => {
    if (started) return;
    started = true;
    callbacks.onFirstFrame();
  };
  const onMetadata = () => callbacks.onSoundOnly(video.videoWidth === 0);
  const onVideoError = () => {
    const code = video.error?.code;
    callbacks.onFatal(
      code === MediaError.MEDIA_ERR_SRC_NOT_SUPPORTED || code === MediaError.MEDIA_ERR_DECODE
        ? "unsupported"
        : "network",
    );
  };
  video.addEventListener("playing", onPlaying);
  video.addEventListener("loadedmetadata", onMetadata);

  let hls: Hls | null = null;
  if (kind === "hls" && Hls.isSupported()) {
    hls = new Hls({
      enableWorker: true,
      lowLatencyMode: false,
      manifestLoadPolicy: policy(10_000),
      playlistLoadPolicy: policy(10_000),
      keyLoadPolicy: policy(8_000),
      fragLoadPolicy: policy(20_000),
    });
    hls.on(Hls.Events.ERROR, (_event, data) => {
      if (!data.fatal) return;
      if (UNSUPPORTED_DETAILS.has(data.details)) callbacks.onFatal("unsupported");
      else if (data.type === Hls.ErrorTypes.MEDIA_ERROR) callbacks.onFatal("media");
      else callbacks.onFatal("network");
    });
    hls.loadSource(src);
    hls.attachMedia(video);
  } else if (kind === "hls" && !video.canPlayType("application/vnd.apple.mpegurl")) {
    // No Media Source Extensions and no native HLS: nothing can play it.
    queueMicrotask(() => callbacks.onFatal("unsupported"));
  } else {
    video.addEventListener("error", onVideoError);
    video.src = src;
  }
  void video.play().catch(() => {
    // Autoplay refused or the source failed; errors arrive through the events above.
  });

  return {
    destroy() {
      video.removeEventListener("playing", onPlaying);
      video.removeEventListener("loadedmetadata", onMetadata);
      video.removeEventListener("error", onVideoError);
      hls?.destroy();
      hls = null;
      video.pause();
      video.removeAttribute("src");
      video.load();
    },
  };
}

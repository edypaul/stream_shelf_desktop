// The media engine behind the player (specs/005-channel-playback research.md R1, R9): hls.js
// on Media Source Extensions for HLS and for the live playlists the gateway builds from
// transport streams and radio (specs/010 research.md R1, R6), the native <video> element for
// progressive MP4 and WebM. Every URL it loads is a stream-scheme URL from the gateway; it never sees a stream
// address. Tests mock this module (jsdom has no media pipeline). hls.js is loaded on first
// use, so it stays out of the app's main bundle.
import type Hls from "hls.js";
import type { LoadPolicy } from "hls.js";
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
  /** Play again after a pause: live transport streams and radio jump to the live edge
   *  (specs/010 FR-005); other kinds go on where they paused. */
  resume: () => void;
};

/** Kinds served as a live playlist built by the gateway (specs/010 research.md R6). */
const isGatewayLive = (kind: PlaybackKind) => kind === "live_ts" || kind === "live_audio";

/** Live settings for gateway playlists: start two segments from the edge, keep little behind
 *  and ahead (specs/010 research.md R6). */
/** StreamShelf's own live playlists answer once the first segment is cut, which can take up to
 *  15 s (`FIRST_SEGMENT_WAIT`), so the first playlist request waits a little longer than that. */
const LIVE_CONFIG = {
  liveSyncDurationCount: 2,
  backBufferLength: 10,
  maxBufferLength: 20,
  manifestLoadPolicy: policy(16_000),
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

/** hls.js error details that mean the stream's codecs cannot play here. */
const UNSUPPORTED_DETAILS = new Set<string>([
  "manifestIncompatibleCodecsError",
  "bufferAddCodecError",
  "bufferIncompatibleCodecsError",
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
  let destroyed = false;
  const play = () =>
    void video.play().catch(() => {
      // Autoplay refused or the source failed; errors arrive through the events above.
    });
  const playNatively = () => {
    video.addEventListener("error", onVideoError);
    video.src = src;
    play();
  };

  if (kind === "hls" || isGatewayLive(kind)) {
    import("hls.js").then(
      ({ default: HlsJs }) => {
        if (destroyed) return;
        if (!HlsJs.isSupported()) {
          // No Media Source Extensions: native HLS, or nothing can play it.
          if (video.canPlayType("application/vnd.apple.mpegurl")) playNatively();
          else callbacks.onFatal("unsupported");
          return;
        }
        const instance = new HlsJs({
          enableWorker: true,
          lowLatencyMode: false,
          manifestLoadPolicy: policy(10_000),
          playlistLoadPolicy: policy(10_000),
          keyLoadPolicy: policy(8_000),
          fragLoadPolicy: policy(20_000),
          ...(isGatewayLive(kind) ? LIVE_CONFIG : {}),
        });
        instance.on(HlsJs.Events.ERROR, (_event, data) => {
          if (!data.fatal) return;
          if (UNSUPPORTED_DETAILS.has(data.details)) callbacks.onFatal("unsupported");
          else if (data.type === HlsJs.ErrorTypes.MEDIA_ERROR) callbacks.onFatal("media");
          else callbacks.onFatal("network");
        });
        instance.loadSource(src);
        instance.attachMedia(video);
        hls = instance;
        play();
      },
      () => {
        // The player code itself failed to load.
        if (!destroyed) callbacks.onFatal("unsupported");
      },
    );
  } else {
    playNatively();
  }

  return {
    resume() {
      const edge = isGatewayLive(kind) ? hls?.liveSyncPosition : null;
      if (typeof edge === "number" && Number.isFinite(edge)) video.currentTime = edge;
      play();
    },
    destroy() {
      destroyed = true;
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

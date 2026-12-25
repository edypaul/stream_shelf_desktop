// 010 T011: the engine plays live transport streams and radio through hls.js with live
// settings, and resumes at the live edge (research.md R6, FR-005). hls.js is mocked: jsdom
// has no media pipeline.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { attachEngine, type EngineCallbacks } from "./engine";

const hls = vi.hoisted(() => ({
  instances: [] as {
    config: Record<string, unknown>;
    loadSource: ReturnType<typeof vi.fn>;
    attachMedia: ReturnType<typeof vi.fn>;
    destroy: ReturnType<typeof vi.fn>;
    liveSyncPosition: number | null;
  }[],
}));

vi.mock("hls.js", () => {
  class FakeHls {
    static isSupported = () => true;
    static Events = { ERROR: "hlsError" };
    static ErrorTypes = { MEDIA_ERROR: "mediaError" };
    config: Record<string, unknown>;
    loadSource = vi.fn();
    attachMedia = vi.fn();
    destroy = vi.fn();
    on = vi.fn();
    liveSyncPosition: number | null = 42;
    constructor(config: Record<string, unknown>) {
      this.config = config;
      hls.instances.push(this);
    }
  }
  return { default: FakeHls };
});

const callbacks = (): EngineCallbacks => ({
  onFirstFrame: vi.fn(),
  onFatal: vi.fn(),
  onSoundOnly: vi.fn(),
});

function video() {
  const v = document.createElement("video");
  v.play = vi.fn(() => Promise.resolve());
  v.pause = vi.fn();
  v.load = vi.fn();
  return v;
}

const loaded = () => vi.waitFor(() => expect(hls.instances).toHaveLength(1));

describe("attachEngine", () => {
  beforeEach(() => {
    hls.instances = [];
  });
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it.each(["live_ts", "live_audio"] as const)(
    "plays %s through hls.js with live settings",
    async (kind) => {
      const v = video();
      const engine = attachEngine(v, kind, "http://stream.localhost/s/0", callbacks());
      await loaded();
      const [instance] = hls.instances;
      expect(instance.loadSource).toHaveBeenCalledWith("http://stream.localhost/s/0");
      expect(instance.attachMedia).toHaveBeenCalledWith(v);
      expect(instance.config).toMatchObject({
        liveSyncDurationCount: 2,
        backBufferLength: 10,
        maxBufferLength: 20,
      });
      // The first playlist waits up to 15 s for the first segment (FIRST_SEGMENT_WAIT).
      expect(instance.config).toHaveProperty(
        "manifestLoadPolicy.default.maxTimeToFirstByteMs",
        16_000,
      );
      engine.destroy();
      expect(instance.destroy).toHaveBeenCalled();
    },
  );

  it("keeps the HLS settings as they were", async () => {
    attachEngine(video(), "hls", "http://stream.localhost/s/0", callbacks());
    await loaded();
    expect(hls.instances[0].config).not.toHaveProperty("backBufferLength");
    expect(hls.instances[0].config).not.toHaveProperty("liveSyncDurationCount");
    expect(hls.instances[0].config).toHaveProperty(
      "manifestLoadPolicy.default.maxTimeToFirstByteMs",
      10_000,
    );
  });

  it("resumes a live transport stream at the live edge", async () => {
    const v = video();
    const engine = attachEngine(v, "live_ts", "http://stream.localhost/s/0", callbacks());
    await loaded();
    v.currentTime = 5;
    engine.resume();
    expect(v.currentTime).toBe(42);
    expect(v.play).toHaveBeenCalled();
  });

  it("resumes other kinds where they paused", async () => {
    const v = video();
    const engine = attachEngine(v, "hls", "http://stream.localhost/s/0", callbacks());
    await loaded();
    v.currentTime = 5;
    engine.resume();
    expect(v.currentTime).toBe(5);
    expect(v.play).toHaveBeenCalled();
  });
});

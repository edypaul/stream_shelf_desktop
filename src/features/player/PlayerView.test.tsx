// 005 T020 — the player view (contracts/ui.md "Player view" and "Player keyboard").
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PlaybackStart, PlayerChannel, Settings } from "../../lib/tauri";
import { initialScanState, useScanStore } from "../../stores/scanStore";
import { initialSettingsState, useSettingsStore } from "../../stores/settingsStore";
import { renderRoute } from "../../test/renderRoute";
import { NOW, SETTINGS, called, lastCall, mockSourcesBackend } from "../../test/sourcesBackend";
import type { EngineCallbacks } from "./engine";
import { CONTROLS_HIDE_MS, PlayerView } from "./PlayerView";
import { VOLUME_SAVE_DELAY_MS, resetPlayerStore, usePlayerStore } from "./playerStore";

const engine = vi.hoisted(() => ({
  attached: [] as { kind: string; src: string; callbacks: EngineCallbacks }[],
  destroyed: 0,
}));
vi.mock("./engine", () => ({
  attachEngine: (
    _video: HTMLVideoElement,
    kind: string,
    src: string,
    callbacks: EngineCallbacks,
  ) => {
    engine.attached.push({ kind, src, callbacks });
    return { destroy: () => engine.destroyed++ };
  },
}));
const lastEngine = () => engine.attached[engine.attached.length - 1];

const EURONEWS: PlayerChannel = {
  id: "ch_1",
  name: "Euronews",
  healthStatus: "healthy",
  lastCheckedAt: NOW,
  healthReason: null,
  hasLogo: false,
};
const ready = (channel: PlayerChannel, kind: "hls" | "progressive" = "hls"): PlaybackStart => ({
  status: "ready",
  sessionId: `session_${channel.id}`,
  kind,
  src: `http://stream.localhost/session_${channel.id}/0`,
  channel,
});

function backend(kind: "hls" | "progressive" = "hls") {
  let settings: Settings = { ...SETTINGS };
  return mockSourcesBackend({
    get_settings: () => settings,
    update_settings: (a) => {
      settings = { ...settings, ...(a.patch as Partial<Settings>) };
      return settings;
    },
    start_playback: (a) =>
      ready({ ...EURONEWS, id: a.channelId as string, name: `Channel ${a.channelId}` }, kind),
  });
}

/** An opener button and the player, as the detail panel uses them. */
function renderPlayer() {
  const user = userEvent.setup();
  render(
    <>
      {["ch_1", "ch_2"].map((id) => (
        <button
          key={id}
          type="button"
          onClick={(e) =>
            void usePlayerStore.getState().play({ id, name: `Channel ${id}` }, e.currentTarget)
          }
        >
          Play {id}
        </button>
      ))}
      <PlayerView />
    </>,
  );
  return { user };
}

async function open(user: ReturnType<typeof userEvent.setup>, id = "ch_1") {
  await user.click(screen.getByRole("button", { name: `Play ${id}` }));
  const dialog = await screen.findByRole("dialog", { name: `Player: Channel ${id}` });
  await waitFor(() => expect(lastEngine()?.src).toContain(`session_${id}`));
  return dialog;
}

/** The engine reports the first frame. */
const firstFrame = () => act(() => lastEngine().callbacks.onFirstFrame());

const controls = () => screen.getByTestId("player-controls");

function mockReducedMotion(reduce: boolean) {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: reduce && query.includes("reduce"),
    media: query,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
}

describe("PlayerView", () => {
  beforeEach(() => {
    engine.attached = [];
    engine.destroyed = 0;
    resetPlayerStore();
    useSettingsStore.setState({ ...initialSettingsState });
    useScanStore.setState(initialScanState);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("opens a named dialog with health, LIVE and focus on Pause", async () => {
    const calls = backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    expect(called(calls, "start_playback")[0].args).toEqual({ channelId: "ch_1" });
    expect(lastEngine()).toMatchObject({
      kind: "hls",
      src: "http://stream.localhost/session_ch_1/0",
    });
    expect(within(dialog).getByText("Working", { selector: "[data-health]" })).toBeVisible();
    expect(within(dialog).getByText(/^Checked /)).toBeInTheDocument();
    expect(within(dialog).getByText("LIVE")).toBeVisible();
    expect(within(dialog).getByText("Channel ch_1")).toHaveAttribute("dir", "auto");
    expect(within(dialog).getByRole("button", { name: "Pause" })).toHaveFocus();
  });

  it("has no LIVE badge for a progressive file", async () => {
    backend("progressive");
    const { user } = renderPlayer();
    const dialog = await open(user);
    expect(within(dialog).queryByText("LIVE")).toBeNull();
  });

  it("shows Starting… until the first frame", async () => {
    backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    expect(within(dialog).getByRole("status")).toHaveTextContent("Starting…");
    expect(within(dialog).getByTestId("player-spinner")).toHaveClass("animate-spin");
    await firstFrame();
    expect(within(dialog).getByRole("status")).toHaveTextContent("");
    expect(within(dialog).queryByTestId("player-spinner")).toBeNull();
  });

  it("Pause, Mute and the volume slider work", async () => {
    backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    await firstFrame();
    await user.click(within(dialog).getByRole("button", { name: "Pause" }));
    expect(usePlayerStore.getState().status).toBe("paused");
    await user.click(within(dialog).getByRole("button", { name: "Play" }));
    expect(usePlayerStore.getState().status).toBe("playing");

    await user.click(within(dialog).getByRole("button", { name: "Mute" }));
    expect(within(dialog).getByRole("button", { name: "Unmute" })).toBeInTheDocument();
    const video = screen.getByTestId<HTMLVideoElement>("player-video");
    expect(video.muted).toBe(true);

    const slider = within(dialog).getByRole("slider", { name: "Volume" });
    expect(slider).toHaveAttribute("aria-valuetext", "100 %");
    // jsdom does not move range inputs on arrow keys; a change event stands in.
    fireEvent.change(slider, { target: { value: "90" } });
    expect(slider).toHaveAttribute("aria-valuetext", "90 %");
    expect(video.volume).toBeCloseTo(0.9);
    // Changing the volume unmutes.
    expect(video.muted).toBe(false);
  });

  it("saves volume and mute, and reuses them for the next channel", async () => {
    const calls = backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    await user.click(within(dialog).getByRole("button", { name: "Pause" }));
    await user.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}m");
    await waitFor(
      () =>
        expect(lastCall(calls, "update_settings")?.args).toEqual({
          patch: { playerVolume: 70, playerMuted: true },
        }),
      { timeout: VOLUME_SAVE_DELAY_MS + 1000 },
    );
    expect(called(calls, "update_settings")).toHaveLength(1);

    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    const next = await open(user, "ch_2");
    expect(within(next).getByRole("slider", { name: "Volume" })).toHaveAttribute(
      "aria-valuetext",
      "70 %",
    );
    expect(within(next).getByRole("button", { name: "Unmute" })).toBeInTheDocument();
  });

  it("Space, K, M, Up, Down and F act on the player", async () => {
    const calls = backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    await firstFrame();
    // Space on a button presses it (here: Pause), as everywhere else.
    await user.keyboard(" ");
    expect(usePlayerStore.getState().status).toBe("paused");
    await user.keyboard("k");
    expect(usePlayerStore.getState().status).toBe("playing");
    // Space away from a button toggles too.
    act(() => dialog.focus());
    await user.keyboard(" ");
    expect(usePlayerStore.getState().status).toBe("paused");

    await user.keyboard("m");
    expect(usePlayerStore.getState().muted).toBe(true);
    await user.keyboard("M");
    expect(usePlayerStore.getState().muted).toBe(false);
    await user.keyboard("{ArrowDown}{ArrowDown}{ArrowUp}");
    expect(usePlayerStore.getState().volume).toBe(90);

    await user.keyboard("f");
    expect(lastCall(calls, "set_player_fullscreen")?.args).toEqual({ on: true });
    expect(within(dialog).getByRole("button", { name: "Exit full screen" })).toBeInTheDocument();
    await user.keyboard("F");
    expect(lastCall(calls, "set_player_fullscreen")?.args).toEqual({ on: false });
  });

  it("Escape leaves full screen first, then closes", async () => {
    const calls = backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    await user.click(within(dialog).getByRole("button", { name: "Full screen" }));
    expect(lastCall(calls, "set_player_fullscreen")?.args).toEqual({ on: true });
    await user.keyboard("{Escape}");
    expect(lastCall(calls, "set_player_fullscreen")?.args).toEqual({ on: false });
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(lastCall(calls, "stop_playback")?.args).toEqual({ sessionId: "session_ch_1" });
    expect(screen.getByRole("button", { name: "Play ch_1" })).toHaveFocus();
  });

  it("keeps Tab inside the player", async () => {
    backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    for (let i = 0; i < 10; i++) {
      await user.tab();
      expect(dialog).toContainElement(document.activeElement as HTMLElement);
    }
    for (let i = 0; i < 10; i++) {
      await user.tab({ shift: true });
      expect(dialog).toContainElement(document.activeElement as HTMLElement);
    }
  });

  it("closing stops the session, ends the engine and returns focus", async () => {
    const calls = backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    await user.click(within(dialog).getByRole("button", { name: "Close player" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(lastCall(calls, "stop_playback")?.args).toEqual({ sessionId: "session_ch_1" });
    expect(engine.destroyed).toBe(1);
    expect(screen.getByRole("button", { name: "Play ch_1" })).toHaveFocus();
  });

  it("closing while starting stops the start", async () => {
    let finish: (v: PlaybackStart) => void = () => {};
    const calls = mockSourcesBackend({
      start_playback: () => new Promise<PlaybackStart>((r) => (finish = r)),
    });
    const { user } = renderPlayer();
    await user.click(screen.getByRole("button", { name: "Play ch_1" }));
    const dialog = await screen.findByRole("dialog", { name: "Player: Channel ch_1" });
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    expect(lastCall(calls, "stop_playback")?.args).toEqual({ sessionId: null });
    await act(async () => finish(ready(EURONEWS)));
    // The late answer's session is stopped too, and the player stays closed.
    await waitFor(() =>
      expect(lastCall(calls, "stop_playback")?.args).toEqual({ sessionId: "session_ch_1" }),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(engine.attached).toHaveLength(0);
  });

  it("says Sound only when the stream has no picture", async () => {
    backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    act(() => lastEngine().callbacks.onSoundOnly(true));
    expect(within(dialog).getByText("Sound only")).toBeVisible();
  });

  it("hides the controls after 3 s while playing, not while focused or paused", async () => {
    backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    // Keyboard focus on a control keeps them up.
    vi.useFakeTimers();
    await firstFrame();
    act(() => vi.advanceTimersByTime(CONTROLS_HIDE_MS + 100));
    expect(controls()).toHaveClass("opacity-100");

    // Focus away from the controls: they hide after 3 s.
    act(() => dialog.focus());
    act(() => vi.advanceTimersByTime(CONTROLS_HIDE_MS - 100));
    expect(controls()).toHaveClass("opacity-100");
    act(() => vi.advanceTimersByTime(200));
    expect(controls()).toHaveClass("opacity-0");
    expect(screen.getByTestId("player-top")).toHaveClass("opacity-0");
    expect(controls()).toHaveClass("transition-opacity");

    // Pointer movement brings them back.
    act(() => {
      dialog.dispatchEvent(new PointerEvent("pointermove", { bubbles: true }));
    });
    expect(controls()).toHaveClass("opacity-100");

    // Paused: they stay.
    act(() => usePlayerStore.getState().togglePause());
    act(() => vi.advanceTimersByTime(CONTROLS_HIDE_MS * 3));
    expect(controls()).toHaveClass("opacity-100");
  });

  it("makes the page underneath inert", async () => {
    backend();
    renderRoute("/");
    const page = screen.getByTestId("app-page");
    expect(page).not.toHaveAttribute("inert");
    await act(() => usePlayerStore.getState().play({ id: "ch_1", name: "Channel ch_1" }, null));
    expect(await screen.findByRole("dialog", { name: "Player: Channel ch_1" })).toBeVisible();
    expect(page).toHaveAttribute("inert");
    act(() => usePlayerStore.getState().close());
    await waitFor(() => expect(page).not.toHaveAttribute("inert"));
  });

  it("respects reduced motion", async () => {
    mockReducedMotion(true);
    backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    expect(within(dialog).getByTestId("player-spinner")).not.toHaveClass("animate-spin");
    expect(controls()).not.toHaveClass("transition-opacity");
    vi.useFakeTimers();
    await firstFrame();
    act(() => dialog.focus());
    act(() => vi.advanceTimersByTime(CONTROLS_HIDE_MS + 100));
    expect(controls()).toHaveClass("opacity-0");
    expect(controls()).not.toHaveClass("transition-opacity");
  });

  it("updates the health chip from live health events", async () => {
    backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    act(() =>
      useScanStore.setState({
        live: new Map([
          [
            "ch_1",
            {
              channelId: "ch_1",
              health: "unavailable",
              lastCheckedAt: NOW,
              reason: "timeout",
              failureKind: "temporary",
            },
          ],
        ]),
      }),
    );
    expect(within(dialog).getByText("Not working", { selector: "[data-health]" })).toBeVisible();
  });
});

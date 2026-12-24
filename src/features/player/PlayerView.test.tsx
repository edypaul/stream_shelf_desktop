// 005 T020 — the player view (contracts/ui.md "Player view" and "Player keyboard").
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  PlaybackFailure,
  PlaybackKind,
  PlaybackStart,
  PlayerChannel,
  Settings,
} from "../../lib/tauri";
import { initialScanState, useScanStore } from "../../stores/scanStore";
import { initialSettingsState, useSettingsStore } from "../../stores/settingsStore";
import { renderRoute } from "../../test/renderRoute";
import { NOW, SETTINGS, called, lastCall, mockSourcesBackend } from "../../test/sourcesBackend";
import type { EngineCallbacks } from "./engine";
import { FAILURES } from "./failures";
import { CONTROLS_HIDE_MS, PlayerView, STALL_MS } from "./PlayerView";
import {
  START_LIMIT_MS,
  VOLUME_SAVE_DELAY_MS,
  resetPlayerStore,
  usePlayerStore,
} from "./playerStore";

const engine = vi.hoisted(() => ({
  attached: [] as { kind: string; src: string; callbacks: EngineCallbacks }[],
  destroyed: 0,
  resumed: 0,
}));
vi.mock("./engine", () => ({
  attachEngine: (
    _video: HTMLVideoElement,
    kind: string,
    src: string,
    callbacks: EngineCallbacks,
  ) => {
    engine.attached.push({ kind, src, callbacks });
    return { destroy: () => engine.destroyed++, resume: () => engine.resumed++ };
  },
}));
const lastEngine = () => engine.attached[engine.attached.length - 1];

const EURONEWS: PlayerChannel = {
  id: "ch_1",
  name: "Euronews",
  healthStatus: "healthy",
  lastCheckedAt: NOW,
  healthReason: null,
  cannotPlay: null,
  hasLogo: false,
  notInSources: false,
};
const ready = (channel: PlayerChannel, kind: PlaybackKind = "hls"): PlaybackStart => ({
  status: "ready",
  sessionId: `session_${channel.id}`,
  kind,
  src: `http://stream.localhost/session_${channel.id}/0`,
  channel,
  soundNote: null,
});

function backend(
  kind: PlaybackKind = "hls",
  extra: Parameters<typeof mockSourcesBackend>[0] = {},
  soundNote: string | null = null,
  channel: Partial<PlayerChannel> = {},
) {
  let settings: Settings = { ...SETTINGS };
  return mockSourcesBackend({
    ...extra,
    get_settings: () => settings,
    update_settings: (a) => {
      settings = { ...settings, ...(a.patch as Partial<Settings>) };
      return settings;
    },
    start_playback: (a) => ({
      ...ready(
        { ...EURONEWS, id: a.channelId as string, name: `Channel ${a.channelId}`, ...channel },
        kind,
      ),
      soundNote,
    }),
    playlists_for_channel: () => [
      { id: "pl_1", name: "Morning News", contains: false, full: false },
    ],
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

  it("shows Now in the top bar and Next in the control bar (009)", async () => {
    backend("hls", {
      get_now_next: () => ({
        match: "id",
        guideName: "Sample guide",
        now: {
          title: "World Report",
          description: null,
          startAt: "2020-01-01T00:00:00Z",
          endAt: "2099-01-01T00:00:00Z",
        },
        next: {
          title: "Late Film",
          description: null,
          startAt: "2099-01-01T00:00:00Z",
          endAt: null,
        },
      }),
    });
    const { user } = renderPlayer();
    await open(user);
    const now = await within(screen.getByTestId("player-top")).findByText(/^Now: World Report · /);
    expect(now).toHaveAccessibleName(/^Now: World Report, /);
    expect(within(controls()).getByText(/^Next: Late Film · /)).toBeInTheDocument();
  });

  it("shows no guide line for an unmatched channel (009)", async () => {
    backend("hls", {
      get_now_next: () => ({ match: "none", guideName: null, now: null, next: null }),
    });
    const { user } = renderPlayer();
    const dialog = await open(user);
    await waitFor(() => expect(dialog).not.toHaveTextContent(/Now:|Next:/));
  });

  it("records the first frame for Recently Played, once (005 T047)", async () => {
    const calls = backend();
    const { user } = renderPlayer();
    await open(user);
    expect(called(calls, "playback_started")).toHaveLength(0);
    await firstFrame();
    expect(called(calls, "playback_started")).toEqual([
      { cmd: "playback_started", args: { sessionId: "session_ch_1" } },
    ]);
    // Recently Played refreshes on this.
    await waitFor(() => expect(usePlayerStore.getState().historyVersion).toBe(1));
    // A frame after the reconnect is not a new play.
    act(() => usePlayerStore.getState().stall());
    await firstFrame();
    expect(called(calls, "playback_started")).toHaveLength(1);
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
    // Shown as a number too (O1), hidden from screen readers so it is not read twice.
    expect(within(dialog).getByTestId("volume-value")).toHaveTextContent("100 %");
    expect(within(dialog).getByTestId("volume-value")).toHaveAttribute("aria-hidden", "true");
    // jsdom does not move range inputs on arrow keys; a change event stands in.
    fireEvent.change(slider, { target: { value: "90" } });
    expect(slider).toHaveAttribute("aria-valuetext", "90 %");
    expect(within(dialog).getByTestId("volume-value")).toHaveTextContent("90 %");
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
              cannotPlay: null,
            },
          ],
        ]),
      }),
    );
    expect(within(dialog).getByText("Not working", { selector: "[data-health]" })).toBeVisible();
  });

  // 006 T016: Add to playlist in the top bar (contracts/ui.md "Player").
  it("opens Add to playlist without stopping playback or leaving the player", async () => {
    const calls = backend();
    const { user } = renderPlayer();
    const dialog = await open(user);
    await firstFrame();
    const add = within(screen.getByTestId("player-top")).getByRole("button", {
      name: "Add to playlist",
    });
    await user.click(add);
    const menu = await screen.findByRole("menu");
    expect(
      await within(menu).findByRole("menuitemcheckbox", { name: "Morning News" }),
    ).toBeInTheDocument();
    // Player shortcuts do not fire from inside the menu.
    await user.keyboard("m");
    expect(usePlayerStore.getState().muted).toBe(false);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(dialog).toBeInTheDocument();
    expect(add).toHaveFocus();
    expect(usePlayerStore.getState().status).toBe("playing");
    expect(called(calls, "stop_playback")).toHaveLength(0);
  });

  it("offers no Add to playlist for an entry that is not in your sources", async () => {
    mockSourcesBackend({
      start_playback: (a) =>
        ready({ ...EURONEWS, id: a.channelId as string, name: "Saved", notInSources: true }),
    });
    const { user } = renderPlayer();
    await user.click(screen.getByRole("button", { name: "Play ch_1" }));
    await waitFor(() => expect(lastEngine()?.src).toContain("session_ch_1"));
    expect(
      within(screen.getByTestId("player-top")).queryByRole("button", { name: "Add to playlist" }),
    ).toBeNull();
  });

  // 006 T036.
  it("shows Not in your sources instead of health for such an entry", async () => {
    mockSourcesBackend({
      start_playback: (a) =>
        ready({ ...EURONEWS, id: a.channelId as string, name: "Saved", notInSources: true }),
    });
    const { user } = renderPlayer();
    await user.click(screen.getByRole("button", { name: "Play ch_1" }));
    const top = await screen.findByTestId("player-top");
    await waitFor(() => expect(within(top).getByText("Not in your sources")).toBeVisible());
    expect(top.querySelector("[data-health]")).toBeNull();
  });

  it("offers no Check again when such an entry fails", async () => {
    mockSourcesBackend({
      start_playback: (a): PlaybackStart => ({
        status: "failed",
        failure: "no_answer",
        detail: null,
        channel: { ...EURONEWS, id: a.channelId as string, name: "Saved", notInSources: true },
      }),
    });
    const { user } = renderPlayer();
    await user.click(screen.getByRole("button", { name: "Play ch_1" }));
    const dialog = await screen.findByRole("dialog", { name: "Player: Saved" });
    await within(dialog).findByText(FAILURES.no_answer.message);
    expect(within(dialog).getByRole("button", { name: "Try again" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Check again" })).toBeNull();
  });
});

// ---------- 005 T034: errors (US2, contracts/ui.md "Playback errors") ----------

/** contracts/ui.md: message, then exactly these actions. */
const ERRORS: [PlaybackFailure, string, string[]][] = [
  ["unsupported", "This stream's format isn't supported.", ["Check again", "Close"]],
  [
    "unsupported_video",
    "This channel uses a video format StreamShelf can't play.",
    ["Check again", "Close"],
  ],
  ["protected", "This stream is protected and can't be played in StreamShelf.", ["Close"]],
  ["refused", "The stream's server refused to play it.", ["Try again", "Check again", "Close"]],
  ["not_found", "The stream wasn't found on its server.", ["Try again", "Check again", "Close"]],
  [
    "blocked_address",
    "This stream is on a local network address, so it can't be played.",
    ["Close"],
  ],
  ["unreachable", "The stream couldn't be reached.", ["Try again", "Check again", "Close"]],
  [
    "no_answer",
    "The stream's server didn't answer in time.",
    ["Try again", "Check again", "Close"],
  ],
  ["stream_stopped", "The stream stopped.", ["Try again", "Check again", "Close"]],
  ["offline", "No internet connection.", ["Try again", "Close"]],
];

type ErrorBackend = {
  starts?: PlaybackStart[];
  recorded?: PlaybackFailure | null;
};

/** `start_playback` answers `starts` in turn (then ready); `playback_failure` gives `recorded`. */
function errorBackend({ starts = [], recorded = null }: ErrorBackend = {}) {
  const queue = [...starts];
  return mockSourcesBackend({
    start_playback: () => queue.shift() ?? ready({ ...EURONEWS, name: "Channel ch_1" }),
    playback_failure: () => recorded,
    check_channel: (a) => ({
      id: a.channelId,
      healthStatus: "healthy",
      lastCheckedAt: new Date().toISOString(),
      healthReason: null,
      failureKind: null,
    }),
  });
}

const failed = (failure: PlaybackFailure, detail: string | null = null): PlaybackStart => ({
  status: "failed",
  failure,
  detail,
  channel: EURONEWS,
});

/** Open the player through the store, for tests on fake timers. */
async function openDirect() {
  render(<PlayerView />);
  await act(async () => {
    await usePlayerStore.getState().play({ id: "ch_1", name: "Channel ch_1" }, null);
  });
  return screen.getByRole("dialog", { name: "Player: Channel ch_1" });
}

/** Let pending IPC answers arrive. */
const settle = () => act(async () => {});

describe("PlayerView errors", () => {
  beforeEach(() => {
    engine.attached = [];
    engine.destroyed = 0;
    resetPlayerStore();
    useSettingsStore.setState({ ...initialSettingsState });
    useScanStore.setState(initialScanState);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it.each(ERRORS)("%s shows its message, advice and actions", async (failure, message, actions) => {
    errorBackend({ starts: [failed(failure)] });
    const { user } = renderPlayer();
    await user.click(screen.getByRole("button", { name: "Play ch_1" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert).toHaveTextContent(FAILURES[failure].advice);
    const panel = alert.parentElement as HTMLElement;
    const buttons = within(panel).getAllByRole("button");
    expect(buttons.map((b) => b.textContent)).toEqual(actions);
    expect(buttons[0]).toHaveFocus();
    expect(engine.attached).toHaveLength(0);
  });

  it("Try again starts a new session", async () => {
    const calls = errorBackend({ starts: [failed("refused")] });
    const { user } = renderPlayer();
    await user.click(screen.getByRole("button", { name: "Play ch_1" }));
    await user.click(await screen.findByRole("button", { name: "Try again" }));
    await waitFor(() => expect(engine.attached).toHaveLength(1));
    expect(called(calls, "start_playback")).toHaveLength(2);
    expect(screen.queryByRole("alert")).toBeNull();
    // Focus still returns to the first opener.
    await user.click(screen.getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByRole("button", { name: "Play ch_1" })).toHaveFocus();
  });

  it("Check again checks the channel and says the result", async () => {
    const calls = errorBackend({ starts: [failed("not_found")] });
    const { user } = renderPlayer();
    await user.click(screen.getByRole("button", { name: "Play ch_1" }));
    await user.click(await screen.findByRole("button", { name: "Check again" }));
    const alert = screen.getByRole("alert");
    const panel = alert.parentElement as HTMLElement;
    await waitFor(() =>
      expect(within(panel).getByRole("status")).toHaveTextContent("Checked just now: Working"),
    );
    expect(called(calls, "check_channel")[0].args).toEqual({ channelId: "ch_1" });
    // Playback itself is not touched: the failure stays, no new start.
    expect(alert).toHaveTextContent("The stream wasn't found on its server.");
    expect(called(calls, "start_playback")).toHaveLength(1);
  });

  it("no first frame within 15 s is no_answer", async () => {
    vi.useFakeTimers();
    errorBackend();
    await openDirect();
    act(() => vi.advanceTimersByTime(START_LIMIT_MS - 100));
    expect(screen.queryByRole("alert")).toBeNull();
    act(() => vi.advanceTimersByTime(200));
    await settle();
    expect(screen.getByRole("alert")).toHaveTextContent(
      "The stream's server didn't answer in time.",
    );
  });

  it("a stall reconnects once; a second stall is stream_stopped", async () => {
    vi.useFakeTimers();
    const calls = errorBackend();
    const dialog = await openDirect();
    await firstFrame();
    expect(engine.attached).toHaveLength(1);
    act(() => vi.advanceTimersByTime(STALL_MS + 1000));
    expect(usePlayerStore.getState().status).toBe("reconnecting");
    expect(within(dialog).getAllByRole("status")[0]).toHaveTextContent("Reconnecting…");
    expect(engine.attached).toHaveLength(2);
    expect(engine.destroyed).toBe(1);
    await firstFrame();
    expect(usePlayerStore.getState().status).toBe("playing");

    act(() => vi.advanceTimersByTime(STALL_MS + 1000));
    await settle();
    expect(screen.getByRole("alert")).toHaveTextContent("The stream stopped.");
    expect(engine.attached).toHaveLength(2);
    expect(called(calls, "playback_failure")).toHaveLength(1);
  });

  it("a moving picture is not a stall", async () => {
    vi.useFakeTimers();
    errorBackend();
    await openDirect();
    await firstFrame();
    const video = screen.getByTestId<HTMLVideoElement>("player-video");
    let t = 0;
    vi.spyOn(video, "currentTime", "get").mockImplementation(() => t);
    for (let i = 0; i < 30; i++) {
      t += 1;
      act(() => vi.advanceTimersByTime(1000));
    }
    expect(usePlayerStore.getState().status).toBe("playing");
  });

  it("a fatal engine error asks the gateway why", async () => {
    const calls = errorBackend({ recorded: "not_found" });
    const { user } = renderPlayer();
    await open(user);
    act(() => lastEngine().callbacks.onFatal("network"));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The stream wasn't found on its server.",
    );
    expect(called(calls, "playback_failure")[0].args).toEqual({ sessionId: "session_ch_1" });
  });

  it("an unsupported codec needs no question", async () => {
    const calls = errorBackend({ recorded: "not_found" });
    const { user } = renderPlayer();
    await open(user);
    act(() => lastEngine().callbacks.onFatal("unsupported"));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "This stream's format isn't supported.",
    );
    expect(called(calls, "playback_failure")).toHaveLength(0);
  });

  it("a network error mid-stream reconnects first", async () => {
    errorBackend();
    const { user } = renderPlayer();
    await open(user);
    await firstFrame();
    act(() => lastEngine().callbacks.onFatal("network"));
    expect(usePlayerStore.getState().status).toBe("reconnecting");
    await waitFor(() => expect(engine.attached).toHaveLength(2));
    act(() => lastEngine().callbacks.onFatal("network"));
    expect(await screen.findByRole("alert")).toHaveTextContent("The stream stopped.");
  });

  it("no network in the browser is offline", async () => {
    vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
    const calls = errorBackend({ recorded: "not_found" });
    const { user } = renderPlayer();
    await open(user);
    act(() => lastEngine().callbacks.onFatal("network"));
    expect(await screen.findByRole("alert")).toHaveTextContent("No internet connection.");
    expect(called(calls, "playback_failure")).toHaveLength(0);
  });

  it("after the reconnect, a gateway that found no network gives offline", async () => {
    vi.useFakeTimers();
    errorBackend({ recorded: "offline" });
    await openDirect();
    await firstFrame();
    act(() => vi.advanceTimersByTime(STALL_MS + 1000));
    expect(usePlayerStore.getState().status).toBe("reconnecting");
    act(() => vi.advanceTimersByTime(STALL_MS + 1000));
    await settle();
    expect(screen.getByRole("alert")).toHaveTextContent("No internet connection.");
  });
});

// 010 T011: live transport streams play like HLS (research.md R6, FR-005, FR-006, FR-017).
describe("PlayerView live transport streams", () => {
  beforeEach(() => {
    engine.attached = [];
    engine.destroyed = 0;
    engine.resumed = 0;
    resetPlayerStore();
    useSettingsStore.setState({ ...initialSettingsState });
    useScanStore.setState(initialScanState);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("plays live_ts with the LIVE badge and records the first frame", async () => {
    const calls = backend("live_ts");
    const { user } = renderPlayer();
    const dialog = await open(user);
    expect(lastEngine().kind).toBe("live_ts");
    expect(within(dialog).getByText("LIVE")).toBeVisible();
    await firstFrame();
    expect(called(calls, "playback_started")).toHaveLength(1);
  });

  it("Play after Pause returns to the live edge", async () => {
    backend("live_ts");
    const { user } = renderPlayer();
    const dialog = await open(user);
    await firstFrame();
    // jsdom's video never plays, so count from here.
    const before = engine.resumed;
    await user.click(within(dialog).getByRole("button", { name: "Pause" }));
    expect(engine.resumed).toBe(before);
    await user.click(within(dialog).getByRole("button", { name: "Play" }));
    expect(engine.resumed).toBe(before + 1);
  });

  it("shows Sound only for a live_ts stream without a picture", async () => {
    backend("live_ts");
    const { user } = renderPlayer();
    const dialog = await open(user);
    act(() => lastEngine().callbacks.onSoundOnly(true));
    expect(within(dialog).getByText("Sound only")).toBeVisible();
  });

  it("shows Sound only for live_audio from the start, with the LIVE badge", async () => {
    backend("live_audio");
    const { user } = renderPlayer();
    const dialog = await open(user);
    expect(lastEngine().kind).toBe("live_audio");
    expect(within(dialog).getByText("Sound only")).toBeVisible();
    await firstFrame();
    expect(within(dialog).getByText("Sound only")).toBeVisible();
    expect(within(dialog).getByText("LIVE")).toBeVisible();
  });

  it("a stall reconnects once, then says the stream stopped", async () => {
    vi.useFakeTimers();
    const calls = errorBackend({
      starts: [ready({ ...EURONEWS, name: "Channel ch_1" }, "live_ts")],
      recorded: "stream_stopped",
    });
    await openDirect();
    await firstFrame();
    act(() => vi.advanceTimersByTime(STALL_MS + 1000));
    expect(usePlayerStore.getState().status).toBe("reconnecting");
    expect(engine.attached).toHaveLength(2);
    expect(lastEngine().kind).toBe("live_ts");
    await firstFrame();
    act(() => vi.advanceTimersByTime(STALL_MS + 1000));
    await settle();
    expect(screen.getByRole("alert")).toHaveTextContent("The stream stopped.");
    expect(
      within(screen.getByRole("alert").parentElement as HTMLElement).getByRole("button", {
        name: "Try again",
      }),
    ).toBeVisible();
    expect(called(calls, "start_playback")).toHaveLength(1);
  });

  it("going offline shows No internet connection", async () => {
    vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
    errorBackend({ starts: [ready({ ...EURONEWS, name: "Channel ch_1" }, "live_ts")] });
    const { user } = renderPlayer();
    await open(user);
    act(() => lastEngine().callbacks.onFatal("network"));
    expect(await screen.findByRole("alert")).toHaveTextContent("No internet connection.");
  });
});

// 010 T018: messages that name the format, and the sound note (contracts/ui.md "Player").
describe("PlayerView format messages", () => {
  beforeEach(() => {
    engine.attached = [];
    engine.destroyed = 0;
    resetPlayerStore();
    useSettingsStore.setState({ ...initialSettingsState });
    useScanStore.setState(initialScanState);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("names the video format that can't be played", async () => {
    errorBackend({
      starts: [failed("unsupported_video", "H.265 (HEVC) video")],
    });
    const { user } = renderPlayer();
    await user.click(screen.getByRole("button", { name: "Play ch_1" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "This channel uses H.265 (HEVC) video, which StreamShelf can't play.",
    );
    expect(alert).toHaveTextContent("StreamShelf can play H.264 video with AAC or MP3 sound.");
    const panel = alert.parentElement as HTMLElement;
    expect(
      within(panel)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["Check again", "Close"]);
  });

  it("gives the new advice for other formats", () => {
    expect(FAILURES.unsupported.advice).toBe(
      "StreamShelf can play HLS streams, MPEG-TS streams and common MP4 or WebM video.",
    );
  });

  it("notes sound it can't play, politely, with Dismiss", async () => {
    backend("live_ts", {}, "AC-3 (Dolby Digital) audio");
    const { user } = renderPlayer();
    const dialog = await open(user);
    await firstFrame();
    const note = within(dialog).getByText(
      "The sound uses AC-3 (Dolby Digital) audio, which StreamShelf can't play.",
    );
    const region = note.closest("[role=status]") as HTMLElement;
    expect(region).toHaveAttribute("aria-live", "polite");
    // The controls still work.
    await user.click(within(dialog).getByRole("button", { name: "Pause" }));
    expect(usePlayerStore.getState().status).toBe("paused");
    await user.click(within(region).getByRole("button", { name: "Dismiss" }));
    expect(within(dialog).queryByText(/The sound uses/)).toBeNull();
  });

  it("shows no note when the sound plays", async () => {
    backend("live_ts");
    const { user } = renderPlayer();
    const dialog = await open(user);
    expect(within(dialog).queryByText(/The sound uses/)).toBeNull();
  });
});

// 010 T025: Play still starts a channel that can't be played here (FR-015); the top bar says so.
describe("PlayerView playability label", () => {
  beforeEach(() => {
    engine.attached = [];
    engine.destroyed = 0;
    resetPlayerStore();
    useSettingsStore.setState({ ...initialSettingsState });
    useScanStore.setState(initialScanState);
  });

  it("starts playback and shows the label in the top bar", async () => {
    backend("live_ts", {}, null, { cannotPlay: "video_hevc" });
    const { user } = renderPlayer();
    const dialog = await open(user);
    expect(lastEngine().src).toContain("session_ch_1");
    expect(within(dialog).getByText("Working · Can't be played here")).toBeVisible();
  });
});

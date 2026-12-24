// 008 — the Home screen (specs/008-home-screen contracts/ui.md).
import { act, screen, waitFor, within } from "@testing-library/react";
import { mockConvertFileSrc } from "@tauri-apps/api/mocks";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChannelCard, HomeRow, HomeView, RecentEntry } from "../../lib/tauri";
import { initialScanState, useScanStore } from "../../stores/scanStore";
import { initialSettingsState, useSettingsStore } from "../../stores/settingsStore";
import { renderRoute } from "../../test/renderRoute";
import {
  NOW,
  SETTINGS,
  makeChannel,
  makeDetail,
  makeScanStatus,
  makeSource,
  mockSourcesBackend,
  running,
} from "../../test/sourcesBackend";
import { resetPlayerStore, usePlayerStore } from "../player/playerStore";
import { useDiscoverStore } from "../../stores/discoverStore";
import { initialHomeState, useHomeStore } from "./homeStore";

vi.mock("../player/engine", () => ({ attachEngine: () => ({ destroy: () => {} }) }));

const minutesAgo = (n: number) => new Date(Date.now() - n * 60_000).toISOString();

export function card(i: number, overrides: Partial<ChannelCard> = {}): ChannelCard {
  return {
    id: `ch_${i}`,
    name: `Channel ${i}`,
    countryCode: "FR",
    countryName: "France",
    quality: null,
    healthStatus: "healthy",
    lastCheckedAt: NOW,
    healthReason: null,
    failureKind: null,
    cannotPlay: null,
    hasLogo: false,
    ...overrides,
  };
}

function recent(i: number, overrides: Partial<RecentEntry> = {}): RecentEntry {
  return {
    id: `re_${String(i).padStart(32, "0")}`,
    channelId: `ch_${i}`,
    name: `Channel ${i}`,
    lastPlayedAt: minutesAgo(i * 5),
    countryName: "France",
    hasLogo: false,
    healthStatus: "healthy",
    lastCheckedAt: NOW,
    healthReason: null,
    cannotPlay: null,
    ...overrides,
  };
}

export function view(overrides: Partial<HomeView> = {}): HomeView {
  return {
    state: "ready",
    library: {
      sources: 2,
      enabledSources: 2,
      channels: 120,
      checked: 100,
      playable: 80,
      lastCheckedAt: NOW,
    },
    hero: null,
    rows: [],
    ...overrides,
  };
}

const RECENT_ROW: HomeRow = {
  kind: "recently_played",
  total: 3,
  items: [
    recent(1, { name: "Euronews" }),
    recent(2, { name: "Old Movies", channelId: null, healthStatus: null, lastCheckedAt: null }),
    recent(3, { name: "Sport TV" }),
  ],
};

const CONTINUE = view({
  hero: {
    kind: "continue_watching",
    card: card(1, { name: "Euronews" }),
    playedAt: minutesAgo(5),
  },
  rows: [RECENT_ROW],
});

function backend(home: HomeView, extra: Parameters<typeof mockSourcesBackend>[0] = {}) {
  const source = makeSource();
  return mockSourcesBackend({
    ...extra,
    get_home: () => home,
    // "See all Recently Played" opens that page.
    list_recent: () => ({ total: 0, offset: 0, items: [] }),
    get_channel: (a) =>
      makeDetail(makeChannel(1, { id: a.channelId as string, name: "Euronews" }), source),
  });
}

const row = (name: string) => screen.findByRole("list", { name });

describe("HomePage", () => {
  beforeEach(() => {
    resetPlayerStore();
    useScanStore.setState(initialScanState);
    useHomeStore.setState(initialHomeState);
    useSettingsStore.setState({ ...initialSettingsState });
    useDiscoverStore.setState(useDiscoverStore.getInitialState());
  });

  // ---------- T009: User Story 1 ----------

  it("shows Continue watching with health, last check and when it was played", async () => {
    backend(CONTINUE);
    renderRoute("/");
    const hero = (await screen.findByRole("heading", { level: 2, name: "Euronews" })).closest(
      "section",
    ) as HTMLElement;
    expect(hero).toHaveTextContent("Continue watching");
    expect(hero).toHaveTextContent("France");
    expect(within(hero).getByText("Working", { selector: "[data-health]" })).toBeVisible();
    expect(hero).toHaveTextContent(/checked .* ago|checked just now/i);
    expect(hero).toHaveTextContent("Played 5 minutes ago");
  });

  it("shows what is on now in the hero when the guide has it (009)", async () => {
    backend(CONTINUE, {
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
    renderRoute("/");
    const hero = (await screen.findByRole("heading", { level: 2, name: "Euronews" })).closest(
      "section",
    ) as HTMLElement;
    expect(await within(hero).findByText(/^Now: World Report · /)).toBeInTheDocument();
  });

  it("plays from the hero, with the Play button as the opener focus returns to", async () => {
    backend(CONTINUE);
    const play = vi.fn(async () => {});
    usePlayerStore.setState({ play });
    const { user } = renderRoute("/");
    const button = await screen.findByRole("button", { name: "Play Euronews" });
    await user.click(button);
    expect(play).toHaveBeenCalledWith({ id: "ch_1", name: "Euronews" }, button);
  });

  it("opens details from the hero and returns focus on close", async () => {
    backend(CONTINUE);
    const { user } = renderRoute("/");
    const details = await screen.findByRole("button", { name: "Details for Euronews" });
    await user.click(details);
    const panel = await screen.findByRole("dialog");
    expect(within(panel).getByRole("heading", { name: "Euronews" })).toBeVisible();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(details).toHaveFocus();
  });

  it("lists Recently Played with Played … ago and No longer available", async () => {
    backend(CONTINUE);
    const { user, router } = renderRoute("/");
    const items = within(await row("Recently Played")).getAllByRole("listitem");
    expect(items).toHaveLength(3);
    expect(items[0]).toHaveTextContent("Euronews");
    expect(items[0]).toHaveTextContent("Played 5 minutes ago");
    expect(items[1]).toHaveTextContent("No longer available");
    expect(within(items[1]).getByRole("button")).toHaveAttribute("aria-disabled", "true");

    await user.click(screen.getByRole("link", { name: "See all Recently Played" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/recent"));
  });

  it("is one tab stop per row, with arrow keys, Home and End inside it", async () => {
    backend(CONTINUE);
    const { user } = renderRoute("/");
    const buttons = within(await row("Recently Played")).getAllByRole("button");
    expect(buttons.map((b) => b.tabIndex)).toEqual([0, -1, -1]);

    buttons[0].focus();
    await user.keyboard("{ArrowRight}");
    expect(buttons[1]).toHaveFocus();
    await user.keyboard("{End}");
    expect(buttons[2]).toHaveFocus();
    await user.keyboard("{Home}");
    expect(buttons[0]).toHaveFocus();
    await user.keyboard("{ArrowLeft}");
    expect(buttons[0]).toHaveFocus();
    // The last focused item is the row's tab stop.
    await user.keyboard("{ArrowRight}");
    expect(buttons.map((b) => b.tabIndex)).toEqual([-1, 0, -1]);
  });

  it("moves up and down across wrapped lines", async () => {
    backend(CONTINUE);
    const { user } = renderRoute("/");
    const buttons = within(await row("Recently Played")).getAllByRole("button");
    // Two items per line: tops 0, 0, 100.
    buttons.forEach((b, i) => {
      b.getBoundingClientRect = () => ({ top: i < 2 ? 0 : 100 }) as DOMRect;
    });
    buttons[0].focus();
    await user.keyboard("{ArrowDown}");
    expect(buttons[2]).toHaveFocus();
    await user.keyboard("{ArrowUp}");
    expect(buttons[0]).toHaveFocus();
    buttons[1].focus();
    await user.keyboard("{ArrowDown}");
    expect(buttons[1]).toHaveFocus();
  });

  it("focuses its heading on Ctrl+1", async () => {
    backend(CONTINUE);
    const { user } = renderRoute("/settings");
    await user.keyboard("{Control>}1{/Control}");
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Home" })).toHaveFocus(),
    );
  });

  // ---------- T014: User Story 4 ----------

  const PLACEHOLDER = [
    "No channel sources loaded yet",
    "Channel discovery arrives in a future update",
  ];
  const BANNED = /\b(guaranteed|live|online)\b/i;

  /** Home's own text (not the sidebar's), checked in every state. */
  function expectHonest() {
    const main = screen.getByRole("main");
    for (const text of PLACEHOLDER) expect(main).not.toHaveTextContent(text);
    expect(main.textContent ?? "").not.toMatch(BANNED);
  }

  it("welcomes a library with no sources, with Add a source and How it works", async () => {
    backend(
      view({ state: "no_sources", library: { ...view().library, sources: 0, enabledSources: 0 } }),
    );
    const { user, router } = renderRoute("/");
    expect(
      await screen.findByRole("heading", { level: 2, name: "Welcome to StreamShelf" }),
    ).toBeVisible();
    expect(screen.getByRole("main")).toHaveTextContent(
      "StreamShelf comes with no channels. Add playlists of free channels you're allowed to watch, from a file or a web address.",
    );
    expect(screen.queryByRole("list", { name: "Recently Played" })).not.toBeInTheDocument();
    expectHonest();

    await user.click(screen.getByRole("link", { name: "Add a source" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/settings"));
    expect(router.state.location.state).toEqual({ focusSection: "settings-sources" });
  });

  it("How it works opens Help at Getting started", async () => {
    backend(view({ state: "no_sources" }));
    const { user } = renderRoute("/");
    await user.click(await screen.findByRole("link", { name: "How it works" }));
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: "Getting started" })).toHaveFocus(),
    );
  });

  it("says when every source is turned off", async () => {
    backend(view({ state: "all_off", library: { ...view().library, enabledSources: 0 } }));
    renderRoute("/");
    expect(
      await screen.findByRole("heading", {
        name: "All your sources are turned off, so no channels are shown.",
      }),
    ).toBeVisible();
    expect(screen.getByRole("link", { name: "Manage sources" })).toBeVisible();
    expectHonest();
  });

  it("says when no channel worked, and offers all channels", async () => {
    backend(view({ hero: { kind: "none" }, library: { ...view().library, playable: 0 } }));
    const showSorted = vi.fn();
    useDiscoverStore.setState({ showSorted });
    const { user, router } = renderRoute("/");
    expect(
      await screen.findByRole("heading", { name: "No channel worked at the last check." }),
    ).toBeVisible();
    expectHonest();
    await user.click(screen.getByRole("link", { name: "Browse all channels" }));
    expect(showSorted).toHaveBeenCalledWith("name", "all");
    await waitFor(() => expect(router.state.location.pathname).toBe("/discover"));
  });

  it("says when channels haven't been checked yet", async () => {
    backend(
      view({
        hero: { kind: "none" },
        library: { ...view().library, checked: 0, playable: 0, lastCheckedAt: null },
      }),
    );
    renderRoute("/");
    expect(
      await screen.findByRole("heading", { name: "Your channels haven't been checked yet." }),
    ).toBeVisible();
    expectHonest();
  });

  it("never shows the placeholder or promises with a channel in the hero", async () => {
    backend(CONTINUE);
    renderRoute("/");
    await screen.findByRole("heading", { level: 2, name: "Euronews" });
    expectHonest();
  });

  // ---------- T018: User Story 2 ----------

  const NEWS_ROW: HomeRow = {
    kind: "genre",
    genre: "news",
    more: true,
    items: [
      card(11, { name: "Euronews" }),
      card(12, { name: "France 24", healthStatus: "degraded" }),
    ],
  };
  const ADDED_ROW: HomeRow = {
    kind: "recently_added",
    more: false,
    items: [card(21, { name: "New Arrival", healthStatus: "unknown", lastCheckedAt: null })],
  };
  const BROWSE = view({
    hero: { kind: "featured", card: card(11, { name: "Euronews", hasLogo: true }) },
    rows: [NEWS_ROW, ADDED_ROW],
  });

  it("features a Working channel and lists genre rows and Recently added", async () => {
    backend(BROWSE);
    renderRoute("/");
    const hero = (await screen.findByRole("heading", { level: 2, name: "Euronews" })).closest(
      "section",
    ) as HTMLElement;
    expect(hero).toHaveTextContent("Featured");
    expect(hero).not.toHaveTextContent("Played");

    const news = within(await row("News")).getAllByRole("button");
    expect(news.map((b) => b.getAttribute("aria-label"))).toEqual([
      expect.stringMatching(/^Euronews, France, Working/),
      expect.stringMatching(/^France 24, France, Unstable/),
    ]);
    const added = within(await row("Recently added")).getAllByRole("button");
    expect(added[0]).toHaveAccessibleName(
      expect.stringMatching(/^New Arrival, France, Not checked yet/),
    );
  });

  it("See all on a genre row opens Discover with only that genre", async () => {
    backend(BROWSE);
    const showOnly = vi.fn();
    useDiscoverStore.setState({ showOnly });
    const { user, router } = renderRoute("/");
    await user.click(await screen.findByRole("link", { name: "See all News" }));
    expect(showOnly).toHaveBeenCalledWith("genre", "news");
    await waitFor(() => expect(router.state.location.pathname).toBe("/discover"));
  });

  it("See all on Recently added opens Discover sorted by Recently added", async () => {
    backend(BROWSE);
    const showSorted = vi.fn();
    useDiscoverStore.setState({ showSorted });
    const { user, router } = renderRoute("/");
    await user.click(await screen.findByRole("link", { name: "See all Recently added" }));
    expect(showSorted).toHaveBeenCalledWith("recently_added");
    await waitFor(() => expect(router.state.location.pathname).toBe("/discover"));
  });

  it("updates health in place during a check without reshuffling a row", async () => {
    backend(BROWSE);
    renderRoute("/");
    const list = await row("News");
    const before = within(list).getAllByRole("button");
    act(() =>
      useScanStore.setState({
        live: new Map([
          [
            "ch_11",
            {
              channelId: "ch_11",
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
    const after = within(list).getAllByRole("button");
    expect(after).toHaveLength(2);
    expect(after[0]).toHaveAccessibleName(expect.stringMatching(/^Euronews, France, Not working/));
    expect(after[1]).toBe(before[1]);
    expect(after[1]).toHaveAccessibleName(expect.stringMatching(/^France 24/));
  });

  it("requests no logo while Show channel logos is off", async () => {
    backend(BROWSE);
    renderRoute("/");
    await row("News");
    // Give the settings load a chance to finish before checking.
    await waitFor(() => expect(useSettingsStore.getState().settings).not.toBeNull());
    expect(document.querySelector('img[src*="logo"]')).toBeNull();
  });

  it("requests the logo of a card on screen while Show channel logos is on", async () => {
    mockConvertFileSrc("windows");
    mockSourcesBackend({
      get_home: () => BROWSE,
      get_settings: () => ({ ...SETTINGS, showChannelLogos: true }),
    });
    renderRoute("/");
    await waitFor(() => expect(document.querySelector('img[src*="logo"]')).not.toBeNull());
  });

  // ---------- T023: User Story 3 ----------

  const status = () => screen.findByRole("region", { name: "Library status" });

  it("shows the counts and the last check, with Check now", async () => {
    backend(BROWSE);
    const checkNow = vi.fn(async () => {});
    const { user } = renderRoute("/");
    const line = await status();
    act(() => useScanStore.setState({ status: makeScanStatus(), checkNow }));
    expect(line).toHaveTextContent("120 channels from 2 sources");
    expect(line).toHaveTextContent("Last checked");
    await user.click(within(line).getByRole("button", { name: "Check now" }));
    expect(checkNow).toHaveBeenCalled();
  });

  it("says Not checked yet when no channel was checked", async () => {
    backend(
      view({
        hero: { kind: "featured", card: card(1) },
        library: { ...view().library, checked: 0, lastCheckedAt: null },
      }),
    );
    renderRoute("/");
    expect(await status()).toHaveTextContent("120 channels from 2 sources · Not checked yet");
  });

  it("shows a running check's progress, with Stop", async () => {
    backend(BROWSE);
    const stop = vi.fn(async () => {});
    const { user } = renderRoute("/");
    const line = await status();
    act(() => useScanStore.setState({ status: running({ due: 50, checked: 10 }), stop }));
    expect(line).toHaveTextContent("Checking channels — 10 of 50");
    await user.click(within(line).getByRole("button", { name: "Stop" }));
    expect(stop).toHaveBeenCalled();
  });

  it("says once that nothing worked, in the status line or in the hero", async () => {
    const nothing = { ...view().library, playable: 0 };
    backend(view({ ...CONTINUE, library: nothing }));
    const showSorted = vi.fn();
    useDiscoverStore.setState({ showSorted });
    const { user, unmount } = renderRoute("/");
    const line = await status();
    expect(line).toHaveTextContent("No channel worked at the last check.");
    await user.click(within(line).getByRole("link", { name: "Show all channels" }));
    expect(showSorted).toHaveBeenCalledWith("name", "all");
    unmount();

    useHomeStore.setState(initialHomeState);
    backend(view({ hero: { kind: "none" }, library: nothing }));
    renderRoute("/");
    await screen.findByRole("heading", { name: "No channel worked at the last check." });
    expect(screen.getAllByText(/No channel worked at the last check/)).toHaveLength(1);
  });

  const PLAYLISTS_ROW: HomeRow = {
    kind: "playlists",
    total: 2,
    items: [
      {
        id: "pl_1",
        name: "Evening",
        description: "",
        entryCount: 1,
        createdAt: NOW,
        updatedAt: NOW,
      },
      {
        id: "pl_2",
        name: "Morning News",
        description: "",
        entryCount: 24,
        createdAt: NOW,
        updatedAt: NOW,
      },
    ],
  };

  it("lists My Playlists with their channel counts", async () => {
    backend(view({ hero: { kind: "featured", card: card(1) }, rows: [PLAYLISTS_ROW] }));
    renderRoute("/");
    const items = within(await row("My Playlists")).getAllByRole("link");
    expect(items[0]).toHaveTextContent("Evening1 channel");
    expect(items[1]).toHaveTextContent("Morning News24 channels");
    expect(items[1]).toHaveAttribute("href", "/playlists/pl_2");
  });

  it("See all My Playlists opens My Playlists", async () => {
    backend(view({ hero: { kind: "featured", card: card(1) }, rows: [PLAYLISTS_ROW] }));
    const { user, router } = renderRoute("/");
    await user.click(await screen.findByRole("link", { name: "See all My Playlists" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/playlists"));
  });

  it("reloads once and says Home updated when a check ends", async () => {
    const calls = backend(BROWSE);
    renderRoute("/");
    await status();
    act(() => useScanStore.setState({ status: running() }));
    const before = calls.filter((c) => c.cmd === "get_home").length;
    act(() => useScanStore.setState({ status: makeScanStatus() }));
    expect(await screen.findByText("Home updated.")).toHaveAttribute("aria-live", "polite");
    expect(calls.filter((c) => c.cmd === "get_home").length).toBe(before + 1);
  });

  it("reloads and says Home updated when history changes", async () => {
    const calls = backend(CONTINUE);
    renderRoute("/");
    await status();
    const before = calls.filter((c) => c.cmd === "get_home").length;
    act(() =>
      usePlayerStore.setState({ historyVersion: usePlayerStore.getState().historyVersion + 1 }),
    );
    expect(await screen.findByText("Home updated.")).toHaveAttribute("aria-live", "polite");
    expect(calls.filter((c) => c.cmd === "get_home").length).toBe(before + 1);
  });
});

// 010 T025: Continue watching and Recently Played show the label.
describe("HomePage playability", () => {
  beforeEach(() => {
    resetPlayerStore();
    useScanStore.setState(initialScanState);
    useHomeStore.setState(initialHomeState);
    useSettingsStore.setState({ ...initialSettingsState });
    useDiscoverStore.setState(useDiscoverStore.getInitialState());
  });

  it("labels the hero and the row entry", async () => {
    backend(
      view({
        hero: {
          kind: "continue_watching",
          card: card(1, { name: "Euronews", cannotPlay: "video_hevc" }),
          playedAt: minutesAgo(5),
        },
        rows: [
          {
            kind: "recently_played",
            total: 1,
            items: [recent(2, { name: "Sport TV", cannotPlay: "dash" })],
          },
        ],
      }),
    );
    renderRoute("/");
    const hero = (await screen.findByRole("heading", { level: 2, name: "Euronews" })).closest(
      "section",
    ) as HTMLElement;
    expect(within(hero).getByText("Working · Can't be played here")).toBeVisible();
    const list = await row("Recently Played");
    expect(within(list).getByText("Working · Can't be played here")).toBeVisible();
  });
});

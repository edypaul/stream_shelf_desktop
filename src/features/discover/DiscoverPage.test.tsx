// 004 T018 — the Discover page (contracts/ui.md "Discover").
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { ChannelCard, DiscoverPage, DiscoverQuery, SourceSummary } from "../../lib/tauri";
import { resetDiscoverStore } from "../../stores/discoverStore";
import { initialScanState, useScanStore } from "../../stores/scanStore";
import { initialSourcesState, useSourcesStore } from "../../stores/sourcesStore";
import { renderRoute } from "../../test/renderRoute";
import {
  NOW,
  called,
  deferred,
  emitHealth,
  emitScanStatus,
  lastCall,
  makeScanStatus,
  makeScanSummary,
  makeSource,
  mockSourcesBackend,
  running,
} from "../../test/sourcesBackend";
import { fakeLayout } from "../../test/layout";

fakeLayout();

function card(i: number, name: string, overrides: Partial<ChannelCard> = {}): ChannelCard {
  return {
    id: `ch_${i}`,
    name,
    countryCode: null,
    countryName: null,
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

const CARDS: ChannelCard[] = [
  card(1, "Euronews", { countryName: "France" }),
  card(2, "France 24", { countryName: "France", healthStatus: "degraded" }),
  card(3, "Telefé", { countryName: "Argentina" }),
  card(4, "Broken TV", { healthStatus: "unavailable" }),
  card(5, "New Channel", { healthStatus: "unknown", lastCheckedAt: null }),
];

const playable = (c: ChannelCard) => c.healthStatus === "healthy" || c.healthStatus === "degraded";

function backend(cards: ChannelCard[] = CARDS, sources: SourceSummary[] = [makeSource()]) {
  return mockSourcesBackend({
    list_sources: () => sources,
    discover_channels: (a) => {
      const q = a.query as DiscoverQuery;
      const words = q.text.toLowerCase().split(/\s+/).filter(Boolean);
      const matches = cards.filter((c) => words.every((w) => c.name.toLowerCase().includes(w)));
      const shown = q.health === "all" ? matches : matches.filter(playable);
      const offset = a.offset as number;
      return {
        total: shown.length,
        offset,
        items: shown.slice(offset, offset + (a.limit as number)),
        hiddenByHealth: matches.length - shown.length,
      };
    },
  });
}

const grid = () => screen.getByRole("grid", { name: "Channels" });
const cardNames = () =>
  within(grid())
    .getAllByRole("button")
    .map((b) => b.getAttribute("aria-label")?.split(",")[0]);
const search = () => screen.getByRole("searchbox", { name: "Search channels" });
/** Text of every polite live region on screen. */
const announced = () =>
  screen
    .getAllByRole("status")
    .filter((el) => el.getAttribute("aria-live") === "polite")
    .map((el) => el.textContent);

describe("DiscoverPage", () => {
  beforeEach(() => {
    resetDiscoverStore();
    useScanStore.setState(initialScanState);
    useSourcesStore.setState(initialSourcesState);
  });

  it("shows the grid with counts", async () => {
    const calls = backend();
    renderRoute("/discover");
    expect(await screen.findByRole("grid", { name: "Channels" })).toBeInTheDocument();
    expect(cardNames()).toEqual(["Euronews", "France 24", "Telefé"]);
    expect(screen.getByText("3 channels")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "2 hidden by health filter" })).toBeInTheDocument();
    expect(called(calls, "discover_channels")[0].args).toEqual({
      query: {
        text: "",
        countries: [],
        languages: [],
        genres: [],
        sources: [],
        health: "playable",
        sort: "name",
      },
      offset: 0,
      limit: 120,
    });
  });

  it("searches once, 150 ms after typing stops, and announces the result once", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    await screen.findByRole("grid");
    await waitFor(() => expect(announced()).toContain("3 channels found"));

    const started = Date.now();
    await user.type(search(), "france");
    // Typing alone made no request and announced nothing new.
    expect(called(calls, "discover_channels")).toHaveLength(1);
    expect(announced()).toContain("3 channels found");

    await waitFor(() => expect(called(calls, "discover_channels")).toHaveLength(2));
    expect(Date.now() - started).toBeGreaterThanOrEqual(150);
    expect(lastCall(calls, "discover_channels")?.args).toMatchObject({
      query: { text: "france" },
      offset: 0,
    });
    await waitFor(() => expect(cardNames()).toEqual(["France 24"]));
    expect(announced()).toContain("1 channel found");
    await new Promise((r) => setTimeout(r, 200));
    expect(called(calls, "discover_channels")).toHaveLength(2);
  });

  it("the hidden-by-health button switches to All", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    await user.click(await screen.findByRole("button", { name: "2 hidden by health filter" }));
    await waitFor(() =>
      expect(lastCall(calls, "discover_channels")?.args).toMatchObject({
        query: { health: "all" },
      }),
    );
    await waitFor(() => expect(cardNames()).toHaveLength(5));
    expect(screen.getByText("5 channels")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /hidden by health filter/ })).toBeNull();
  });

  it("shows the no-sources state", async () => {
    backend([], []);
    renderRoute("/discover");
    expect(await screen.findByRole("heading", { name: "No channels yet" })).toBeInTheDocument();
    expect(screen.getByText("Channels come from the sources you add.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Go to Settings → Sources" })).toHaveAttribute(
      "href",
      "/settings",
    );
  });

  it("shows the no-matches state with ways out", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    await screen.findByRole("grid");
    await user.type(search(), "zzz");
    expect(
      await screen.findByRole("heading", { name: 'No channels match "zzz"' }),
    ).toBeInTheDocument();
    await waitFor(() => expect(announced()).toContain("No channels found"));
    await user.click(screen.getByRole("button", { name: "Clear search" }));
    expect(search()).toHaveValue("");
    expect(await screen.findByRole("grid")).toBeInTheDocument();
    expect(lastCall(calls, "discover_channels")?.args).toMatchObject({ query: { text: "" } });
    expect(screen.queryByRole("button", { name: "Clear all filters" })).toBeNull();
  });

  it("offers every channel when all matches are hidden", async () => {
    backend();
    const { user } = renderRoute("/discover");
    await screen.findByRole("grid");
    await user.type(search(), "broken");
    expect(
      await screen.findByRole("heading", { name: "No working channels match" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Show all 1 channel" }));
    await waitFor(() => expect(cardNames()).toEqual(["Broken TV"]));
  });

  it("Ctrl+F focuses the search and Escape clears it", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    await screen.findByRole("grid");
    fireEvent.keyDown(window, { key: "f", ctrlKey: true });
    expect(search()).toHaveFocus();

    await user.type(search(), "telefe");
    await user.keyboard("{Escape}");
    expect(search()).toHaveValue("");
    await waitFor(() =>
      expect(lastCall(calls, "discover_channels")?.args).toMatchObject({ query: { text: "" } }),
    );
  });

  it("applies live health to a card without reloading", async () => {
    const calls = backend();
    renderRoute("/discover");
    await screen.findByRole("grid");
    await waitFor(() => expect(useScanStore.getState().subscribed).toBe(true));
    const before = called(calls, "discover_channels").length;
    await act(async () => {
      await emitHealth([
        {
          channelId: "ch_3",
          health: "unavailable",
          lastCheckedAt: NOW,
          reason: "timeout",
          failureKind: "temporary",
          cannotPlay: null,
        },
      ]);
    });
    expect(
      await screen.findByRole("button", { name: /^Telefé, Argentina, Not working/ }),
    ).toBeInTheDocument();
    // The card stays where it is until the user asks for new results.
    expect(cardNames()).toEqual(["Euronews", "France 24", "Telefé"]);
    expect(called(calls, "discover_channels")).toHaveLength(before);
  });

  it("offers to update results after a scan and reloads from the start", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    await screen.findByRole("grid");
    await waitFor(() => expect(useScanStore.getState().subscribed).toBe(true));
    await act(async () => {
      await emitScanStatus(running());
    });
    expect(screen.queryByText("Channel health changed")).toBeNull();
    await act(async () => {
      await emitScanStatus(makeScanStatus({ lastScan: makeScanSummary() }));
    });
    expect(await screen.findByText("Channel health changed")).toHaveAttribute("role", "status");

    const before = called(calls, "discover_channels").length;
    await user.click(screen.getByRole("button", { name: "Update results" }));
    await waitFor(() => expect(called(calls, "discover_channels")).toHaveLength(before + 1));
    expect(lastCall(calls, "discover_channels")?.args).toMatchObject({ offset: 0 });
    await waitFor(() => expect(screen.queryByText("Channel health changed")).toBeNull());
  });

  it("asks for filter counts only after the cards arrive", async () => {
    const page = deferred<DiscoverPage>();
    const calls = mockSourcesBackend({
      list_sources: () => [makeSource()],
      discover_channels: () => page.promise,
    });
    renderRoute("/discover");
    await waitFor(() => expect(called(calls, "discover_channels")).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 50));
    expect(called(calls, "discover_facets")).toHaveLength(0);
    await act(async () => {
      page.resolve({ total: 1, offset: 0, items: [CARDS[0]], hiddenByHealth: 0 });
      await page.promise;
    });
    await waitFor(() => expect(called(calls, "discover_facets")).toHaveLength(1));
    expect(called(calls, "discover_facets")[0].args).toEqual({
      query: called(calls, "discover_channels")[0].args.query,
    });
    const order = calls.map((c) => c.cmd).filter((c) => c.startsWith("discover_"));
    expect(order).toEqual(["discover_channels", "discover_facets"]);
  });

  it("keeps the search and results when coming back", async () => {
    const calls = backend();
    const { user, router } = renderRoute("/discover");
    await screen.findByRole("grid");
    await user.type(search(), "euro");
    await waitFor(() => expect(cardNames()).toEqual(["Euronews"]));
    await act(() => router.navigate("/genres"));
    await act(() => router.navigate("/discover"));
    expect(search()).toHaveValue("euro");
    expect(cardNames()).toEqual(["Euronews"]);
    expect(called(calls, "discover_channels")).toHaveLength(2);
  });
});

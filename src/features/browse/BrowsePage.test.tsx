// 004 T037 — Countries, Languages and Genres (contracts/ui.md "Browse pages").
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { BrowseEntry, BrowseKind, DiscoverQuery } from "../../lib/tauri";
import { DEFAULT_QUERY, resetDiscoverStore, useDiscoverStore } from "../../stores/discoverStore";
import { initialScanState, useScanStore } from "../../stores/scanStore";
import { initialSourcesState, useSourcesStore } from "../../stores/sourcesStore";
import { fakeLayout } from "../../test/layout";
import { renderRoute } from "../../test/renderRoute";
import { called, lastCall, makeSource, mockSourcesBackend } from "../../test/sourcesBackend";
import { workingText } from "./BrowsePage";

fakeLayout();

const ENTRIES: Record<BrowseKind, BrowseEntry[]> = {
  country: [
    { value: "AR", label: "Argentina", count: 1 },
    { value: "ES", label: "Spain", count: 120 },
    { value: "unknown", label: "Unknown", count: 0 },
  ],
  language: [
    { value: "en", label: "English", count: 2 },
    { value: "unknown", label: "Unknown", count: 3 },
  ],
  genre: [
    { value: "kids", label: "Kids", count: 0 },
    { value: "news", label: "News", count: 1234 },
  ],
};

function backend(entries: Record<BrowseKind, BrowseEntry[]> = ENTRIES) {
  return mockSourcesBackend({
    list_sources: () => [makeSource()],
    list_browse_entries: (a) => entries[a.kind as BrowseKind],
    discover_channels: () => ({ total: 0, offset: 0, items: [], hiddenByHealth: 0 }),
  });
}

const links = (heading: string) =>
  within(screen.getByRole("list", { name: heading }))
    .getAllByRole("link")
    .map((l) => l.getAttribute("aria-label"));

describe("BrowsePage", () => {
  beforeEach(() => {
    resetDiscoverStore();
    useScanStore.setState(initialScanState);
    useSourcesStore.setState(initialSourcesState);
  });

  it("words working counts", () => {
    expect(workingText(0)).toBe("No working channels");
    expect(workingText(1)).toBe("1 working channel");
    expect(workingText(1234)).toBe(`${(1234).toLocaleString()} working channels`);
  });

  it.each([
    [
      "/countries",
      "Countries",
      "country",
      [
        "Argentina — 1 working channel",
        "Spain — 120 working channels",
        "Unknown — No working channels",
      ],
    ],
    [
      "/languages",
      "Languages",
      "language",
      ["English — 2 working channels", "Unknown — 3 working channels"],
    ],
    [
      "/genres",
      "Genres",
      "genre",
      ["Kids — No working channels", `News — ${(1234).toLocaleString()} working channels`],
    ],
  ])("%s lists its entries", async (path, heading, kind, expected) => {
    const calls = backend();
    renderRoute(path);
    expect(screen.getByRole("heading", { level: 1, name: heading })).toBeInTheDocument();
    await screen.findByRole("list", { name: heading });
    expect(links(heading)).toEqual(expected);
    expect(lastCall(calls, "list_browse_entries")?.args).toEqual({ kind });
  });

  it("choosing an entry opens Discover with only that filter, keeping the sort", async () => {
    const calls = backend();
    useDiscoverStore.setState({
      query: {
        ...DEFAULT_QUERY,
        text: "news",
        countries: ["FR"],
        languages: ["fr"],
        health: "all",
        sort: "reliability",
      },
    });
    const { user, router } = renderRoute("/countries");
    await user.click(await screen.findByRole("link", { name: /^Spain —/ }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/discover"));
    const expected: DiscoverQuery = { ...DEFAULT_QUERY, countries: ["ES"], sort: "reliability" };
    expect(useDiscoverStore.getState().query).toEqual(expected);
    await waitFor(() =>
      expect(lastCall(calls, "discover_channels")?.args).toMatchObject({
        query: expected,
        offset: 0,
      }),
    );
    expect(screen.getByRole("heading", { level: 1, name: "Discover" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remove filter: ES" })).toBeInTheDocument();
  });

  it("genre and language entries set their own filter", async () => {
    backend();
    const { user } = renderRoute("/genres");
    await user.click(await screen.findByRole("link", { name: /^News —/ }));
    await waitFor(() => expect(useDiscoverStore.getState().query.genres).toEqual(["news"]));
    expect(useDiscoverStore.getState().query.countries).toEqual([]);
  });

  it("shows the empty state with a link to Settings", async () => {
    const calls = backend({ country: [], language: [], genre: [] });
    renderRoute("/languages");
    expect(await screen.findByRole("heading", { name: "No channels yet" })).toBeInTheDocument();
    expect(screen.getByText("Channels come from the sources you add.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Go to Settings → Sources" })).toHaveAttribute(
      "href",
      "/settings",
    );
    expect(called(calls, "discover_channels")).toHaveLength(0);
  });
});

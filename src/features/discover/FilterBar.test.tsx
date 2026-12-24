// 004 T027 — Discover filters, chips, sort and session memory (contracts/ui.md "Discover").
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { ChannelCard, DiscoverFacets, DiscoverQuery, FacetValue } from "../../lib/tauri";
import { resetDiscoverStore } from "../../stores/discoverStore";
import { initialScanState, useScanStore } from "../../stores/scanStore";
import { initialSourcesState, useSourcesStore } from "../../stores/sourcesStore";
import { fakeLayout } from "../../test/layout";
import { renderRoute } from "../../test/renderRoute";
import { NOW, called, lastCall, makeSource, mockSourcesBackend } from "../../test/sourcesBackend";

fakeLayout();

/** 14 countries, so the Country list gets a filter box; 3 languages, so that one does not. */
const COUNTRIES: [string, string][] = [
  ["AR", "Argentina"],
  ["BR", "Brazil"],
  ["CA", "Canada"],
  ["DE", "Germany"],
  ["ES", "Spain"],
  ["FR", "France"],
  ["GB", "United Kingdom"],
  ["IT", "Italy"],
  ["JP", "Japan"],
  ["MX", "Mexico"],
  ["PT", "Portugal"],
  ["RU", "Russia"],
  ["US", "United States"],
  ["CI", "Côte d’Ivoire"],
];

function card(i: number): ChannelCard {
  const [code, name] = COUNTRIES[i % COUNTRIES.length];
  return {
    id: `ch_${i}`,
    name: `Channel ${String(i).padStart(2, "0")}`,
    countryCode: code,
    countryName: name,
    quality: null,
    healthStatus: "healthy",
    lastCheckedAt: NOW,
    healthReason: null,
    failureKind: null,
    cannotPlay: null,
    hasLogo: false,
  };
}

const CARDS = Array.from({ length: 28 }, (_, i) => card(i));

const value = (v: string, label: string, count: number): FacetValue => ({ value: v, label, count });

function facetsFor(query: DiscoverQuery): DiscoverFacets {
  return {
    countries: COUNTRIES.map(([code, name]) => value(code, name, 2)).concat(
      query.countries.includes("unknown") ? [value("unknown", "Unknown", 0)] : [],
    ),
    languages: [
      value("en", "English", 10),
      value("es", "Spanish", 8),
      value("unknown", "Unknown", 3),
    ],
    genres: [value("news", "News", 12), value("kids", "Kids", 4)],
    sources: [value("src_1", "Home", 28)],
    health: { playable: 28, all: 40, unavailable: 7, unknown: 5, cannotPlay: 3 },
  };
}

function backend() {
  return mockSourcesBackend({
    list_sources: () => [makeSource()],
    discover_channels: (a) => {
      const q = a.query as DiscoverQuery;
      const shown = CARDS.filter(
        (c) => q.countries.length === 0 || q.countries.includes(c.countryCode ?? "unknown"),
      );
      const offset = a.offset as number;
      return {
        total: shown.length,
        offset,
        items: shown.slice(offset, offset + (a.limit as number)),
        hiddenByHealth: 0,
      };
    },
    discover_facets: (a) => facetsFor(a.query as DiscoverQuery),
  });
}

const lastQuery = (calls: ReturnType<typeof backend>) =>
  lastCall(calls, "discover_channels")?.args.query as DiscoverQuery;

async function open(user: ReturnType<typeof renderRoute>["user"], name: RegExp | string) {
  await waitFor(() => expect(screen.getByRole("button", { name })).toBeEnabled());
  await user.click(screen.getByRole("button", { name }));
}

describe("FilterBar", () => {
  beforeEach(() => {
    resetDiscoverStore();
    useScanStore.setState(initialScanState);
    useSourcesStore.setState(initialSourcesState);
  });

  it("lists values with counts, with a filter box above 12 values", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    await screen.findByRole("grid");
    await waitFor(() => expect(called(calls, "discover_facets")).toHaveLength(1));

    await open(user, "Country");
    const list = screen.getByRole("listbox", { name: "Country" });
    expect(list).toHaveAttribute("aria-multiselectable", "true");
    expect(within(list).getAllByRole("option")).toHaveLength(14);
    expect(within(list).getByRole("option", { name: "Spain 2" })).toHaveAttribute(
      "aria-selected",
      "false",
    );
    const box = screen.getByRole("searchbox", { name: "Filter countries" });
    expect(box).toHaveFocus();
    await user.type(box, "cote");
    expect(
      within(list)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["Côte d’Ivoire2"]);

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(screen.getByRole("button", { name: "Country" })).toHaveFocus();

    await open(user, "Language");
    const languages = screen.getByRole("listbox", { name: "Language" });
    expect(
      within(languages)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["English10", "Spanish8", "Unknown3"]);
    expect(screen.queryByRole("searchbox", { name: "Filter languages" })).toBeNull();
  });

  it("chooses several values, shows chips and removes them", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    await screen.findByRole("grid");
    await open(user, "Country");
    const list = screen.getByRole("listbox", { name: "Country" });
    await user.click(within(list).getByRole("option", { name: "Spain 2" }));
    await waitFor(() => expect(lastQuery(calls).countries).toEqual(["ES"]));
    await user.click(within(list).getByRole("option", { name: "France 2" }));
    await waitFor(() => expect(lastQuery(calls).countries).toEqual(["ES", "FR"]));
    expect(within(list).getByRole("option", { name: "Spain 2" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(lastCall(calls, "discover_channels")?.args.offset).toBe(0);

    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "Country, 2 chosen" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Remove filter: Spain" }));
    await waitFor(() => expect(lastQuery(calls).countries).toEqual(["FR"]));
    expect(screen.queryByRole("button", { name: "Remove filter: Spain" })).toBeNull();
    expect(screen.getByRole("button", { name: "Remove filter: France" })).toBeInTheDocument();
  });

  it("works from the keyboard", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    await screen.findByRole("grid");
    await open(user, "Genre");
    const list = screen.getByRole("listbox", { name: "Genre" });
    expect(within(list).getByRole("option", { name: "News 12" })).toHaveFocus();
    await user.keyboard("{ArrowDown} ");
    await waitFor(() => expect(lastQuery(calls).genres).toEqual(["kids"]));
    await user.keyboard("{Home}{Enter}");
    await waitFor(() => expect(lastQuery(calls).genres).toEqual(["kids", "news"]));
  });

  it("health is a single choice with the Phase 3 wording and counts", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    await screen.findByRole("grid");
    await waitFor(() => expect(called(calls, "discover_facets")).toHaveLength(1));
    await open(user, "Health: Working & unstable");
    const list = screen.getByRole("listbox", { name: "Health" });
    expect(list).toHaveAttribute("aria-multiselectable", "false");
    expect(
      within(list)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual([
      "All40",
      "Working & unstable28",
      "Not working7",
      "Not checked yet5",
      "Can't be played here3",
    ]);
    expect(within(list).getByRole("option", { name: /Working & unstable/ })).toHaveFocus();
    await user.click(within(list).getByRole("option", { name: /Not working/ }));
    await waitFor(() => expect(lastQuery(calls).health).toBe("unavailable"));
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(screen.getByRole("button", { name: "Health: Not working" })).toBeInTheDocument();
  });

  it("sorts and Clear all keeps the sort", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    await screen.findByRole("grid");
    await user.selectOptions(screen.getByRole("combobox", { name: "Sort by" }), "Reliability");
    await waitFor(() => expect(lastQuery(calls).sort).toBe("reliability"));

    await open(user, "Country");
    await user.click(screen.getByRole("option", { name: "Japan 2" }));
    await user.keyboard("{Escape}");
    await user.type(screen.getByRole("searchbox", { name: "Search channels" }), "x");
    await user.click(screen.getByRole("button", { name: "Clear all" }));
    await waitFor(() =>
      expect(lastQuery(calls)).toEqual({
        text: "",
        countries: [],
        languages: [],
        genres: [],
        sources: [],
        health: "playable",
        sort: "reliability",
      }),
    );
    expect(screen.queryByRole("button", { name: /Remove filter/ })).toBeNull();
    expect(screen.queryByRole("button", { name: "Clear all" })).toBeNull();
    expect(screen.getByRole("combobox", { name: "Sort by" })).toHaveValue("reliability");
  });

  it("restores the query, results and scroll position on return", async () => {
    const calls = backend();
    const { user, router } = renderRoute("/discover");
    await screen.findByRole("grid");
    await open(user, "Country");
    await user.click(screen.getByRole("option", { name: "Spain 2" }));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("grid").getAttribute("aria-rowcount")).toBe("1"));
    // Back to every country, then scroll down.
    await user.click(screen.getByRole("button", { name: "Remove filter: Spain" }));
    await waitFor(() => expect(screen.getByRole("grid")).toHaveAttribute("aria-rowcount", "7"));
    await user.selectOptions(screen.getByRole("combobox", { name: "Sort by" }), "Country");
    await waitFor(() => expect(lastQuery(calls).sort).toBe("country"));
    const scroller = screen.getByTestId("discover-scroll");
    fireEvent.scroll(scroller, { target: { scrollTop: 500 } });
    const before = called(calls, "discover_channels").length;

    await act(() => router.navigate("/genres"));
    expect(screen.queryByRole("grid")).toBeNull();
    await act(() => router.navigate("/discover"));

    expect(screen.getByRole("combobox", { name: "Sort by" })).toHaveValue("country");
    expect(screen.getByRole("grid")).toHaveAttribute("aria-rowcount", "7");
    expect(screen.getByTestId("discover-scroll").scrollTop).toBe(500);
    expect(called(calls, "discover_channels")).toHaveLength(before);
  });
});

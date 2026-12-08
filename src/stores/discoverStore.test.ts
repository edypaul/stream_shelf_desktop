// 008 T020 — `showSorted` (specs/008-home-screen research.md R10): Home's "See all" for
// Recently added and "Browse all channels" open Discover with default filters and a sort.
import { mockIPC } from "@tauri-apps/api/mocks";
import { beforeEach, describe, expect, it } from "vitest";
import { useDiscoverStore } from "./discoverStore";

describe("discoverStore.showSorted", () => {
  beforeEach(() => {
    mockIPC((cmd) =>
      cmd === "discover_channels" ? { total: 0, offset: 0, items: [], hiddenByHealth: 0 } : null,
    );
    useDiscoverStore.setState(useDiscoverStore.getInitialState());
  });

  it("resets the search and filters and sets the sort", () => {
    const store = useDiscoverStore.getState();
    store.setQuery({ text: "news", countries: ["FR"], genres: ["sports"], health: "unknown" });
    useDiscoverStore.getState().showSorted("recently_added");
    const { query } = useDiscoverStore.getState();
    expect(query).toEqual({
      ...useDiscoverStore.getInitialState().query,
      sort: "recently_added",
    });
  });

  it("sets the health choice when given", () => {
    useDiscoverStore.getState().showSorted("name", "all");
    expect(useDiscoverStore.getState().query.health).toBe("all");
    expect(useDiscoverStore.getState().query.sort).toBe("name");
  });
});

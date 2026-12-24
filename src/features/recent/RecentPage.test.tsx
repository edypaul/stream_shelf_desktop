// 005 T043 — Recently Played (contracts/ui.md "Recently Played").
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RecentEntry, RecentPage as Page, Settings } from "../../lib/tauri";
import { initialScanState, useScanStore } from "../../stores/scanStore";
import { initialSettingsState, useSettingsStore } from "../../stores/settingsStore";
import { fakeLayout } from "../../test/layout";
import { renderRoute } from "../../test/renderRoute";
import {
  NOW,
  SETTINGS,
  called,
  makeChannel,
  makeDetail,
  makeSource,
  mockSourcesBackend,
} from "../../test/sourcesBackend";
import { resetPlayerStore, usePlayerStore } from "../player/playerStore";
import { RECENT_PAGE_SIZE } from "./RecentPage";

fakeLayout();

vi.mock("../player/engine", () => ({ attachEngine: () => ({ destroy: () => {} }) }));

const minutesAgo = (n: number) => new Date(Date.now() - n * 60_000).toISOString();

function entry(i: number, overrides: Partial<RecentEntry> = {}): RecentEntry {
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

const NEWS = entry(1, { name: "Euronews" });
const GONE = entry(2, {
  name: "Old Movies",
  channelId: null,
  countryName: null,
  healthStatus: null,
  lastCheckedAt: null,
});
const SPORT = entry(3, { name: "Sport TV", healthStatus: "unavailable" });

type Options = {
  entries?: RecentEntry[];
  settings?: Partial<Settings>;
  /** Receives a setter for the rows the backend answers with. */
  onRows?: (set: (next: RecentEntry[]) => void) => void;
};

function backend({ entries = [NEWS, GONE, SPORT], settings = {}, onRows }: Options = {}) {
  let rows = [...entries];
  onRows?.((next) => (rows = next));
  const source = makeSource();
  return mockSourcesBackend({
    get_settings: () => ({ ...SETTINGS, ...settings }),
    list_recent: (a): Page => {
      const offset = a.offset as number;
      return {
        total: rows.length,
        offset,
        items: rows.slice(offset, offset + (a.limit as number)),
      };
    },
    clear_playback_history: () => {
      rows = [];
      return null;
    },
    get_channel: (a) =>
      makeDetail(
        makeChannel(1, { id: a.channelId as string, name: "Euronews", healthStatus: "healthy" }),
        source,
      ),
  });
}

const list = () => screen.findByRole("list", { name: "Recently Played" });

describe("RecentPage", () => {
  beforeEach(() => {
    resetPlayerStore();
    useScanStore.setState(initialScanState);
    useSettingsStore.setState({ ...initialSettingsState });
  });

  it("lists entries newest first with Played … ago and health", async () => {
    backend();
    renderRoute("/recent");
    expect(await screen.findByRole("heading", { level: 1, name: "Recently Played" })).toBeVisible();
    const rows = within(await list()).getAllByRole("listitem");
    expect(
      rows.map((r) => within(r).getByText(/^(Euronews|Old Movies|Sport TV)$/).textContent),
    ).toEqual(["Euronews", "Old Movies", "Sport TV"]);
    expect(rows[0]).toHaveTextContent("Played 5 minutes ago");
    expect(rows[0]).toHaveTextContent("France");
    expect(within(rows[0]).getByText("Working", { selector: "[data-health]" })).toBeVisible();
    expect(within(rows[2]).getByText("Not working", { selector: "[data-health]" })).toBeVisible();
  });

  it("opens the detail panel with Play for a row", async () => {
    backend();
    const { user } = renderRoute("/recent");
    const rows = within(await list()).getAllByRole("listitem");
    await user.click(within(rows[0]).getByRole("button"));
    const panel = await screen.findByRole("dialog");
    expect(await within(panel).findByRole("button", { name: "Play" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(within(rows[0]).getByRole("button")).toHaveFocus();
  });

  it("shows unavailable entries as No longer available, not openable", async () => {
    backend();
    renderRoute("/recent");
    const row = within(await list()).getAllByRole("listitem")[1];
    expect(row).toHaveTextContent("Old Movies");
    expect(row).toHaveTextContent("No longer available");
    expect(within(row).queryByRole("button")).toBeNull();
    expect(row.querySelector("[data-health]")).toBeNull();
    // Dimmed without lowering the text's contrast.
    expect(row.firstElementChild).toHaveAttribute("data-unavailable", "true");
    expect(within(row).getByTestId("recent-logo")).toHaveClass("opacity-60");
    expect(row.firstElementChild).not.toHaveClass("opacity-60");
  });

  it("clears the history only after confirmation", async () => {
    const calls = backend();
    const { user } = renderRoute("/recent");
    await list();
    await user.click(screen.getByRole("button", { name: "Clear history" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Clear playback history?" });
    expect(dialog).toHaveTextContent("Recently Played will be emptied. Channels are not affected.");
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(called(calls, "clear_playback_history")).toHaveLength(0);
    expect(screen.getByRole("list", { name: "Recently Played" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Clear history" }));
    await user.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Clear" }),
    );
    await waitFor(() => expect(called(calls, "clear_playback_history")).toHaveLength(1));
    expect(await screen.findByText("No channels played yet")).toBeVisible();
    expect(screen.queryByRole("list", { name: "Recently Played" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Clear history" })).toBeNull();
  });

  it("says when nothing was played yet", async () => {
    backend({ entries: [] });
    renderRoute("/recent");
    expect(await screen.findByText("No channels played yet")).toBeVisible();
    expect(screen.getByText("Channels you play appear here.")).toBeVisible();
  });

  it("says when playback history is off, with a link to Settings", async () => {
    backend({ entries: [], settings: { keepPlaybackHistory: false } });
    const { user, router } = renderRoute("/recent");
    expect(await screen.findByText("Playback history is off")).toBeVisible();
    await user.click(screen.getByRole("link", { name: "Open Settings" }));
    expect(router.state.location.pathname).toBe("/settings");
  });

  it("loads more entries while scrolling", async () => {
    const many = Array.from({ length: 120 }, (_, i) => entry(i + 1));
    const calls = backend({ entries: many });
    renderRoute("/recent");
    await list();
    expect(called(calls, "list_recent")[0].args).toEqual({ offset: 0, limit: RECENT_PAGE_SIZE });
    expect(within(await list()).getAllByRole("listitem")).toHaveLength(50);

    fireEvent.scroll(screen.getByTestId("recent-scroll"));
    await waitFor(async () =>
      expect(within(await list()).getAllByRole("listitem")).toHaveLength(100),
    );
    fireEvent.scroll(screen.getByTestId("recent-scroll"));
    await waitFor(async () =>
      expect(within(await list()).getAllByRole("listitem")).toHaveLength(120),
    );
    expect(called(calls, "list_recent").map((c) => c.args.offset)).toEqual([0, 50, 100]);
    // Everything is loaded: no more requests.
    fireEvent.scroll(screen.getByTestId("recent-scroll"));
    expect(called(calls, "list_recent")).toHaveLength(3);
  });

  it("moves a channel to the top once its play is recorded, keeping the rows", async () => {
    let setRows: (next: RecentEntry[]) => void = () => {};
    const calls = backend({ onRows: (set) => (setRows = set) });
    const { user } = renderRoute("/recent");
    const sport = within(await list()).getAllByRole("listitem")[2];
    const opener = within(sport).getByRole("button");
    await user.click(opener);
    await screen.findByRole("dialog");

    // The player recorded Sport TV (playerStore bumps historyVersion after playback_started).
    setRows([{ ...SPORT, lastPlayedAt: minutesAgo(0) }, NEWS, GONE]);
    act(() => usePlayerStore.setState((s) => ({ historyVersion: s.historyVersion + 1 })));

    await waitFor(() =>
      expect(
        within(screen.getByRole("list", { name: "Recently Played", hidden: true })).getAllByRole(
          "listitem",
          {
            hidden: true,
          },
        )[0],
      ).toHaveTextContent("Sport TV"),
    );
    const loads = called(calls, "list_recent");
    expect(loads[loads.length - 1].args).toEqual({
      offset: 0,
      limit: RECENT_PAGE_SIZE,
    });
    // The same row element, so focus can return to it when the panel closes.
    expect(opener).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it("updates health from live events", async () => {
    backend();
    renderRoute("/recent");
    const row = within(await list()).getAllByRole("listitem")[0];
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
    });
    await waitFor(() =>
      expect(within(row).getByText("Not working", { selector: "[data-health]" })).toBeVisible(),
    );
  });
});

// 010 T025: Recently Played keeps a channel that can't be played here, with the label.
describe("RecentPage playability", () => {
  beforeEach(() => {
    resetPlayerStore();
    useScanStore.setState(initialScanState);
    useSettingsStore.setState({ ...initialSettingsState });
  });

  it("shows Can't be played here on the row", async () => {
    backend({ entries: [{ ...NEWS, cannotPlay: "video_hevc" }, SPORT] });
    renderRoute("/recent");
    const rows = within(await list()).getAllByRole("listitem");
    expect(within(rows[0]).getByText("Working · Can't be played here")).toBeVisible();
  });
});

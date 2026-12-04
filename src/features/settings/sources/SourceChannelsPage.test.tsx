// T034 — Read-only channel list for one source (spec US2; contracts/ui.md "Channel list page")
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterAll, beforeAll, beforeEach, describe, expect, it } from "vitest";
import type { ChannelSummary } from "../../../lib/tauri";
import { initialSourcesState, useSourcesStore } from "../../../stores/sourcesStore";
import { renderRoute } from "../../../test/renderRoute";
import {
  called,
  makeChannel,
  makeDetail,
  makeSource,
  mockSourcesBackend,
} from "../../../test/sourcesBackend";

// jsdom has no layout; give the scroll container a height so the virtualizer renders rows.
const clientHeight = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientHeight");
beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "clientHeight", {
    configurable: true,
    get: () => 640,
  });
});
afterAll(() => {
  if (clientHeight) Object.defineProperty(HTMLElement.prototype, "clientHeight", clientHeight);
});

const SOURCE = makeSource({ channelCount: 3 });
const CHANNELS: ChannelSummary[] = [
  makeChannel(1, {
    name: "Canal 24 Horas",
    quality: "HD",
    notes: ["Geo-blocked"],
    countryCode: "ES",
    countryName: "Spain",
    languages: [{ code: "es", name: "Spanish" }],
    genres: ["news", "sports"],
  }),
  makeChannel(2),
  makeChannel(3),
];

function backend(channels: ChannelSummary[] = CHANNELS, total = channels.length) {
  return mockSourcesBackend({
    list_sources: () => [SOURCE],
    list_source_channels: (a) => {
      const offset = a.offset as number;
      return {
        total,
        offset,
        items: channels.slice(offset, offset + (a.limit as number)),
        hiddenCount: 0,
      };
    },
    get_channel: (a) => {
      const channel = channels.find((c) => c.id === a.channelId);
      return channel
        ? makeDetail(channel, SOURCE)
        : Promise.reject({ code: "not_found", message: "Not found" });
    },
  });
}

const rowButton = (name: string) =>
  within(screen.getByRole("list", { name: "Channels in Home" })).getByRole("button", {
    name: new RegExp(name),
  });

describe("SourceChannelsPage", () => {
  beforeEach(() => {
    useSourcesStore.setState(initialSourcesState);
  });

  it("shows the shown count and requests the default filter", async () => {
    const calls = backend();
    renderRoute("/settings/sources/src_1");
    expect(await screen.findByRole("heading", { name: "Home" })).toBeInTheDocument();
    expect(await screen.findByText("3 channels shown")).toBeInTheDocument();
    expect(called(calls, "list_source_channels")[0].args).toEqual({
      sourceId: "src_1",
      offset: 0,
      limit: 200,
      filter: "playable",
    });
    // Settings stays active in the nav.
    expect(screen.getByRole("link", { name: "Settings" })).toHaveAttribute("aria-current", "page");
  });

  it("shows name, quality, notes, country, languages and genres, with no Play control", async () => {
    backend();
    renderRoute("/settings/sources/src_1");
    const list = await screen.findByRole("list", { name: "Channels in Home" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(3);
    const first = items[0];
    expect(first).toHaveTextContent("Canal 24 Horas");
    expect(within(first).getByText("HD")).toBeInTheDocument();
    expect(within(first).getByText("Geo-blocked")).toBeInTheDocument();
    expect(first).toHaveTextContent("Spain · Spanish · News, Sports");
    expect(within(first).getByText("Not checked yet")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /play/i })).not.toBeInTheDocument();
  });

  it("opens the detail panel with Enter and closes it with Escape", async () => {
    backend();
    const { user } = renderRoute("/settings/sources/src_1");
    await screen.findByRole("list", { name: "Channels in Home" });
    const button = rowButton("Canal 24 Horas");
    button.focus();
    await user.keyboard("{Enter}");

    const panel = await screen.findByRole("dialog");
    expect(await within(panel).findByText("Originally: Canal 24 Horas [orig]")).toBeInTheDocument();
    expect(within(panel).getByText("https://streams.example.com")).toBeInTheDocument();
    expect(within(panel).getByText("Also in 1 other source")).toBeInTheDocument();
    expect(panel).not.toHaveTextContent("/live/");

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(button).toHaveFocus();
  });

  it("opens the detail panel on click", async () => {
    backend();
    const { user } = renderRoute("/settings/sources/src_1");
    await screen.findByRole("list", { name: "Channels in Home" });
    await user.click(rowButton("Channel 2"));
    expect(await screen.findByText("Originally: Channel 2 [orig]")).toBeInTheDocument();
  });

  it("moves between rows with the arrow keys, Home and End", async () => {
    backend();
    const { user } = renderRoute("/settings/sources/src_1");
    await screen.findByRole("list", { name: "Channels in Home" });
    // Only one row is in the tab order.
    await user.tab();
    while (document.activeElement !== rowButton("Canal 24 Horas")) await user.tab();

    await user.keyboard("{ArrowDown}");
    expect(rowButton("Channel 2")).toHaveFocus();
    await user.keyboard("{End}");
    expect(rowButton("Channel 3")).toHaveFocus();
    await user.keyboard("{ArrowDown}");
    expect(rowButton("Channel 3")).toHaveFocus();
    await user.keyboard("{Home}");
    expect(rowButton("Canal 24 Horas")).toHaveFocus();
    await user.keyboard("{ArrowUp}");
    expect(rowButton("Canal 24 Horas")).toHaveFocus();
  });

  it("shows Source not found with a way back for an unknown source", async () => {
    mockSourcesBackend({
      list_sources: () => [],
      list_source_channels: () =>
        Promise.reject({ code: "not_found", message: "That source no longer exists." }),
    });
    renderRoute("/settings/sources/src_missing");
    expect(await screen.findByRole("heading", { name: "Source not found" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Back to Sources" })).toHaveAttribute(
      "href",
      "/settings",
    );
  });

  it("requests later pages with an offset while scrolling", async () => {
    const many = Array.from({ length: 450 }, (_, i) => makeChannel(i + 1));
    const calls = backend(many);
    renderRoute("/settings/sources/src_1");
    await screen.findByText("450 channels shown");
    expect(called(calls, "list_source_channels")).toHaveLength(1);

    const scroller = screen.getByTestId("channel-scroll");
    Object.defineProperty(scroller, "scrollTop", { configurable: true, value: 440 * 64 });
    fireEvent.scroll(scroller);

    await waitFor(() =>
      expect(called(calls, "list_source_channels").map((c) => c.args.offset)).toContain(400),
    );
    expect(await screen.findByText("Channel 445")).toBeInTheDocument();
  });
});

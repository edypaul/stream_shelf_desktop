// 004 T033 — the shared channel detail panel, opened from Discover
// (contracts/ui.md "Channel detail panel").
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { resetPlayerStore } from "../features/player/playerStore";
import type { ChannelCard, ChannelDetail, ChannelSummary } from "../lib/tauri";
import { resetDiscoverStore } from "../stores/discoverStore";
import { initialScanState, useScanStore } from "../stores/scanStore";
import { initialSourcesState, useSourcesStore } from "../stores/sourcesStore";
import { fakeLayout } from "../test/layout";
import { renderRoute } from "../test/renderRoute";
import {
  NOW,
  called,
  makeChannel,
  makeDetail,
  makeSource,
  mockSourcesBackend,
} from "../test/sourcesBackend";

fakeLayout();

// jsdom has no media pipeline.
vi.mock("../features/player/engine", () => ({ attachEngine: () => ({ destroy: () => {} }) }));

const SOURCE = makeSource();

const toCard = (c: ChannelSummary): ChannelCard => ({
  id: c.id,
  name: c.name,
  countryCode: c.countryCode,
  countryName: c.countryName,
  quality: c.quality,
  healthStatus: c.healthStatus,
  lastCheckedAt: c.lastCheckedAt,
  healthReason: c.healthReason,
  failureKind: c.failureKind,
  cannotPlay: null,
  hasLogo: false,
});

const EURONEWS = makeChannel(1, {
  name: "Euronews",
  countryCode: "FR",
  countryName: "France",
  languages: [
    { code: "en", name: "English" },
    { code: "fr", name: "French" },
  ],
  genres: ["news"],
  quality: "HD",
  healthStatus: "healthy",
  lastCheckedAt: NOW,
});
const PLAIN = makeChannel(2, { name: "Plain TV", healthStatus: "healthy", lastCheckedAt: NOW });
const GONE = makeChannel(3, { name: "Gone TV", healthStatus: "healthy", lastCheckedAt: NOW });
const NEW = makeChannel(4, { name: "New TV" });
/** Listed only through a source that is turned off. */
const OFF = makeChannel(5, { name: "Off TV", healthStatus: "healthy", lastCheckedAt: NOW });

function detailOf(channel: ChannelSummary): ChannelDetail {
  const base = makeDetail(channel, SOURCE);
  if (channel.id === OFF.id) return { ...base, sources: [] };
  if (channel.id === NEW.id) return base;
  if (channel.id === PLAIN.id) {
    return { ...base, originalName: channel.name, groupTitle: null, epgId: null };
  }
  return {
    ...base,
    originalName: "FR: Euronews HD",
    sources: [
      {
        sourceId: "src_1",
        sourceName: "News list",
        attribution: "Imported from news.m3u",
        userProvided: false,
      },
      {
        sourceId: "src_2",
        sourceName: "World catalog",
        attribution: "User-provided",
        userProvided: true,
      },
    ],
  };
}

function backend(extra: Parameters<typeof mockSourcesBackend>[0] = {}) {
  const channels = [EURONEWS, PLAIN, GONE, NEW, OFF];
  return mockSourcesBackend({
    list_sources: () => [SOURCE],
    discover_channels: () => ({
      total: channels.length,
      offset: 0,
      items: channels.map(toCard),
      hiddenByHealth: 0,
    }),
    get_channel: (a) => {
      const c = channels.find((ch) => ch.id === a.channelId && ch.id !== GONE.id);
      return c ? detailOf(c) : Promise.reject({ code: "not_found", message: "Not found" });
    },
    check_channel: (a) => ({
      ...detailOf(channels.find((ch) => ch.id === a.channelId) ?? EURONEWS),
      healthStatus: "unavailable",
      healthReason: "timeout",
      failureKind: "temporary",
      lastCheckedAt: NOW,
    }),
    start_playback: (a) => ({
      status: "ready",
      sessionId: "session_1",
      kind: "hls",
      src: "http://stream.localhost/session_1/0",
      soundNote: null,
      channel: {
        id: a.channelId,
        name: "Euronews",
        healthStatus: "healthy",
        lastCheckedAt: NOW,
        healthReason: null,
        hasLogo: false,
      },
    }),
    // Last, so a test can replace any command.
    ...extra,
  });
}

const cardButton = (name: string) =>
  within(screen.getByRole("grid")).getByRole("button", { name: new RegExp(`^${name},`) });

async function openCard(user: ReturnType<typeof renderRoute>["user"], name: string) {
  await screen.findByRole("grid");
  await user.click(cardButton(name));
  return screen.findByRole("dialog");
}

/** `label → value` of the panel's field list. */
function fields(panel: HTMLElement): Record<string, string> {
  const out: Record<string, string> = {};
  for (const term of within(panel).getAllByRole("term")) {
    out[term.textContent ?? ""] = term.nextElementSibling?.textContent ?? "";
  }
  return out;
}

describe("ChannelDetailPanel", () => {
  beforeEach(() => {
    resetDiscoverStore();
    resetPlayerStore();
    useScanStore.setState(initialScanState);
    useSourcesStore.setState(initialSourcesState);
  });

  it("shows every field, the original name and every source", async () => {
    backend();
    const { user } = renderRoute("/discover");
    const panel = await openCard(user, "Euronews");
    expect(await within(panel).findByRole("heading", { name: "Euronews" })).toHaveAttribute(
      "dir",
      "auto",
    );
    expect(within(panel).getByText("Originally: FR: Euronews HD")).toBeInTheDocument();
    expect(fields(panel)).toMatchObject({
      Country: "France",
      Languages: "English, French",
      Genres: "News",
      Quality: "HD",
      "Catalog group": "News",
    });
    const sources = within(within(panel).getByRole("region", { name: "Sources" })).getAllByRole(
      "listitem",
    );
    expect(sources.map((s) => s.textContent)).toEqual([
      "News list· Imported from news.m3u",
      "World catalogUser-provided",
    ]);
    expect(within(sources[1]).getByText("User-provided")).toBeInTheDocument();
    expect(panel).not.toHaveTextContent(/Also in \d+ other/);
    const play = within(panel).getByRole("button", { name: "Play" });
    // Play comes first, before Check again.
    expect(
      play.compareDocumentPosition(within(panel).getByRole("button", { name: "Check again" })) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(panel).not.toHaveTextContent(/may not play/);
  });

  it("shows Now and Next under the channel's facts when the guide has it (009)", async () => {
    backend({
      get_now_next: (a) =>
        a.channelId === EURONEWS.id
          ? {
              match: "id",
              guideName: "Sample guide",
              now: {
                title: "World Report",
                description: null,
                startAt: "2020-01-01T00:00:00Z",
                endAt: "2099-01-01T00:00:00Z",
              },
              next: null,
            }
          : { match: "none", guideName: null, now: null, next: null },
    });
    const { user } = renderRoute("/discover");
    const panel = await openCard(user, "Euronews");
    const guide = await within(panel).findByRole("region", { name: "TV guide" });
    expect(guide).toHaveTextContent("World Report");
    expect(within(guide).getByRole("progressbar", { name: "Programme progress" })).toBeVisible();
    expect(guide).toHaveTextContent("Guide: Sample guide");
    // After the facts list.
    const facts = within(panel).getAllByRole("term")[0].closest("dl") as HTMLElement;
    expect(facts.compareDocumentPosition(guide) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    await user.keyboard("{Escape}");
    const plain = await openCard(user, "Plain TV");
    await within(plain).findByRole("heading", { name: "Plain TV" });
    expect(within(plain).queryByRole("region", { name: "TV guide" })).toBeNull();
  });

  it("says Unknown for missing values and omits Originally when the name is unchanged", async () => {
    backend();
    const { user } = renderRoute("/discover");
    const panel = await openCard(user, "Plain TV");
    await within(panel).findByRole("heading", { name: "Plain TV" });
    expect(fields(panel)).toMatchObject({
      Country: "Unknown",
      Languages: "Unknown",
      Genres: "Other",
      Quality: "—",
      "Catalog group": "—",
      "EPG ID": "—",
    });
    expect(within(panel).queryByText(/^Originally:/)).toBeNull();
  });

  it("Check again updates the panel and the card", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    const panel = await openCard(user, "Euronews");
    await user.click(await within(panel).findByRole("button", { name: "Check again" }));
    const health = within(panel).getByRole("region", { name: "Health" });
    await waitFor(() =>
      expect(within(health).getByText("Not working", { selector: "[data-health]" })).toBeVisible(),
    );
    expect(called(calls, "check_channel")[0].args).toEqual({ channelId: EURONEWS.id });
    expect(within(panel).getByRole("status")).toHaveTextContent("Check finished: Not working");

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(cardButton("Euronews")).toHaveAccessibleName(/^Euronews, HD, France, Not working/);
  });

  it("Escape and Close return focus to the opening card", async () => {
    backend();
    const { user } = renderRoute("/discover");
    let panel = await openCard(user, "Plain TV");
    await within(panel).findByRole("heading", { name: "Plain TV" });
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(cardButton("Plain TV")).toHaveFocus();

    await user.keyboard("{ArrowLeft}{Enter}");
    panel = await screen.findByRole("dialog");
    await within(panel).findByRole("heading", { name: "Euronews" });
    await user.click(within(panel).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(cardButton("Euronews")).toHaveFocus();
  });

  it("Play starts the channel in the player, and closing returns to Play", async () => {
    const calls = backend();
    const { user } = renderRoute("/discover");
    const panel = await openCard(user, "Euronews");
    await user.click(await within(panel).findByRole("button", { name: "Play" }));
    const player = await screen.findByRole("dialog", { name: "Player: Euronews" });
    expect(called(calls, "start_playback")[0].args).toEqual({ channelId: EURONEWS.id });
    expect(called(calls, "check_channel")).toHaveLength(0);
    await user.click(within(player).getByRole("button", { name: "Close player" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: /^Player/ })).toBeNull());
    expect(within(panel).getByRole("button", { name: "Play" })).toHaveFocus();
  });

  // 006 T016.
  it("offers Add to playlist next to Play", async () => {
    backend();
    const { user } = renderRoute("/discover");
    const panel = await openCard(user, "Euronews");
    const play = await within(panel).findByRole("button", { name: "Play" });
    const add = within(panel).getByRole("button", { name: "Add to playlist" });
    expect(play.parentElement).toBe(add.parentElement);
    await user.click(add);
    expect(await screen.findByRole("menuitem", { name: "New playlist…" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(screen.getByRole("dialog")).toBe(panel);
    expect(add).toHaveFocus();
  });

  it("says a channel may not play when it is Not working or Not checked yet", async () => {
    backend();
    const { user } = renderRoute("/discover");
    let panel = await openCard(user, "New TV");
    await within(panel).findByRole("button", { name: "Play" });
    expect(within(panel).getByText("Not checked yet: it may not play.")).toBeVisible();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    panel = await openCard(user, "Euronews");
    await user.click(await within(panel).findByRole("button", { name: "Check again" }));
    expect(await within(panel).findByText("The last check failed: it may not play.")).toBeVisible();
    expect(within(panel).getByRole("button", { name: "Play" })).toBeInTheDocument();
  });

  it("offers no Play when the channel's source is turned off", async () => {
    backend();
    const { user } = renderRoute("/discover");
    const panel = await openCard(user, "Off TV");
    await within(panel).findByRole("button", { name: "Check again" });
    expect(within(panel).queryByRole("button", { name: "Play" })).toBeNull();
  });

  it("says when the channel is no longer in the sources", async () => {
    backend();
    const { user } = renderRoute("/discover");
    const panel = await openCard(user, "Gone TV");
    expect(
      await within(panel).findByText("This channel is no longer in your sources."),
    ).toBeInTheDocument();
    expect(within(panel).queryByRole("button", { name: "Check again" })).toBeNull();
    expect(within(panel).queryByRole("button", { name: "Play" })).toBeNull();
    const closes = within(panel).getAllByRole("button", { name: "Close" });
    await user.click(closes[closes.length - 1]);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(cardButton("Gone TV")).toHaveTextContent("This channel is no longer in your sources");
    expect(cardButton("Gone TV")).toHaveFocus();
  });
});

// 010 T025: a channel that can't be played here (specs/010 contracts/ui.md "Health label").
describe("ChannelDetailPanel playability", () => {
  beforeEach(() => {
    resetDiscoverStore();
    resetPlayerStore();
    useScanStore.setState(initialScanState);
    useSourcesStore.setState(initialSourcesState);
  });

  it("shows the label and its reason, updates the card, and still offers Play", async () => {
    backend({
      check_channel: () => ({
        ...detailOf(PLAIN),
        healthStatus: "healthy",
        lastCheckedAt: NOW,
        cannotPlay: "video_hevc",
      }),
    });
    const { user } = renderRoute("/discover");
    const panel = await openCard(user, "Plain TV");
    await user.click(await within(panel).findByRole("button", { name: "Check again" }));
    const health = within(panel).getByRole("region", { name: "Health" });
    expect(await within(health).findByText("Working · Can't be played here")).toBeVisible();
    expect(within(health).getByText("Uses H.265 (HEVC) video")).toBeVisible();
    // Play is still offered (FR-015); the player names the format if it fails.
    expect(within(panel).getByRole("button", { name: "Play" })).toBeEnabled();

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(cardButton("Plain TV")).toHaveAccessibleName(/Working · Can't be played here/);
  });
});

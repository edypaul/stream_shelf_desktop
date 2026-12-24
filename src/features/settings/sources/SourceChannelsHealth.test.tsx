// 003 T021 and T043 — the health filter, live rows and the detail panel additions
// (specs/003-stream-validation-scan/contracts/ui.md "Channel list page").
import { screen, waitFor, within } from "@testing-library/react";
import { afterAll, beforeAll, beforeEach, describe, expect, it } from "vitest";
import type {
  ChannelDetail,
  ChannelSummary,
  HealthCheckEntry,
  HealthFilter,
} from "../../../lib/tauri";
import { initialScanState, useScanStore } from "../../../stores/scanStore";
import { initialSourcesState, useSourcesStore } from "../../../stores/sourcesStore";
import { renderRoute } from "../../../test/renderRoute";
import {
  NOW,
  called,
  lastCall,
  deferred,
  emitHealth,
  makeChannel,
  makeDetail,
  makeSource,
  mockSourcesBackend,
} from "../../../test/sourcesBackend";
import { resetSessionFilter } from "./SourceChannelsPage";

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

const hoursAgo = (h: number) => new Date(Date.now() - h * 3_600_000).toISOString();

const CHANNELS: ChannelSummary[] = [
  makeChannel(1, { name: "Alpha", healthStatus: "healthy", lastCheckedAt: hoursAgo(1) }),
  makeChannel(2, {
    name: "Bravo",
    healthStatus: "degraded",
    healthReason: "slow",
    lastCheckedAt: hoursAgo(2),
  }),
  makeChannel(3, {
    name: "Charlie",
    healthStatus: "unavailable",
    healthReason: "timeout",
    failureKind: "temporary",
    lastCheckedAt: hoursAgo(3),
  }),
  makeChannel(4, { name: "Delta" }),
];

const MATCH: Record<HealthFilter, (c: ChannelSummary) => boolean> = {
  playable: (c) =>
    (c.healthStatus === "healthy" || c.healthStatus === "degraded") && c.cannotPlay === null,
  all: () => true,
  unavailable: (c) => c.healthStatus === "unavailable",
  unknown: (c) => c.healthStatus === "unknown" || c.healthStatus === "checking",
  cannot_play: (c) =>
    (c.healthStatus === "healthy" || c.healthStatus === "degraded") && c.cannotPlay !== null,
};

function backend(
  channels: ChannelSummary[] = CHANNELS,
  extra: Parameters<typeof mockSourcesBackend>[0] = {},
  unknown = 1,
) {
  const source = makeSource({
    channelCount: channels.length,
    healthTotals: { healthy: 1, degraded: 1, unavailable: 1, unknown },
  });
  return mockSourcesBackend({
    list_sources: () => [source],
    list_source_channels: (a) => {
      const shown = channels.filter(MATCH[(a.filter as HealthFilter) ?? "playable"]);
      const offset = a.offset as number;
      return {
        total: shown.length,
        offset,
        items: shown.slice(offset, offset + (a.limit as number)),
        hiddenCount: channels.length - shown.length,
      };
    },
    get_channel: (a) =>
      makeDetail(channels.find((c) => c.id === a.channelId) ?? channels[0], source),
    ...extra,
  });
}

const list = () => screen.getByRole("list", { name: "Channels in Home" });
const radio = (name: string) => screen.getByRole("radio", { name });

describe("SourceChannelsPage health", () => {
  beforeEach(() => {
    useSourcesStore.setState(initialSourcesState);
    useScanStore.setState(initialScanState);
    resetSessionFilter();
  });

  it("defaults to Working & unstable and shows the hidden count", async () => {
    const calls = backend();
    renderRoute("/settings/sources/src_1");
    expect(await screen.findByText("2 channels shown")).toBeInTheDocument();
    expect(radio("Working & unstable")).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("radiogroup", { name: "Show" })).toBeInTheDocument();
    const rows = within(list()).getAllByRole("listitem");
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringContaining("Alpha"),
      expect.stringContaining("Bravo"),
    ]);
    expect(within(rows[0]).getByText("Working")).toBeInTheDocument();
    expect(within(rows[0]).getByText("Checked 1 hour ago")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Unstable")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Slow to respond")).toBeInTheDocument();
    expect(called(calls, "list_source_channels")[0].args.filter).toBe("playable");
  });

  it("switches to All from the hidden-count button", async () => {
    const calls = backend();
    const { user } = renderRoute("/settings/sources/src_1");
    await user.click(await screen.findByRole("button", { name: "2 hidden by filter" }));
    expect(await screen.findByText("4 channels shown")).toBeInTheDocument();
    expect(radio("All")).toHaveAttribute("aria-checked", "true");
    expect(lastCall(calls, "list_source_channels")?.args.filter).toBe("all");
    expect(within(list()).getByText("Timed out · May be temporary")).toBeInTheDocument();
  });

  it("moves between filter options with the arrow keys", async () => {
    backend();
    const { user } = renderRoute("/settings/sources/src_1");
    await screen.findByText("2 channels shown");
    // Only the checked option is in the tab order.
    expect(radio("All")).toHaveAttribute("tabindex", "-1");
    radio("Working & unstable").focus();
    await user.keyboard("{ArrowRight}");
    expect(radio("All")).toHaveFocus();
    expect(radio("All")).toHaveAttribute("aria-checked", "true");
    await user.keyboard("{ArrowRight}");
    expect(radio("Not working")).toHaveFocus();
    expect(await screen.findByText("1 channel shown")).toBeInTheDocument();
    // Left from the first wraps to the last: 010's "Can't be played here".
    await user.keyboard("{ArrowLeft}{ArrowLeft}{ArrowLeft}");
    expect(radio("Can't be played here")).toHaveAttribute("aria-checked", "true");
  });

  it("keeps the chosen filter for the session", async () => {
    backend();
    const first = renderRoute("/settings/sources/src_1");
    await first.user.click(await screen.findByRole("radio", { name: "Not working" }));
    first.unmount();
    renderRoute("/settings/sources/src_1");
    expect(await screen.findByRole("radio", { name: "Not working" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
  });

  it("explains an empty default view when nothing is working yet", async () => {
    backend([makeChannel(1), makeChannel(2)], {}, 2);
    renderRoute("/settings/sources/src_1");
    expect(
      await screen.findByText("No working channels yet. Check now to test them."),
    ).toBeInTheDocument();
  });

  it("points at Not working when everything was checked and failed", async () => {
    backend([makeChannel(1, { healthStatus: "unavailable", healthReason: "not_found" })], {}, 0);
    renderRoute("/settings/sources/src_1");
    expect(
      await screen.findByText("No working channels yet. Show Not working to see what failed."),
    ).toBeInTheDocument();
  });

  it("says when another filter matches nothing", async () => {
    backend();
    resetSessionFilter();
    const { user } = renderRoute("/settings/sources/src_1");
    await screen.findByText("2 channels shown");
    await user.click(radio("Not checked yet"));
    await screen.findByText("1 channel shown");
    backend(CHANNELS.slice(0, 3));
    const again = renderRoute("/settings/sources/src_1");
    expect(await again.findByText("No channels match this filter.")).toBeInTheDocument();
  });

  it("updates rows live from channel-health-updated", async () => {
    const calls = backend();
    renderRoute("/settings/sources/src_1");
    await screen.findByText("2 channels shown");
    await waitFor(() => expect(called(calls, "get_scan_status")).toHaveLength(1));

    await emitHealth([
      {
        channelId: "ch_1",
        health: "checking",
        lastCheckedAt: null,
        reason: null,
        failureKind: null,
        cannotPlay: null,
      },
    ]);
    const alpha = within(list()).getAllByRole("listitem")[0];
    expect(await within(alpha).findByText("Checking…")).toBeInTheDocument();

    await emitHealth([
      {
        channelId: "ch_1",
        health: "unavailable",
        lastCheckedAt: NOW,
        reason: "dns_failed",
        failureKind: "temporary",
        cannotPlay: null,
      },
    ]);
    expect(await within(alpha).findByText("Not working")).toBeInTheDocument();
    expect(within(alpha).getByText("Server not found · May be temporary")).toBeInTheDocument();
    expect(within(alpha).getByText("Checked just now")).toBeInTheDocument();
  });
});

describe("Channel detail health (T043)", () => {
  beforeEach(() => {
    useSourcesStore.setState(initialSourcesState);
    useScanStore.setState(initialScanState);
    resetSessionFilter();
  });

  const checks: HealthCheckEntry[] = Array.from({ length: 5 }, (_, i) => ({
    checkedAt: hoursAgo(i + 1),
    status: i === 0 ? "unavailable" : "healthy",
    stage: i === 0 ? "response" : null,
    reason: i === 0 ? "timeout" : null,
    failureKind: i === 0 ? "temporary" : null,
    durationMs: 900,
  }));

  function withDetail(overrides: Partial<ChannelDetail>, extra = {}) {
    const source = makeSource();
    const channel = CHANNELS[2];
    return backend(CHANNELS, {
      get_channel: () => ({ ...makeDetail(channel, source), ...overrides }),
      ...extra,
    });
  }

  async function openCharlie(user: ReturnType<typeof renderRoute>["user"]) {
    await user.click(await screen.findByRole("radio", { name: "All" }));
    await user.click(within(list()).getByRole("button", { name: /Charlie/ }));
    return screen.findByRole("dialog");
  }

  it("shows the reason, May be temporary, next check and recent checks", async () => {
    withDetail({
      nextCheckAt: new Date(Date.now() + 3 * 3_600_000 + 60_000).toISOString(),
      recentChecks: checks,
    });
    const { user } = renderRoute("/settings/sources/src_1");
    const panel = await openCharlie(user);
    const health = await within(panel).findByRole("region", { name: "Health" });
    expect(
      within(health).getByText("Not working", { selector: "[data-health]" }),
    ).toBeInTheDocument();
    expect(within(health).getByText("Timed out · May be temporary")).toBeInTheDocument();
    expect(within(health).getByText("Next check in about 3 hours")).toBeInTheDocument();
    expect(within(health).getByText("Checked 3 hours ago")).toBeInTheDocument();
    const recent = within(health).getAllByRole("listitem");
    expect(recent).toHaveLength(5);
    expect(recent[0]).toHaveTextContent("Not working");
    expect(recent[0]).toHaveTextContent("Timed out");
  });

  it("says Source is off when there is no next check", async () => {
    withDetail({ nextCheckAt: null });
    const { user } = renderRoute("/settings/sources/src_1");
    const panel = await openCharlie(user);
    expect(await within(panel).findByText(/Source is off/)).toBeInTheDocument();
  });

  it("Check again shows Checking…, updates the panel and the row, and announces", async () => {
    const result = deferred<ChannelDetail>();
    const calls = withDetail({}, { check_channel: () => result.promise });
    const { user } = renderRoute("/settings/sources/src_1");
    const panel = await openCharlie(user);
    await user.click(await within(panel).findByRole("button", { name: "Check again" }));

    const busy = within(panel).getByRole("button", { name: "Checking…" });
    expect(busy).toBeDisabled();
    expect(called(calls, "check_channel")[0].args).toEqual({ channelId: "ch_3" });

    result.resolve({
      ...makeDetail(
        {
          ...CHANNELS[2],
          healthStatus: "healthy",
          healthReason: null,
          failureKind: null,
          lastCheckedAt: NOW,
        },
        makeSource(),
      ),
      recentChecks: [{ ...checks[1], checkedAt: NOW }],
    });
    expect(await within(panel).findByRole("button", { name: "Check again" })).toBeEnabled();
    const health = within(panel).getByRole("region", { name: "Health" });
    expect(within(health).getByText("Working", { selector: "[data-health]" })).toBeInTheDocument();
    expect(within(panel).getByRole("status")).toHaveTextContent("Check finished: Working");
    // The row behind the panel shows the new result too.
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const row = within(list()).getByRole("button", { name: /Charlie/ });
    expect(within(row).getByText("Working")).toBeInTheDocument();
  });

  // 005 contracts/ui.md: the per-source list offers Play too.
  it("offers Play in the detail panel", async () => {
    withDetail({});
    const { user } = renderRoute("/settings/sources/src_1");
    const panel = await openCharlie(user);
    await within(panel).findByRole("region", { name: "Health" });
    expect(within(panel).getByRole("button", { name: "Play" })).toBeInTheDocument();
  });
});

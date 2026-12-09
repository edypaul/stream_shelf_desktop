// 003 T035 — scan status indicator (contracts/ui.md "Scan status indicator")
import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { ScanStatus } from "../lib/tauri";
import { NOTHING_DUE, initialScanState, useScanStore } from "../stores/scanStore";
import { useSourcesStore } from "../stores/sourcesStore";
import { initialSettingsState, useSettingsStore } from "../stores/settingsStore";
import { renderRoute } from "../test/renderRoute";
import {
  called,
  emitScanStatus,
  makeScanStatus,
  makeScanSummary,
  makeSource,
  mockSourcesBackend,
  running,
} from "../test/sourcesBackend";

function backend(status: ScanStatus = makeScanStatus()) {
  return mockSourcesBackend({
    get_scan_status: () => status,
    cancel_scan: () => ({ ...status, state: "stopping" }),
    start_scan: () => running({ checked: 0 }),
  });
}

const indicator = () => screen.getByRole("region", { name: "Channel checks" });

async function shown(status: ScanStatus) {
  const calls = backend(status);
  const utils = renderRoute("/");
  await waitFor(() => expect(called(calls, "get_scan_status")).toHaveLength(1));
  return { calls, ...utils };
}

describe("ScanStatusIndicator", () => {
  beforeEach(() => {
    useScanStore.setState({ ...initialScanState, startupRequested: true });
    useSettingsStore.setState(initialSettingsState);
  });

  it("shows Not checked yet and Check now before the first scan", async () => {
    await shown(makeScanStatus());
    expect(within(indicator()).getByText("Not checked yet")).toBeInTheDocument();
    expect(within(indicator()).getByRole("button", { name: "Check now" })).toBeEnabled();
  });

  it("shows the last check time and its counts when idle", async () => {
    await shown(makeScanStatus({ lastScan: makeScanSummary() }));
    expect(await within(indicator()).findByText("Last checked just now")).toBeInTheDocument();
    expect(indicator()).toHaveTextContent(
      "Finished · 1,820 working · 90 unstable · 190 not working",
    );
  });

  it("shows progress as 340 of 2,100 with a progress bar and Stop", async () => {
    await shown(running());
    expect(
      await within(indicator()).findByText("Checking channels — 340 of 2,100"),
    ).toBeInTheDocument();
    const bar = within(indicator()).getByRole("progressbar", { name: "Checking channels" });
    expect(bar).toHaveAttribute("aria-valuenow", "340");
    expect(bar).toHaveAttribute("aria-valuemax", "2100");
    expect(
      within(indicator()).getByRole("button", { name: "Stop checking channels" }),
    ).toBeEnabled();
  });

  it("shows Updating catalogs… while catalogs refresh", async () => {
    await shown(running({ phase: "refreshing_catalogs", due: 0, checked: 0 }));
    expect(await within(indicator()).findByText("Updating catalogs…")).toBeInTheDocument();
    expect(within(indicator()).queryByRole("progressbar")).not.toBeInTheDocument();
  });

  it("disables Stop while stopping", async () => {
    await shown(running({ state: "stopping" }));
    expect(await within(indicator()).findByText("Stopping…")).toBeInTheDocument();
    expect(
      within(indicator()).getByRole("button", { name: "Stop checking channels" }),
    ).toBeDisabled();
  });

  it.each([
    "Check stopped. Results so far were kept.",
    "No internet connection — health was not changed.",
    "The check could not finish. Try again later.",
  ])("shows the notice %s until the next scan", async (notice) => {
    await shown(makeScanStatus({ notice, lastScan: makeScanSummary({ outcome: "stopped" }) }));
    expect(await within(indicator()).findByText(notice)).toBeInTheDocument();
  });

  it("Stop calls cancel_scan", async () => {
    const { calls, user } = await shown(running());
    await user.click(
      await within(indicator()).findByRole("button", { name: "Stop checking channels" }),
    );
    expect(called(calls, "cancel_scan")).toHaveLength(1);
    expect(await within(indicator()).findByText("Stopping…")).toBeInTheDocument();
  });

  it("a late Stop reply does not bring back Stopping… after the scan ended (M2)", async () => {
    const ended = makeScanStatus({
      notice: "Check stopped. Results so far were kept.",
      lastScan: makeScanSummary({ outcome: "stopped" }),
    });
    const calls = mockSourcesBackend({
      get_scan_status: () => running(),
      // The scan ends and its event arrives before the command's own reply.
      cancel_scan: async () => {
        await emitScanStatus(ended);
        return running({ state: "stopping" });
      },
    });
    const { user } = renderRoute("/");
    await waitFor(() => expect(called(calls, "get_scan_status")).toHaveLength(1));
    await user.click(
      await within(indicator()).findByRole("button", { name: "Stop checking channels" }),
    );
    await waitFor(() => expect(useScanStore.getState().busy).toBe(false));
    expect(within(indicator()).getByRole("status")).toHaveTextContent(
      "Check stopped. Results so far were kept.",
    );
    expect(within(indicator()).queryByText("Stopping…")).not.toBeInTheDocument();
    expect(within(indicator()).getByRole("button", { name: "Check now" })).toBeEnabled();
  });

  it("follows scan-status events and announces start and end politely", async () => {
    await shown(makeScanStatus());
    const live = within(indicator()).getByRole("status");
    expect(live).toHaveAttribute("aria-live", "polite");

    await emitScanStatus(running({ checked: 0 }));
    expect(await within(indicator()).findByText("Checking channels — 0 of 2,100")).toBeVisible();
    expect(live).toHaveTextContent("Checking channels started");

    // Per-second progress is not announced.
    await emitScanStatus(running({ checked: 900 }));
    expect(await within(indicator()).findByText("Checking channels — 900 of 2,100")).toBeVisible();
    expect(live).toHaveTextContent("Checking channels started");

    await emitScanStatus(makeScanStatus({ lastScan: makeScanSummary() }));
    await waitFor(() =>
      expect(live).toHaveTextContent("Check finished: 1,820 working, 90 unstable, 190 not working"),
    );
  });

  it("is reached after the navigation items", async () => {
    const { user } = await shown(makeScanStatus());
    await user.click(screen.getByRole("link", { name: "Help" }));
    screen.getByRole("link", { name: "Help" }).focus();
    await user.tab();
    expect(within(indicator()).getByRole("button", { name: "Check now" })).toHaveFocus();
  });

  // Found in specs/008 H2: the message described the last check and stayed after sources
  // changed. The backend now clears it, and the sidebar reads the status again.
  it("drops All channels were checked recently when the sources change", async () => {
    let status = makeScanStatus({ lastScan: makeScanSummary(), notice: NOTHING_DUE });
    mockSourcesBackend({ get_scan_status: () => status });
    useSourcesStore.setState({ sources: [makeSource()] });
    renderRoute("/");
    expect(await within(indicator()).findByText(NOTHING_DUE)).toBeInTheDocument();

    status = { ...status, notice: null };
    act(() => useSourcesStore.setState({ sources: [makeSource(), makeSource({ id: "src_2" })] }));
    await waitFor(() => expect(within(indicator()).queryByText(NOTHING_DUE)).toBeNull());
    expect(within(indicator()).getByRole("button", { name: "Check now" })).toBeEnabled();
  });
});

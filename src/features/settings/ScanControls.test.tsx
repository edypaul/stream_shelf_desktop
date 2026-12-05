// 003 T032 and T043 — Settings → Scanning & playback: Check now / Stop, Check all anyway and
// the last scan summary (contracts/ui.md "Settings → Scanning & playback").
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { ScanStatus } from "../../lib/tauri";
import { initialScanState, useScanStore } from "../../stores/scanStore";
import { initialSettingsState, useSettingsStore } from "../../stores/settingsStore";
import { initialSourcesState, useSourcesStore } from "../../stores/sourcesStore";
import { renderRoute } from "../../test/renderRoute";
import {
  called,
  emitScanStatus,
  makeScanStatus,
  makeScanSummary,
  mockSourcesBackend,
  running,
} from "../../test/sourcesBackend";

function backend(status: ScanStatus = makeScanStatus()) {
  return mockSourcesBackend({
    get_scan_status: () => status,
    start_scan: () => running({ checked: 0 }),
    cancel_scan: () => running({ state: "stopping" }),
  });
}

async function section() {
  return screen.findByRole("region", { name: "Scanning, playback & privacy" });
}

describe("Scan controls in Settings", () => {
  beforeEach(() => {
    useScanStore.setState({ ...initialScanState, startupRequested: true });
    useSettingsStore.setState(initialSettingsState);
    useSourcesStore.setState(initialSourcesState);
  });

  it("Check now starts a scan and turns into Stop", async () => {
    const calls = backend();
    const { user } = renderRoute("/settings");
    const scan = await section();
    expect(within(scan).getByText("Channels have not been checked yet.")).toBeInTheDocument();
    await user.click(within(scan).getByRole("button", { name: "Check now" }));
    expect(called(calls, "start_scan")[0].args).toEqual({ trigger: "manual", force: false });
    const stop = await within(scan).findByRole("button", { name: "Stop checking channels" });
    expect(within(scan).getByText("Checking channels — 0 of 2,100")).toBeInTheDocument();

    await user.click(stop);
    expect(called(calls, "cancel_scan")).toHaveLength(1);
    expect(await within(scan).findByText("Stopping…")).toBeInTheDocument();
  });

  it("offers Check all anyway when nothing was due", async () => {
    const calls = backend(
      makeScanStatus({
        notice: "All channels were checked recently.",
        lastScan: makeScanSummary({ checked: 0, healthy: 0, degraded: 0, unavailable: 0 }),
      }),
    );
    const { user } = renderRoute("/settings");
    const scan = await section();
    expect(
      await within(scan).findByText("All channels were checked recently."),
    ).toBeInTheDocument();
    await user.click(within(scan).getByRole("button", { name: "Check all anyway" }));
    expect(called(calls, "start_scan")[0].args).toEqual({ trigger: "manual", force: true });
  });

  it("shows the last scan summary counts", async () => {
    backend(
      makeScanStatus({ lastScan: makeScanSummary({ catalogsRefreshed: 2, catalogsFailed: 1 }) }),
    );
    renderRoute("/settings");
    const scan = await section();
    await waitFor(() =>
      expect(scan).toHaveTextContent(
        "Last check: just now · 1,820 working · 90 unstable · 190 not working · 2 catalogs updated, 1 failed",
      ),
    );
  });

  it("updates from scan-status events", async () => {
    const calls = backend();
    renderRoute("/settings");
    const scan = await section();
    await waitFor(() => expect(called(calls, "get_scan_status")).toHaveLength(1));
    await emitScanStatus(running({ phase: "refreshing_catalogs", due: 0, checked: 0 }));
    expect(await within(scan).findByText("Updating catalogs…")).toBeInTheDocument();
  });
});

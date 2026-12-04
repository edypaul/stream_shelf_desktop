// 003 T035 — first-scan notice, startup request and scan requests (FR-016, FR-026, SC-003)
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { Settings } from "../lib/tauri";
import { initialScanState, useScanStore } from "../stores/scanStore";
import { initialSettingsState, useSettingsStore } from "../stores/settingsStore";
import { initialSourcesState, useSourcesStore } from "../stores/sourcesStore";
import { renderRoute } from "../test/renderRoute";
import {
  SETTINGS,
  called,
  lastCall,
  makeChannel,
  makeScanStatus,
  makeSource,
  mockSourcesBackend,
  running,
} from "../test/sourcesBackend";

function backend(
  settings: Partial<Settings>,
  extra: Parameters<typeof mockSourcesBackend>[0] = {},
) {
  let current: Settings = { ...SETTINGS, ...settings };
  return mockSourcesBackend({
    get_settings: () => current,
    update_settings: (a) => (current = { ...current, ...(a.patch as Partial<Settings>) }),
    get_scan_status: () => makeScanStatus(),
    start_scan: () => running({ checked: 0 }),
    ...extra,
  });
}

const dialog = () => screen.findByRole("alertdialog", { name: "Check your channels?" });

describe("ScanNoticeDialog", () => {
  beforeEach(() => {
    useScanStore.setState(initialScanState);
    useSettingsStore.setState(initialSettingsState);
    useSourcesStore.setState(initialSourcesState);
  });

  it("appears before the first startup scan, with focus on Continue", async () => {
    const calls = backend({ scanNoticeAcknowledged: false });
    renderRoute("/");
    const notice = await dialog();
    expect(notice).toHaveTextContent(
      "StreamShelf checks each channel by contacting its stream server for a few seconds.",
    );
    expect(notice).toHaveTextContent("shows your IP address to those servers");
    expect(within(notice).getByRole("button", { name: "Continue" })).toHaveFocus();
    expect(called(calls, "start_scan")).toHaveLength(0);
  });

  it("Continue saves the acknowledgement and starts the scan", async () => {
    const calls = backend({ scanNoticeAcknowledged: false });
    const { user } = renderRoute("/");
    await user.click(within(await dialog()).getByRole("button", { name: "Continue" }));
    await waitFor(() => expect(called(calls, "start_scan")).toHaveLength(1));
    expect(called(calls, "update_settings")[0].args).toEqual({
      patch: { scanNoticeAcknowledged: true },
    });
    expect(called(calls, "start_scan")[0].args).toEqual({ trigger: "startup", force: false });
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("Turn off automatic checks saves scanOnStartup: false and starts nothing", async () => {
    const calls = backend({ scanNoticeAcknowledged: false });
    const { user } = renderRoute("/");
    await user.click(
      within(await dialog()).getByRole("button", { name: "Turn off automatic checks" }),
    );
    await waitFor(() => expect(called(calls, "update_settings")).toHaveLength(1));
    expect(called(calls, "update_settings")[0].args).toEqual({ patch: { scanOnStartup: false } });
    expect(called(calls, "start_scan")).toHaveLength(0);
  });

  it("Escape closes it without starting or saving anything", async () => {
    const calls = backend({ scanNoticeAcknowledged: false });
    const { user } = renderRoute("/");
    await dialog();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(called(calls, "update_settings")).toHaveLength(0);
    expect(called(calls, "start_scan")).toHaveLength(0);
  });

  it("is not shown at startup when Scan on startup is off, but is shown for Check now", async () => {
    const calls = backend({ scanNoticeAcknowledged: false, scanOnStartup: false });
    const { user } = renderRoute("/");
    const region = screen.getByRole("region", { name: "Channel checks" });
    await waitFor(() => expect(called(calls, "get_settings").length).toBeGreaterThan(0));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();

    await user.click(within(region).getByRole("button", { name: "Check now" }));
    await user.click(within(await dialog()).getByRole("button", { name: "Continue" }));
    await waitFor(() => expect(called(calls, "start_scan")).toHaveLength(1));
    expect(called(calls, "start_scan")[0].args).toEqual({ trigger: "manual", force: false });
  });

  it("requests the startup scan once per app run", async () => {
    const calls = backend({});
    const first = renderRoute("/");
    await waitFor(() => expect(called(calls, "start_scan")).toHaveLength(1));
    first.unmount();
    renderRoute("/settings");
    await screen.findByRole("heading", { name: "Settings", level: 1 });
    expect(called(calls, "start_scan")).toHaveLength(1);
  });

  it("Check now sends force: false; after a nothing-due scan Check all anyway sends force: true", async () => {
    const calls = backend(
      {},
      {
        get_scan_status: () => makeScanStatus({ notice: "All channels were checked recently." }),
      },
    );
    useScanStore.setState({ startupRequested: true });
    const { user } = renderRoute("/");
    const region = screen.getByRole("region", { name: "Channel checks" });
    await user.click(await within(region).findByRole("button", { name: "Check all anyway" }));
    expect(lastCall(calls, "start_scan")?.args).toEqual({ trigger: "manual", force: true });

    useScanStore.setState({ status: makeScanStatus() });
    await user.click(await within(region).findByRole("button", { name: "Check now" }));
    expect(lastCall(calls, "start_scan")?.args).toEqual({ trigger: "manual", force: false });
  });

  it("shows channel rows before a pending start_scan resolves (SC-003)", async () => {
    Object.defineProperty(HTMLElement.prototype, "clientHeight", {
      configurable: true,
      get: () => 640,
    });
    const source = makeSource({ channelCount: 1 });
    backend(
      {},
      {
        start_scan: () => new Promise(() => {}),
        list_sources: () => [source],
        list_source_channels: () => ({
          total: 1,
          offset: 0,
          items: [makeChannel(1, { name: "Stored channel", healthStatus: "healthy" })],
          hiddenCount: 0,
        }),
      },
    );
    renderRoute("/settings/sources/src_1");
    expect(await screen.findByText("Stored channel")).toBeInTheDocument();
    expect(useScanStore.getState().busy).toBe(true);
  });
});

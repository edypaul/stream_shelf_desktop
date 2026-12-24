// T031 — Settings screen (spec US2, FR-018..FR-022; contracts/ui-routes.md)
import { act, screen, waitFor, within } from "@testing-library/react";
import { mockIPC } from "@tauri-apps/api/mocks";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppError, Settings, SettingsPatch } from "../../lib/tauri";
import { initialAppStatusState, useAppStatusStore } from "../../stores/appStatusStore";
import { initialSettingsState, useSettingsStore } from "../../stores/settingsStore";
import { renderRoute } from "../../test/renderRoute";

const DEFAULTS: Settings = {
  scanOnStartup: true,
  cacheTtlHours: 24,
  maxConcurrentChecks: 8,
  networkTimeoutSecs: 10,
  keepPlaybackHistory: true,
  scanNoticeAcknowledged: true,
  showChannelLogos: false,
  playerVolume: 100,
  playerMuted: false,
};

type Handler = (cmd: string, args: Record<string, unknown>) => unknown;

function mockBackend(overrides: Partial<Record<string, Handler>> = {}) {
  let current = { ...DEFAULTS };
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    const override = overrides[cmd];
    if (override) return override(cmd, a);
    switch (cmd) {
      case "get_settings":
        return current;
      case "update_settings":
        current = { ...current, ...(a.patch as SettingsPatch) };
        return current;
      case "reset_settings":
        current = { ...DEFAULTS };
        return current;
      case "list_playlists":
        return [];
      default:
        return null;
    }
  });
  return calls;
}

type Call = { cmd: string; args: Record<string, unknown> };
const called = (calls: Call[], cmd: string) => calls.filter((c) => c.cmd === cmd);

describe("SettingsPage", () => {
  beforeEach(() => {
    useSettingsStore.setState(initialSettingsState);
    useAppStatusStore.setState(initialAppStatusState);
  });

  it("shows every setting with its default value", async () => {
    mockBackend();
    renderRoute("/settings");
    expect(await screen.findByRole("switch", { name: "Scan on startup" })).toBeChecked();
    expect(screen.getByRole("spinbutton", { name: "Check freshness" })).toHaveValue(24);
    expect(screen.getByRole("spinbutton", { name: "Maximum concurrent checks" })).toHaveValue(8);
    expect(screen.getByRole("spinbutton", { name: "Network timeout" })).toHaveValue(10);
    expect(screen.getByRole("switch", { name: "Keep playback history" })).toBeChecked();
  });

  it.each([
    ["Check freshness", "Allowed: 1–168 hours"],
    ["Maximum concurrent checks", "Allowed: 1–32 checks"],
    ["Network timeout", "Allowed: 2–60 seconds"],
  ])("shows the allowed range of %s, linked to its input (007 T016)", async (name, range) => {
    mockBackend();
    renderRoute("/settings");
    const input = await screen.findByRole("spinbutton", { name });
    expect(input).toHaveAccessibleDescription(expect.stringContaining(range));
  });

  it("auto-saves a toggle and announces Saved", async () => {
    const calls = mockBackend();
    const { user } = renderRoute("/settings");
    await user.click(await screen.findByRole("switch", { name: "Scan on startup" }));
    await waitFor(() =>
      expect(called(calls, "update_settings")[0]?.args).toEqual({
        patch: { scanOnStartup: false },
      }),
    );
    // The Sources section has its own live region too.
    await waitFor(() =>
      expect(screen.getAllByRole("status").map((el) => el.textContent)).toContain("Saved"),
    );
    expect(screen.getByRole("switch", { name: "Scan on startup" })).not.toBeChecked();
  });

  it("saves a number on blur", async () => {
    const calls = mockBackend();
    const { user } = renderRoute("/settings");
    const input = await screen.findByRole("spinbutton", { name: "Network timeout" });
    await user.clear(input);
    await user.type(input, "30");
    await user.tab();
    await waitFor(() =>
      expect(called(calls, "update_settings")[0]?.args).toEqual({
        patch: { networkTimeoutSecs: 30 },
      }),
    );
  });

  it("rejects out-of-range input inline without saving", async () => {
    const calls = mockBackend();
    const { user } = renderRoute("/settings");
    const input = await screen.findByRole("spinbutton", { name: "Network timeout" });
    await user.clear(input);
    await user.type(input, "0{Enter}");
    expect(input).toHaveAccessibleDescription(
      expect.stringContaining("Network timeout must be between 2 and 60 seconds."),
    );
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(called(calls, "update_settings")).toHaveLength(0);
  });

  it("shows a backend validation error inline", async () => {
    const backendError: AppError = {
      code: "validation",
      field: "cacheTtlHours",
      message: "Check freshness must be between 1 and 168 hours.",
    };
    mockBackend({
      update_settings: () => {
        throw backendError;
      },
    });
    const { user } = renderRoute("/settings");
    const input = await screen.findByRole("spinbutton", { name: "Check freshness" });
    await user.clear(input);
    await user.type(input, "48");
    await user.tab();
    await waitFor(() =>
      expect(input).toHaveAccessibleDescription(expect.stringContaining(backendError.message)),
    );
  });

  it("restores defaults only after confirmation", async () => {
    const calls = mockBackend();
    const { user } = renderRoute("/settings");
    await user.click(await screen.findByRole("switch", { name: "Keep playback history" }));
    await waitFor(() => expect(called(calls, "update_settings")).toHaveLength(1));

    await user.click(screen.getByRole("button", { name: "Restore defaults" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(called(calls, "reset_settings")).toHaveLength(0);

    await user.click(within(dialog).getByRole("button", { name: "Restore" }));
    await waitFor(() => expect(called(calls, "reset_settings")).toHaveLength(1));
    expect(await screen.findByRole("switch", { name: "Keep playback history" })).toBeChecked();
  });

  it("cancelling the restore dialog changes nothing", async () => {
    const calls = mockBackend();
    const { user } = renderRoute("/settings");
    await user.click(await screen.findByRole("button", { name: "Restore defaults" }));
    await user.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cancel" }),
    );
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(called(calls, "reset_settings")).toHaveLength(0);
  });

  it("Keep playback history no longer says it takes effect later (005 T044)", async () => {
    mockBackend();
    renderRoute("/settings");
    const toggle = await screen.findByRole("switch", { name: "Keep playback history" });
    expect(screen.queryByText("Takes effect in a future update")).toBeNull();
    expect(toggle).toHaveAccessibleDescription(
      "Remember the channels you play on this device, for Recently Played.",
    );
  });

  it("turning history off with history asks whether to delete it (005 T044)", async () => {
    const calls = mockBackend({
      list_recent: () => ({ total: 3, offset: 0, items: [] }),
      clear_playback_history: () => null,
    });
    const { user } = renderRoute("/settings");
    const toggle = await screen.findByRole("switch", { name: "Keep playback history" });
    await user.click(toggle);
    const dialog = await screen.findByRole("alertdialog", {
      name: "Delete playback history too?",
    });
    expect(dialog).toHaveTextContent("Recently Played has 3 channels.");
    // Saved as off before the answer.
    expect(called(calls, "update_settings")[0].args).toEqual({
      patch: { keepPlaybackHistory: false },
    });

    await user.click(within(dialog).getByRole("button", { name: "Keep history" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(called(calls, "clear_playback_history")).toHaveLength(0);
    expect(toggle).not.toBeChecked();
    expect(toggle).toHaveFocus();

    // On again, then off again: Delete clears it.
    await user.click(toggle);
    await waitFor(() => expect(toggle).toBeChecked());
    await user.click(toggle);
    await user.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Delete" }),
    );
    await waitFor(() => expect(called(calls, "clear_playback_history")).toHaveLength(1));
    expect(called(calls, "update_settings").map((c) => c.args.patch)).toEqual([
      { keepPlaybackHistory: false },
      { keepPlaybackHistory: true },
      { keepPlaybackHistory: false },
    ]);
  });

  it("turning history off with no history asks nothing (005 T044)", async () => {
    const calls = mockBackend({ list_recent: () => ({ total: 0, offset: 0, items: [] }) });
    const { user } = renderRoute("/settings");
    await user.click(await screen.findByRole("switch", { name: "Keep playback history" }));
    await waitFor(() => expect(called(calls, "list_recent")).toHaveLength(1));
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("offers Show channel logos, off by default, in the privacy section (004 T043)", async () => {
    mockBackend();
    renderRoute("/settings");
    const toggle = await screen.findByRole("switch", { name: "Show channel logos" });
    expect(toggle).not.toBeChecked();
    expect(toggle).toHaveAccessibleDescription(
      "Logos are downloaded from the servers listed in your catalogs. Those servers can see your IP address. Turning this off deletes downloaded logos.",
    );
    expect(
      screen.getByRole("heading", { level: 2, name: "Scanning, playback & privacy" }),
    ).toBeInTheDocument();
  });

  it("turns Show channel logos on, and Restore defaults turns it off (004 T043)", async () => {
    const calls = mockBackend();
    const { user } = renderRoute("/settings");
    await user.click(await screen.findByRole("switch", { name: "Show channel logos" }));
    await waitFor(() =>
      expect(called(calls, "update_settings")[0]?.args).toEqual({
        patch: { showChannelLogos: true },
      }),
    );
    expect(screen.getByRole("switch", { name: "Show channel logos" })).toBeChecked();

    await user.click(screen.getByRole("button", { name: "Restore defaults" }));
    await user.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Restore" }),
    );
    await waitFor(() => expect(called(calls, "reset_settings")).toHaveLength(1));
    await waitFor(() =>
      expect(screen.getByRole("switch", { name: "Show channel logos" })).not.toBeChecked(),
    );
    expect(useSettingsStore.getState().settings?.showChannelLogos).toBe(false);
  });

  it("shows an error if settings cannot be loaded", async () => {
    const spy = vi.fn(() => {
      throw { code: "data_store_unavailable", message: "Your local data could not be opened." };
    });
    mockBackend({ get_settings: spy });
    renderRoute("/settings");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Your local data could not be opened.",
    );
  });
});

// 006 T063 — Settings → Playlists (contracts/ui.md "Settings").
describe("Settings → Playlists", () => {
  beforeEach(() => {
    useSettingsStore.setState(initialSettingsState);
    useAppStatusStore.setState(initialAppStatusState);
  });

  const section = () => screen.getByRole("region", { name: "Playlists" });

  it("comes after Sources and TV guide and disables Export all… without playlists", async () => {
    mockBackend();
    renderRoute("/settings");
    await screen.findByRole("region", { name: "Playlists" });
    const regions = screen.getAllByRole("region").map((r) => r.getAttribute("aria-labelledby"));
    // 009: TV guide sits between Sources and Playlists.
    expect(regions.indexOf("settings-guides")).toBe(regions.indexOf("settings-sources") + 1);
    expect(regions.indexOf("settings-playlists")).toBe(regions.indexOf("settings-guides") + 1);
    expect(section()).toHaveTextContent("Back up your playlists or move them to another device.");
    expect(within(section()).getByRole("button", { name: "Import playlists…" })).toBeEnabled();
    expect(within(section()).getByRole("button", { name: "Export all…" })).toBeDisabled();
  });

  it("Export all… and Import playlists… use the same commands as My Playlists", async () => {
    const calls = mockBackend({
      list_playlists: () => [
        {
          id: "pl_1",
          name: "Morning News",
          description: "",
          entryCount: 3,
          createdAt: "2026-12-01T08:00:00.000Z",
          updatedAt: "2026-12-01T08:00:00.000Z",
        },
      ],
      export_playlists: () => ({ status: "cancelled" }),
      preview_playlist_import: () => {
        throw { code: "importRejected", message: "This file is larger than 10 MB." };
      },
    });
    const { user } = renderRoute("/settings");
    const exportAll = await within(
      await screen.findByRole("region", { name: "Playlists" }),
    ).findByRole("button", { name: "Export all…" });
    await waitFor(() => expect(exportAll).toBeEnabled());
    await user.click(exportAll);
    await waitFor(() => expect(called(calls, "export_playlists")).toHaveLength(1));
    expect(called(calls, "export_playlists")[0].args).toEqual({ playlistIds: null });

    await user.click(within(section()).getByRole("button", { name: "Import playlists…" }));
    const alert = await screen.findByRole("alertdialog", { name: "This file can't be imported" });
    expect(alert).toHaveTextContent("This file is larger than 10 MB.");
    expect(called(calls, "preview_playlist_import")).toHaveLength(1);
  });

  // 008 T015: Home's "Add a source" and "Manage sources" open Settings at Sources.
  it("focuses the Sources heading when opened at that section", async () => {
    mockBackend();
    const { router } = renderRoute("/help");
    await act(() => router.navigate("/settings", { state: { focusSection: "settings-sources" } }));
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: "Sources" })).toHaveFocus(),
    );
  });
});

// T041 — status gate: recovery screen vs shell (spec US3, FR-017; contracts/ui-routes.md;
// 007 contracts/ui.md "Recovery screen")
import { render, screen } from "@testing-library/react";
import { mockIPC } from "@tauri-apps/api/mocks";
import { beforeEach, describe, expect, it } from "vitest";
import type { AppStatus } from "../lib/tauri";
import { initialAppStatusState, useAppStatusStore } from "../stores/appStatusStore";
import { App } from "./App";

const DATA_DIR = "C:\\Users\\Test\\AppData\\Roaming\\dev.streamshelf.desktop";

const ready: AppStatus = {
  appVersion: "0.1.0",
  schemaVersion: 1,
  supportedSchemaVersion: 1,
  dataStore: { state: "ready" },
  dataDir: DATA_DIR,
};

const corrupt: AppStatus = {
  ...ready,
  schemaVersion: null,
  dataStore: {
    state: "error",
    code: "data_store_corrupt",
    message: "StreamShelf can't read its data. The file may be damaged. Nothing has been deleted.",
    recovery: {
      canRestore: false,
      latestBackupAt: null,
      canStartEmpty: true,
      canOpenFolder: true,
    },
  },
};

function mockStatus(status: AppStatus) {
  mockIPC((cmd) => (cmd === "get_app_status" ? status : null));
}

describe("App", () => {
  beforeEach(() => {
    useAppStatusStore.setState(initialAppStatusState);
    window.location.hash = "";
  });

  it("renders the shell when the data store is ready", async () => {
    mockStatus(ready);
    render(<App />);
    expect(await screen.findByRole("navigation", { name: "Primary" })).toBeVisible();
  });

  it("renders the recovery screen with its message and actions, and no navigation", async () => {
    mockStatus(corrupt);
    render(<App />);
    expect(
      await screen.findByRole("heading", { level: 1, name: "StreamShelf can't read its data" }),
    ).toBeVisible();
    expect(screen.getByText(/The file may be damaged/)).toBeVisible();
    expect(screen.getByRole("button", { name: "Start with empty data" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Open the data folder" })).toBeVisible();
    expect(screen.queryByRole("navigation", { name: "Primary" })).not.toBeInTheDocument();
  });

  it("offers only Quit when the status itself can't be read", async () => {
    mockIPC(() => {
      throw new Error("bridge down");
    });
    render(<App />);
    expect(
      await screen.findByRole("heading", { level: 1, name: "StreamShelf can't read its data" }),
    ).toBeVisible();
    expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual(["Quit"]);
  });
});

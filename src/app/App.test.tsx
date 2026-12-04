// T041 — status gate: error screen vs shell (spec US3, FR-017; contracts/ui-routes.md)
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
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
    message: "Your StreamShelf data file appears to be damaged and could not be opened.",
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

  it("renders the error screen with message and data folder, and no navigation", async () => {
    mockStatus(corrupt);
    render(<App />);
    expect(
      await screen.findByRole("heading", { level: 1, name: "Your data could not be opened" }),
    ).toBeVisible();
    expect(screen.getByText(/appears to be damaged/)).toBeVisible();
    expect(screen.getByText(DATA_DIR)).toBeVisible();
    expect(screen.queryByRole("navigation", { name: "Primary" })).not.toBeInTheDocument();
  });

  it("copies the data folder path", async () => {
    mockStatus(corrupt);
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Copy data folder path" }));
    expect(await navigator.clipboard.readText()).toBe(DATA_DIR);
    expect(await screen.findByText("Copied")).toBeVisible();
  });
});

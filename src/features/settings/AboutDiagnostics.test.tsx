// T042 — About & diagnostics (spec US3, FR-024)
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { beforeEach, describe, expect, it } from "vitest";
import { Toaster } from "../../components/Toaster";
import { resetToasts, useToastStore } from "../../components/toastStore";
import type { AppStatus } from "../../lib/tauri";
import { AboutDiagnostics, DIAGNOSTICS_SAVED } from "./AboutDiagnostics";

const status: AppStatus = {
  appVersion: "0.1.0",
  schemaVersion: 1,
  supportedSchemaVersion: 1,
  dataStore: { state: "ready" },
  dataDir: "C:\\Users\\Test\\AppData\\Roaming\\dev.streamshelf.desktop",
};

function valueOf(term: string) {
  const list = screen.getByRole("region", { name: "About & diagnostics" });
  const dt = within(list).getByText(term, { selector: "dt" });
  return dt.nextElementSibling?.textContent;
}

describe("AboutDiagnostics", () => {
  it("shows version, data store status, schema version, and data folder", () => {
    render(<AboutDiagnostics status={status} />);
    expect(valueOf("App version")).toBe("0.1.0");
    expect(valueOf("Data store")).toBe("Ready");
    expect(valueOf("Schema version")).toBe("1 (supports up to 1)");
    expect(valueOf("Data folder")).toBe(status.dataDir);
  });

  it("shows Error when the data store is unavailable", () => {
    render(
      <AboutDiagnostics
        status={{
          ...status,
          schemaVersion: null,
          dataStore: {
            state: "error",
            code: "data_store_too_new",
            message: "x",
            recovery: {
              canRestore: false,
              latestBackupAt: null,
              canStartEmpty: false,
              canOpenFolder: true,
            },
          },
        }}
      />,
    );
    expect(valueOf("Data store")).toBe("Error");
    expect(valueOf("Schema version")).toBe("Unknown (supports up to 1)");
  });

  // 007 T029: Save diagnostics report… and Open log folder (contracts/ui.md).
  describe("diagnostics actions", () => {
    beforeEach(() => resetToasts());

    function backend(save: () => unknown) {
      const calls: string[] = [];
      mockIPC((cmd) => {
        calls.push(cmd);
        return cmd === "save_diagnostics_report" ? save() : null;
      });
      return calls;
    }

    function renderWithToasts() {
      render(
        <>
          <AboutDiagnostics status={status} />
          <Toaster />
        </>,
      );
    }

    it("saves a report through its command and shows the toast", async () => {
      const calls = backend(() => ({ status: "saved" }));
      const user = userEvent.setup();
      renderWithToasts();
      await user.click(screen.getByRole("button", { name: "Save diagnostics report…" }));
      expect(await screen.findByText(DIAGNOSTICS_SAVED)).toBeVisible();
      expect(DIAGNOSTICS_SAVED).toBe(
        "Diagnostics report saved. It has no names or addresses; read it before you send it.",
      );
      expect(calls).toEqual(["save_diagnostics_report"]);
    });

    it("shows nothing when the save is cancelled", async () => {
      const calls = backend(() => ({ status: "cancelled" }));
      const user = userEvent.setup();
      renderWithToasts();
      const button = screen.getByRole("button", { name: "Save diagnostics report…" });
      await user.click(button);
      await waitFor(() => expect(button).toBeEnabled());
      expect(calls).toEqual(["save_diagnostics_report"]);
      expect(useToastStore.getState().toasts).toEqual([]);
    });

    it("shows a failed save as an error toast", async () => {
      backend(() => {
        throw { code: "internal", message: "The file could not be saved: the disk is full." };
      });
      const user = userEvent.setup();
      renderWithToasts();
      await user.click(screen.getByRole("button", { name: "Save diagnostics report…" }));
      expect(
        await screen.findByText("The file could not be saved: the disk is full."),
      ).toBeVisible();
    });

    it("opens the log folder through its command", async () => {
      const calls = backend(() => null);
      const user = userEvent.setup();
      renderWithToasts();
      await user.click(screen.getByRole("button", { name: "Open log folder" }));
      await waitFor(() => expect(calls).toEqual(["open_log_folder"]));
    });
  });
});

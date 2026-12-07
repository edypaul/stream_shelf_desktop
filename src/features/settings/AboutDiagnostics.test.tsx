// T042 — About & diagnostics (spec US3, FR-024)
import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { AppStatus } from "../../lib/tauri";
import { AboutDiagnostics } from "./AboutDiagnostics";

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
});

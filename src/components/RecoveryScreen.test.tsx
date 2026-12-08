// 007 T015 — recovery screen (contracts/ui.md "Recovery screen", data-model.md "Recovery").
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { describe, expect, it } from "vitest";
import type { Recovery } from "../lib/tauri";
import { RecoveryScreen } from "./RecoveryScreen";

const MESSAGE =
  "StreamShelf can't read its data. The file may be damaged. Nothing has been deleted.";

const corruptWithBackup: Recovery = {
  canRestore: true,
  latestBackupAt: "2026-12-07T09:30:00+01:00",
  canStartEmpty: true,
  canOpenFolder: true,
};

type Calls = { cmd: string; args: unknown }[];

function backend(handlers: Record<string, (args: unknown) => unknown> = {}): Calls {
  const calls: Calls = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    return handlers[cmd]?.(args) ?? null;
  });
  return calls;
}

function buttonNames(): string[] {
  return screen.getAllByRole("button").map((b) => b.textContent ?? "");
}

describe("RecoveryScreen", () => {
  it.each<[string, Recovery, string[]]>([
    [
      "damaged, with a readable backup",
      corruptWithBackup,
      [
        "Restore the latest backup",
        "Start with empty data",
        "Open the data folder",
        "Save diagnostics report…",
        "Quit",
      ],
    ],
    [
      "damaged, with no readable backup",
      { ...corruptWithBackup, canRestore: false, latestBackupAt: null },
      ["Start with empty data", "Open the data folder", "Save diagnostics report…", "Quit"],
    ],
    [
      "newer, failed upgrade or failed backup",
      { canRestore: false, latestBackupAt: null, canStartEmpty: false, canOpenFolder: true },
      ["Open the data folder", "Save diagnostics report…", "Quit"],
    ],
    [
      "unwritable data folder",
      { canRestore: false, latestBackupAt: null, canStartEmpty: false, canOpenFolder: false },
      ["Save diagnostics report…", "Quit"],
    ],
  ])("shows only the actions that apply: %s", (_name, recovery, expected) => {
    backend();
    render(<RecoveryScreen message={MESSAGE} recovery={recovery} />);
    expect(buttonNames()).toEqual(expected);
  });

  it("focuses the heading and shows the message", () => {
    backend();
    render(<RecoveryScreen message={MESSAGE} recovery={corruptWithBackup} />);
    const heading = screen.getByRole("heading", {
      level: 1,
      name: "StreamShelf can't read its data",
    });
    expect(heading).toHaveFocus();
    expect(screen.getByText(MESSAGE)).toBeVisible();
  });

  it("says when the backup was made", () => {
    backend();
    render(<RecoveryScreen message={MESSAGE} recovery={corruptWithBackup} />);
    const restore = screen.getByRole("button", { name: "Restore the latest backup" });
    expect(restore).toHaveAccessibleDescription(/^From .*2026.*\.$/);
  });

  it("asks before starting with empty data", async () => {
    const calls = backend({ recover_data_store: () => new Promise(() => {}) });
    const user = userEvent.setup();
    render(<RecoveryScreen message={MESSAGE} recovery={corruptWithBackup} />);

    await user.click(screen.getByRole("button", { name: "Start with empty data" }));
    let dialog = screen.getByRole("alertdialog", { name: "Start with empty data?" });
    expect(dialog).toHaveTextContent(
      "Your current data file will be kept in the data folder under a new name.",
    );
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(calls.filter((c) => c.cmd === "recover_data_store")).toHaveLength(0);

    await user.click(screen.getByRole("button", { name: "Start with empty data" }));
    dialog = screen.getByRole("alertdialog", { name: "Start with empty data?" });
    await user.click(within(dialog).getByRole("button", { name: "Start with empty data" }));
    expect(calls.filter((c) => c.cmd === "recover_data_store")).toEqual([
      { cmd: "recover_data_store", args: { action: "start_empty" } },
    ]);
  });

  it("shows Restoring… and disables the buttons while a restore runs", async () => {
    const calls = backend({ recover_data_store: () => new Promise(() => {}) });
    const user = userEvent.setup();
    render(<RecoveryScreen message={MESSAGE} recovery={corruptWithBackup} />);

    await user.click(screen.getByRole("button", { name: "Restore the latest backup" }));
    expect(screen.getByRole("status")).toHaveTextContent("Restoring…");
    for (const button of screen.getAllByRole("button")) {
      expect(button).toBeDisabled();
    }
    expect(calls).toContainEqual({
      cmd: "recover_data_store",
      args: { action: "restore_latest" },
    });
  });

  it("shows an error in an alert and enables the buttons again", async () => {
    backend({
      recover_data_store: () => {
        throw { code: "validation", message: "No backup could be read." };
      },
    });
    const user = userEvent.setup();
    render(<RecoveryScreen message={MESSAGE} recovery={corruptWithBackup} />);

    await user.click(screen.getByRole("button", { name: "Restore the latest backup" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("No backup could be read.");
    expect(screen.getByRole("status")).toHaveTextContent("");
    expect(screen.getByRole("button", { name: "Restore the latest backup" })).toBeEnabled();
  });

  it("opens the data folder and quits through their commands", async () => {
    const calls = backend();
    const user = userEvent.setup();
    render(<RecoveryScreen message={MESSAGE} recovery={corruptWithBackup} />);

    await user.click(screen.getByRole("button", { name: "Open the data folder" }));
    await user.click(screen.getByRole("button", { name: "Quit" }));
    await waitFor(() => expect(calls.map((c) => c.cmd)).toEqual(["open_data_folder", "quit_app"]));
  });

  it("shows a folder error in an alert", async () => {
    backend({
      open_data_folder: () => {
        throw { code: "internal", message: "The folder couldn't be opened." };
      },
    });
    const user = userEvent.setup();
    render(<RecoveryScreen message={MESSAGE} recovery={corruptWithBackup} />);
    await user.click(screen.getByRole("button", { name: "Open the data folder" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The folder couldn't be opened.");
  });

  // 007 T032: the report can be saved from the recovery screen too.
  it("saves a diagnostics report and says so in the status line", async () => {
    const calls = backend({ save_diagnostics_report: () => ({ status: "saved" }) });
    const user = userEvent.setup();
    render(<RecoveryScreen message={MESSAGE} recovery={corruptWithBackup} />);
    await user.click(screen.getByRole("button", { name: "Save diagnostics report…" }));
    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent(
        "Diagnostics report saved. It has no names or addresses; read it before you send it.",
      ),
    );
    expect(calls.map((c) => c.cmd)).toEqual(["save_diagnostics_report"]);
  });

  it("says nothing when the report save is cancelled", async () => {
    const calls = backend({ save_diagnostics_report: () => ({ status: "cancelled" }) });
    const user = userEvent.setup();
    render(<RecoveryScreen message={MESSAGE} recovery={corruptWithBackup} />);
    await user.click(screen.getByRole("button", { name: "Save diagnostics report…" }));
    await waitFor(() => expect(calls.map((c) => c.cmd)).toEqual(["save_diagnostics_report"]));
    expect(screen.getByRole("status")).toHaveTextContent("");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});

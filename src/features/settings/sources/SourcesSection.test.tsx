// T019 — Settings → Sources: add a playlist file (spec US1; contracts/ui.md "Sources section")
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { ImportOutcome } from "../../../lib/tauri";
import { initialSourcesState, useSourcesStore } from "../../../stores/sourcesStore";
import { renderRoute } from "../../../test/renderRoute";
import {
  called,
  deferred,
  makeReport,
  makeSource,
  mockSourcesBackend,
  sectionOf,
} from "../../../test/sourcesBackend";

const imported = (): ImportOutcome => ({
  status: "imported",
  source: makeSource(),
  report: makeReport(),
});

const statusTexts = () => screen.getAllByRole("status").map((el) => el.textContent);

async function openAddDialog(user: ReturnType<typeof renderRoute>["user"]) {
  await user.click(await screen.findByRole("button", { name: "Add playlist file…" }));
  return screen.findByRole("dialog", { name: "Add a playlist file" });
}

describe("SourcesSection", () => {
  beforeEach(() => {
    useSourcesStore.setState(initialSourcesState);
  });

  it("shows the empty state when there are no sources", async () => {
    mockSourcesBackend();
    renderRoute("/settings");
    expect(await screen.findByRole("heading", { name: "Sources" })).toBeInTheDocument();
    expect(
      await screen.findByText(
        "No sources yet. Add a playlist file or a catalog address to get started.",
      ),
    ).toBeInTheDocument();
  });

  it("does nothing when the file picker is cancelled", async () => {
    const calls = mockSourcesBackend({
      add_source_from_file: () => ({ status: "cancelled" }),
    });
    const { user } = renderRoute("/settings");
    const dialog = await openAddDialog(user);
    await user.click(within(dialog).getByRole("button", { name: "Choose file…" }));

    await waitFor(() => expect(called(calls, "add_source_from_file")).toHaveLength(1));
    expect(called(calls, "add_source_from_file")[0].args).toEqual({ displayName: null });
    // The dialog stays open so the user can try again; nothing else changes.
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Sources" })).not.toBeInTheDocument();
    expect(statusTexts()).not.toContainEqual(expect.stringMatching(/Imported/));
  });

  it("adds the source, shows the report and announces the result", async () => {
    const calls = mockSourcesBackend({ add_source_from_file: imported });
    const { user } = renderRoute("/settings");
    const dialog = await openAddDialog(user);
    await user.type(within(dialog).getByRole("textbox", { name: "Name" }), "  Home  ");
    await user.click(within(dialog).getByRole("button", { name: "Choose file…" }));

    const list = await screen.findByRole("list", { name: "Sources" });
    expect(called(calls, "add_source_from_file")[0].args).toEqual({ displayName: "Home" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    const row = within(list).getByRole("listitem", { name: "Home" });
    expect(within(row).getByRole("heading", { name: "Home" })).toBeInTheDocument();
    expect(row).toHaveTextContent("free-tv.m3u");
    expect(row).toHaveTextContent("11 channels");
    expect(row).toHaveTextContent("Imported just now");
    expect(row).toHaveTextContent("11 added · 10 skipped");

    const report = sectionOf(screen.getByRole("heading", { name: "Last import: Home" }));
    expect(within(report).getByText("Added").nextSibling).toHaveTextContent("11");
    expect(within(report).getByText("Duplicates combined").nextSibling).toHaveTextContent("1");
    expect(within(report).getByText("Skipped").nextSibling).toHaveTextContent("10");
    expect(report).toHaveTextContent("Missing stream URL: 6");
    expect(report).toHaveTextContent("Line 42: Missing stream URL");
    expect(report).toHaveTextContent("…and 8 more");

    expect(statusTexts()).toContain("Imported 11 channels from free-tv.m3u. 10 entries skipped.");
  });

  it("shows a rejection as an alert and adds nothing", async () => {
    mockSourcesBackend({
      add_source_from_file: () =>
        Promise.reject({
          code: "import_rejected",
          message: "This file is larger than 20 MB.",
          rejectReason: "too_large",
        }),
    });
    const { user } = renderRoute("/settings");
    const dialog = await openAddDialog(user);
    await user.click(within(dialog).getByRole("button", { name: "Choose file…" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("This file is larger than 20 MB.");
    expect(screen.queryByRole("list", { name: "Sources" })).not.toBeInTheDocument();
    expect(
      screen.getByText("No sources yet. Add a playlist file or a catalog address to get started."),
    ).toBeInTheDocument();
  });

  it("disables Add and Update while an import is running", async () => {
    const pending = deferred<ImportOutcome>();
    mockSourcesBackend({
      list_sources: () => [makeSource({ id: "src_0", displayName: "Existing" })],
      add_source_from_file: () => pending.promise,
    });
    const { user } = renderRoute("/settings");
    const dialog = await openAddDialog(user);
    await user.click(within(dialog).getByRole("button", { name: "Choose file…" }));

    expect(await within(dialog).findByText("Importing…")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Choose file…" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Add playlist file…", hidden: true })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Update from file…", hidden: true })).toBeDisabled();

    pending.resolve(imported());
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Add playlist file…" })).toBeEnabled(),
    );
    expect(screen.getAllByRole("button", { name: "Update from file…" })[0]).toBeEnabled();
  });

  it("keeps importing after the dialog is closed", async () => {
    const pending = deferred<ImportOutcome>();
    mockSourcesBackend({ add_source_from_file: () => pending.promise });
    const { user } = renderRoute("/settings");
    const dialog = await openAddDialog(user);
    await user.click(within(dialog).getByRole("button", { name: "Choose file…" }));
    await within(dialog).findByText("Importing…");

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    pending.resolve(imported());
    const list = await screen.findByRole("list", { name: "Sources" });
    expect(within(list).getByRole("heading", { name: "Home" })).toBeInTheDocument();
  });
});

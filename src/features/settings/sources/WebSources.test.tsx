// 003 T032 and T048 — health totals on source rows, web source rows, Refresh now and the
// Add catalog dialog (contracts/ui.md "Settings → Sources (changes)").
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { ImportOutcome, RefreshOutcome, SourceSummary } from "../../../lib/tauri";
import { initialScanState, useScanStore } from "../../../stores/scanStore";
import { initialSourcesState, useSourcesStore } from "../../../stores/sourcesStore";
import { renderRoute } from "../../../test/renderRoute";
import {
  NOW,
  called,
  deferred,
  makeReport,
  makeSource,
  mockSourcesBackend,
} from "../../../test/sourcesBackend";

const WEB = makeSource({
  id: "src_web",
  displayName: "Free TV",
  fileName: "free.m3u",
  format: "m3u",
  kind: "web",
  catalogDisplay: "lists.example.com/free.m3u",
  lastRefreshAt: NOW,
});

async function rowOf(name: string) {
  const list = await screen.findByRole("list", { name: "Sources" });
  return within(list).getByRole("listitem", { name });
}

describe("Source rows (003)", () => {
  beforeEach(() => {
    useSourcesStore.setState(initialSourcesState);
    useScanStore.setState({ ...initialScanState, startupRequested: true });
  });

  it("shows a File pill and health totals without zero counts", async () => {
    mockSourcesBackend({
      list_sources: () => [
        makeSource({ healthTotals: { healthy: 1204, degraded: 31, unavailable: 0, unknown: 12 } }),
      ],
    });
    renderRoute("/settings");
    const row = await rowOf("Home");
    expect(within(row).getByText("File")).toBeInTheDocument();
    expect(within(row).getByText("1,204 working · 31 unstable · 12 not checked")).toBeVisible();
    expect(row).not.toHaveTextContent("0 not working");
    expect(within(row).getByRole("button", { name: "Update from file…" })).toBeInTheDocument();
  });

  it("shows a web source with its address, refresh time and Refresh now", async () => {
    mockSourcesBackend({ list_sources: () => [WEB] });
    renderRoute("/settings");
    const row = await rowOf("Free TV");
    expect(within(row).getByText("Web")).toBeInTheDocument();
    expect(within(row).getByText("lists.example.com/free.m3u")).toBeInTheDocument();
    expect(within(row).getByText("Refreshed just now")).toBeInTheDocument();
    expect(within(row).getByRole("button", { name: "Refresh now" })).toBeInTheDocument();
    expect(within(row).queryByRole("button", { name: "Update from file…" })).toBeNull();
  });

  it("shows the refresh failure line", async () => {
    mockSourcesBackend({
      list_sources: () => [
        { ...WEB, lastRefreshError: { reason: "server_error", at: NOW } } satisfies SourceSummary,
      ],
    });
    renderRoute("/settings");
    const row = await rowOf("Free TV");
    expect(row).toHaveTextContent("Last refresh failed: Server error (just now)");
  });

  it("Refresh now shows No changes when the catalog did not change", async () => {
    const calls = mockSourcesBackend({
      list_sources: () => [WEB],
      refresh_source: (): RefreshOutcome => ({ status: "not_modified", source: WEB }),
    });
    const { user } = renderRoute("/settings");
    const row = await rowOf("Free TV");
    await user.click(within(row).getByRole("button", { name: "Refresh now" }));
    expect(called(calls, "refresh_source")[0].args).toEqual({ sourceId: "src_web" });
    expect(await within(row).findByText(/No changes ·/)).toBeInTheDocument();
    expect(row).toHaveTextContent("No changes · Refreshed just now");
  });

  it("Refresh now with an updated catalog shows the report", async () => {
    const report = makeReport({ fileName: "free.m3u", added: 3, updated: 2, removed: 1 });
    mockSourcesBackend({
      list_sources: () => [WEB],
      refresh_source: (): RefreshOutcome => ({ status: "updated", source: WEB, report }),
    });
    const { user } = renderRoute("/settings");
    const row = await rowOf("Free TV");
    await user.click(within(row).getByRole("button", { name: "Refresh now" }));
    expect(await screen.findByRole("heading", { name: "Last import: Free TV" })).toBeVisible();
    expect(
      screen
        .getAllByRole("status")
        .some((s) => /Refreshed Free TV: 3 added/.test(s.textContent ?? "")),
    ).toBe(true);
  });

  it("a failed refresh reloads the source to show the recorded error", async () => {
    let source: SourceSummary = WEB;
    mockSourcesBackend({
      list_sources: () => [source],
      refresh_source: () => {
        source = { ...WEB, lastRefreshError: { reason: "timeout", at: NOW } };
        return Promise.reject({
          code: "import_rejected",
          message: "Couldn't download the catalog from lists.example.com: Timed out.",
        });
      },
    });
    const { user } = renderRoute("/settings");
    const row = await rowOf("Free TV");
    await user.click(within(row).getByRole("button", { name: "Refresh now" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("lists.example.com: Timed out.");
    await waitFor(() => expect(row).toHaveTextContent("Last refresh failed: Timed out (just now)"));
  });
});

describe("AddCatalogDialog", () => {
  beforeEach(() => {
    useSourcesStore.setState(initialSourcesState);
    useScanStore.setState({ ...initialScanState, startupRequested: true });
  });

  async function open(user: ReturnType<typeof renderRoute>["user"]) {
    await user.click(await screen.findByRole("button", { name: "Add catalog from web address…" }));
    return screen.findByRole("dialog", { name: "Add a catalog from the web" });
  }

  it("has an Address field, an optional Name and the permission hint", async () => {
    mockSourcesBackend();
    const { user } = renderRoute("/settings");
    const dialog = await open(user);
    expect(within(dialog).getByRole("textbox", { name: "Address" })).toBeRequired();
    expect(within(dialog).getByRole("textbox", { name: "Name (optional)" })).not.toBeRequired();
    expect(dialog).toHaveAccessibleDescription("Only add catalogs you are allowed to use.");
  });

  it("shows Downloading… with the buttons disabled, then closes and lists the source", async () => {
    const pending = deferred<ImportOutcome>();
    let sources: SourceSummary[] = [];
    const calls = mockSourcesBackend({
      list_sources: () => sources,
      add_source_from_url: () => pending.promise,
    });
    const { user } = renderRoute("/settings");
    const dialog = await open(user);
    await user.type(
      within(dialog).getByRole("textbox", { name: "Address" }),
      "https://lists.example.com/free.m3u",
    );
    await user.type(within(dialog).getByRole("textbox", { name: "Name (optional)" }), "Free TV");
    await user.click(within(dialog).getByRole("button", { name: "Add" }));

    expect(await within(dialog).findByText("Downloading…")).toBeVisible();
    expect(within(dialog).getByRole("button", { name: "Add" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toBeDisabled();
    expect(called(calls, "add_source_from_url")[0].args).toEqual({
      url: "https://lists.example.com/free.m3u",
      displayName: "Free TV",
    });

    sources = [WEB];
    pending.resolve({ status: "imported", source: WEB, report: makeReport() });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await rowOf("Free TV")).toBeInTheDocument();
  });

  it("shows errors inline and stays open", async () => {
    mockSourcesBackend({
      add_source_from_url: () =>
        Promise.reject({
          code: "import_rejected",
          rejectReason: "blocked_address",
          message:
            "This address points to your own computer or local network, so it can't be used.",
        }),
    });
    const { user } = renderRoute("/settings");
    const dialog = await open(user);
    const address = within(dialog).getByRole("textbox", { name: "Address" });
    await user.type(address, "http://192.168.1.10/list.m3u");
    await user.click(within(dialog).getByRole("button", { name: "Add" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("your own computer or local network");
    expect(address).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("asks for an address before sending anything", async () => {
    const calls = mockSourcesBackend();
    const { user } = renderRoute("/settings");
    const dialog = await open(user);
    await user.click(within(dialog).getByRole("button", { name: "Add" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Enter the catalog's web address.",
    );
    expect(called(calls, "add_source_from_url")).toHaveLength(0);
  });
});

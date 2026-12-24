// T041 — Manage a source: rename, on/off, update, remove (spec US3; contracts/ui.md "Source row")
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { GuideSummary, SourceSummary } from "../../../lib/tauri";
import { initialGuidesState, useGuidesStore } from "../../../stores/guidesStore";
import { initialSourcesState, useSourcesStore } from "../../../stores/sourcesStore";
import { renderRoute } from "../../../test/renderRoute";
import {
  NOW,
  called,
  makeReport,
  makeSource,
  mockSourcesBackend,
  sectionOf,
} from "../../../test/sourcesBackend";

function backend(overrides: Parameters<typeof mockSourcesBackend>[0] = {}) {
  let source: SourceSummary = makeSource();
  return mockSourcesBackend({
    list_sources: () => [source],
    rename_source: (a) => (source = { ...source, displayName: a.displayName as string }),
    set_source_enabled: (a) => (source = { ...source, enabled: a.enabled as boolean }),
    remove_source: () => null,
    ...overrides,
  });
}

async function row() {
  const list = await screen.findByRole("list", { name: "Sources" });
  return within(list).getByRole("listitem", { name: "Home" });
}

describe("SourceRow", () => {
  beforeEach(() => {
    useSourcesStore.setState(initialSourcesState);
    useGuidesStore.setState(initialGuidesState);
  });

  it("renames inline: Enter saves", async () => {
    const calls = backend();
    const { user } = renderRoute("/settings");
    await user.click(await screen.findByRole("button", { name: "Rename Home" }));
    const input = screen.getByRole("textbox", { name: "Source name" });
    expect(input).toHaveFocus();
    await user.clear(input);
    await user.type(input, "News pack{Enter}");

    expect(await screen.findByRole("heading", { name: "News pack" })).toBeInTheDocument();
    expect(called(calls, "rename_source")[0].args).toEqual({
      sourceId: "src_1",
      displayName: "News pack",
    });
  });

  it("renames inline: Escape cancels", async () => {
    const calls = backend();
    const { user } = renderRoute("/settings");
    await user.click(await screen.findByRole("button", { name: "Rename Home" }));
    await user.type(screen.getByRole("textbox", { name: "Source name" }), " extra{Escape}");

    expect(screen.getByRole("heading", { name: "Home" })).toBeInTheDocument();
    expect(called(calls, "rename_source")).toHaveLength(0);
  });

  it("links the validation message to the name field", async () => {
    const calls = backend();
    const { user } = renderRoute("/settings");
    await user.click(await screen.findByRole("button", { name: "Rename Home" }));
    const input = screen.getByRole("textbox", { name: "Source name" });
    await user.clear(input);
    await user.keyboard("{Enter}");

    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(input).toHaveAccessibleDescription("Source name must be 1–80 characters.");
    expect(called(calls, "rename_source")).toHaveLength(0);
  });

  it("turning a source off keeps its channels and disables View channels", async () => {
    const calls = backend();
    const { user } = renderRoute("/settings");
    const item = await row();
    expect(within(item).getByRole("link", { name: "View channels" })).toBeInTheDocument();

    const toggle = within(item).getByRole("switch", { name: "Use this source Home" });
    expect(toggle).toBeChecked();
    await user.click(toggle);

    await waitFor(() => expect(toggle).not.toBeChecked());
    expect(called(calls, "set_source_enabled")[0].args).toEqual({
      sourceId: "src_1",
      enabled: false,
    });
    expect(item).toHaveTextContent("Off: channels kept");
    expect(item).toHaveTextContent("11 channels");
    expect(within(item).getByRole("button", { name: "View channels" })).toBeDisabled();
  });

  it("Update from file shows the new report", async () => {
    const report = makeReport({ added: 1, updated: 2, unchanged: 9, removed: 1, skipped: [] });
    backend({
      update_source_from_file: () => ({
        status: "imported",
        source: makeSource({ channelCount: 12, lastReport: report }),
        report,
      }),
    });
    const { user } = renderRoute("/settings");
    const item = await row();
    await user.click(within(item).getByRole("button", { name: "Update from file…" }));

    const panel = sectionOf(await screen.findByRole("heading", { name: "Last import: Home" }));
    expect(within(panel).getByText("Updated").nextSibling).toHaveTextContent("2");
    expect(within(panel).getByText("Unchanged").nextSibling).toHaveTextContent("9");
    expect(within(panel).getByText("Removed").nextSibling).toHaveTextContent("1");
    expect(item).toHaveTextContent("12 channels");
    expect(screen.getAllByRole("status").map((el) => el.textContent)).toContain(
      "Updated Home: 1 added, 2 updated, 1 removed. 0 entries skipped.",
    );
  });

  it("a cancelled update changes nothing", async () => {
    const calls = backend({ update_source_from_file: () => ({ status: "cancelled" }) });
    const { user } = renderRoute("/settings");
    const item = await row();
    await user.click(within(item).getByRole("button", { name: "Update from file…" }));

    await waitFor(() => expect(called(calls, "update_source_from_file")).toHaveLength(1));
    expect(screen.queryByRole("heading", { name: /Last import/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(item).toHaveTextContent("11 channels");
  });

  it("Remove asks first, with focus on Cancel", async () => {
    const calls = backend();
    const { user } = renderRoute("/settings");
    const item = await row();
    await user.click(within(item).getByRole("button", { name: "Remove" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Remove Home?" });
    expect(dialog).toHaveTextContent(
      "Its 11 channels will be deleted from StreamShelf. Playlist entries that refer to them stay, marked Not in your sources.",
    );
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(called(calls, "remove_source")).toHaveLength(0);
    expect(screen.getByRole("list", { name: "Sources" })).toBeInTheDocument();
  });

  it("Remove takes the row out", async () => {
    const calls = backend();
    const { user } = renderRoute("/settings");
    const item = await row();
    await user.click(within(item).getByRole("button", { name: "Remove" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));

    expect(
      await screen.findByText(
        "No sources yet. Add a playlist file or a catalog address to get started.",
      ),
    ).toBeInTheDocument();
    expect(called(calls, "remove_source")[0].args).toEqual({ sourceId: "src_1" });
  });

  // 007 T047 (contracts/ui.md "Settings → Sources", research.md R16).
  it("shows Added by you for a source the user added, and no Terms button", async () => {
    backend();
    renderRoute("/settings");
    const item = await row();
    expect(within(item).getByText("Added by you")).toBeInTheDocument();
    expect(within(item).queryByRole("button", { name: /^Terms for/ })).not.toBeInTheDocument();
  });

  it("shows the attribution and opens the terms page from the backend", async () => {
    const calls = mockSourcesBackend({
      list_sources: () => [
        makeSource({
          attribution: "Channel list by Example Org, CC0",
          hasTerms: true,
          termsHost: "example.org",
        }),
      ],
      open_source_terms: () => null,
    });
    const { user } = renderRoute("/settings");
    const item = await row();
    expect(within(item).getByText("Channel list by Example Org, CC0")).toBeInTheDocument();
    expect(within(item).queryByText("Added by you")).not.toBeInTheDocument();

    await user.click(within(item).getByRole("button", { name: "Terms for Home (example.org)" }));
    await waitFor(() =>
      expect(called(calls, "open_source_terms")[0].args).toEqual({ sourceId: "src_1" }),
    );
  });

  // 009 T025 (contracts/ui.md "Settings → Sources", research.md R10).
  describe("TV guide the playlist names", () => {
    const OFFER = { display: "guides.example.com/uk.xml.gz" };
    const GUIDE: GuideSummary = {
      id: "gs_1",
      name: "guides.example.com",
      kind: "web",
      display: OFFER.display,
      attribution: null,
      enabled: true,
      addedAt: NOW,
      lastReadAt: NOW,
      lastReport: null,
      lastError: null,
    };

    function offerBackend(answer: () => unknown) {
      let added = false;
      return mockSourcesBackend({
        list_sources: () => [makeSource({ guideOffer: added ? null : OFFER })],
        list_guides: () => (added ? [GUIDE] : []),
        add_guide_from_source: () => {
          const a = answer();
          added = (a as { status?: string }).status === "read";
          return a;
        },
      });
    }

    const READ = () => ({
      status: "read",
      guide: GUIDE,
      report: {
        guideChannels: 3,
        programmesKept: 40,
        outsideWindow: 0,
        matchedChannels: 2,
        withoutOffset: 0,
        skipped: [],
      },
    });

    it("offers the guide with its host and path, and Cancel fetches nothing", async () => {
      const calls = offerBackend(READ);
      const { user } = renderRoute("/settings");
      const item = await row();
      expect(item).toHaveTextContent(
        "This playlist names a TV guide: guides.example.com/uk.xml.gz",
      );
      await user.click(within(item).getByRole("button", { name: "Add this guide" }));
      const dialog = await screen.findByRole("alertdialog", {
        name: "Add the TV guide from guides.example.com/uk.xml.gz?",
      });
      expect(dialog).toHaveTextContent("StreamShelf will download it now.");
      expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
      await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
      expect(called(calls, "add_guide_from_source")).toHaveLength(0);
    });

    it("Add reads the guide, and the offer goes away", async () => {
      const calls = offerBackend(READ);
      const { user } = renderRoute("/settings");
      const item = await row();
      await user.click(within(item).getByRole("button", { name: "Add this guide" }));
      await user.click(
        within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Add" }),
      );
      await waitFor(() =>
        expect(called(calls, "add_guide_from_source")[0]?.args).toEqual({ sourceId: "src_1" }),
      );
      await waitFor(() => expect(item).not.toHaveTextContent("This playlist names a TV guide"));
      expect(within(item).queryByRole("button", { name: "Add this guide" })).toBeNull();
      expect(useGuidesStore.getState().guides).toEqual([GUIDE]);
    });

    it("a refusal is shown in plain words and the offer stays", async () => {
      offerBackend(() => ({
        status: "refused",
        reason: "download_failed",
        message: "The guide couldn't be downloaded.",
      }));
      const { user } = renderRoute("/settings");
      const item = await row();
      await user.click(within(item).getByRole("button", { name: "Add this guide" }));
      await user.click(
        within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Add" }),
      );
      await waitFor(() =>
        expect(useGuidesStore.getState().error).toBe("The guide couldn't be downloaded."),
      );
      expect(within(item).getByRole("button", { name: "Add this guide" })).toBeEnabled();
    });

    it("shows no offer when the playlist names no guide", async () => {
      backend();
      renderRoute("/settings");
      const item = await row();
      expect(item).not.toHaveTextContent("TV guide");
    });
  });
});

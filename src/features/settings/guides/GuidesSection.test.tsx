// 009 T015 — Settings → TV guide (contracts/ui.md "Settings → TV guide").
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import type { GuideOutcome, GuideReport, GuideSummary } from "../../../lib/tauri";
import { initialGuidesState, useGuidesStore } from "../../../stores/guidesStore";
import { renderRoute } from "../../../test/renderRoute";
import { NOW, called, mockSourcesBackend } from "../../../test/sourcesBackend";

const REPORT: GuideReport = {
  guideChannels: 1240,
  programmesKept: 38900,
  outsideWindow: 12,
  matchedChannels: 860,
  withoutOffset: 0,
  skipped: [{ reason: "unknown_channel", count: 3 }],
};

function guide(overrides: Partial<GuideSummary> = {}): GuideSummary {
  return {
    id: "gs_1",
    name: "Evening guide",
    kind: "file",
    display: "evening.xml",
    attribution: null,
    enabled: true,
    addedAt: NOW,
    lastReadAt: NOW,
    lastReport: REPORT,
    lastError: null,
    ...overrides,
  };
}

const section = async () =>
  (await screen.findByRole("heading", { level: 2, name: "TV guide" })).closest(
    "section",
  ) as HTMLElement;

describe("GuidesSection", () => {
  beforeEach(() => {
    useGuidesStore.setState(initialGuidesState);
  });

  it("says there are no guides yet", async () => {
    mockSourcesBackend({ list_guides: () => [] });
    renderRoute("/settings");
    const s = await section();
    expect(s).toHaveTextContent("StreamShelf comes with no guides.");
    expect(await within(s).findByText("No guides yet.")).toBeVisible();
  });

  it("shows each guide's credit, origin, counts and last failure", async () => {
    mockSourcesBackend({
      list_guides: () => [
        guide(),
        guide({
          id: "gs_2",
          name: "Web guide",
          kind: "web",
          display: "guides.example.com/uk.xml.gz",
          attribution: "Example Guides",
          lastError: { reason: "download_failed", at: NOW },
        }),
      ],
    });
    renderRoute("/settings");
    const list = await screen.findByRole("list", { name: "TV guides" });
    const [file, web] = within(list).getAllByRole("listitem");
    expect(file).toHaveTextContent("Added by you");
    expect(file).toHaveTextContent("File evening.xml");
    expect(file).toHaveTextContent(
      "1,240 guide channels · 38,900 programmes · 860 of your channels matched when read",
    );
    expect(within(file).getByRole("button", { name: /Update from file/ })).toBeEnabled();
    expect(web).toHaveTextContent("Example Guides");
    expect(web).toHaveTextContent("Web guides.example.com/uk.xml.gz");
    expect(web).toHaveTextContent("Last refresh failed: download failed");
    expect(within(web).getByRole("button", { name: "Refresh now" })).toBeEnabled();
  });

  it("adds a guide from a file and announces the result", async () => {
    let guides: GuideSummary[] = [];
    const calls = mockSourcesBackend({
      list_guides: () => guides,
      add_guide_from_file: (): GuideOutcome => {
        guides = [guide()];
        return { status: "read", guide: guide(), report: REPORT };
      },
    });
    const { user } = renderRoute("/settings");
    const s = await section();
    await user.click(within(s).getByRole("button", { name: "Add guide file…" }));
    expect(await within(s).findByRole("heading", { name: "Evening guide" })).toBeVisible();
    expect(called(calls, "add_guide_from_file")[0].args).toEqual({ name: null });
    expect(within(s).getByRole("status")).toHaveTextContent(
      "Guide read: 38,900 programmes, 860 of your channels matched.",
    );
  });

  it("adds a guide from an address and shows a refusal in the dialog", async () => {
    mockSourcesBackend({
      list_guides: () => [],
      add_guide_from_url: (): GuideOutcome => ({
        status: "refused",
        reason: "unsafe_xml",
        message: "The guide uses XML features StreamShelf doesn't accept.",
      }),
    });
    const { user } = renderRoute("/settings");
    const s = await section();
    await user.click(within(s).getByRole("button", { name: "Add guide from web address…" }));
    const dialog = await screen.findByRole("dialog", { name: "Add a TV guide from the web" });
    await user.click(within(dialog).getByRole("button", { name: "Add" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent("Enter the guide's web address.");
    await user.type(within(dialog).getByLabelText("Address"), "https://example.com/g.xml");
    await user.click(within(dialog).getByRole("button", { name: "Add" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "The guide uses XML features StreamShelf doesn't accept.",
    );
  });

  it("turns a guide off, and removes it after confirming", async () => {
    let current = guide();
    const calls = mockSourcesBackend({
      list_guides: () => [current],
      set_guide_enabled: (a) => (current = { ...current, enabled: a.enabled as boolean }),
      remove_guide: () => null,
    });
    const { user } = renderRoute("/settings");
    const row = within(await screen.findByRole("list", { name: "TV guides" })).getByRole(
      "listitem",
    );
    await user.click(within(row).getByRole("switch", { name: /Use this guide/ }));
    expect(await within(row).findByText("Off: programmes kept")).toBeVisible();
    expect(called(calls, "set_guide_enabled")[0].args).toEqual({ guideId: "gs_1", enabled: false });

    await user.click(within(row).getByRole("button", { name: "Remove" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remove Evening guide?" });
    expect(dialog).toHaveTextContent("Its programmes will be deleted. Channels are not affected.");
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    expect(await screen.findByText("No guides yet.")).toBeVisible();
  });

  it("disables other reads while one runs", async () => {
    let finish: (o: GuideOutcome) => void = () => {};
    mockSourcesBackend({
      list_guides: () => [guide({ kind: "web", display: "a.test/g.xml" })],
      refresh_guide: () =>
        new Promise<GuideOutcome>((resolve) => {
          finish = resolve;
        }),
    });
    const { user } = renderRoute("/settings");
    const s = await section();
    await user.click(await within(s).findByRole("button", { name: "Refresh now" }));
    expect(await within(s).findByRole("button", { name: "Reading…" })).toBeDisabled();
    expect(within(s).getByRole("button", { name: "Add guide file…" })).toBeDisabled();
    finish({ status: "not_modified", guide: guide({ kind: "web", display: "a.test/g.xml" }) });
    await waitFor(() =>
      expect(within(s).getByRole("button", { name: "Refresh now" })).toBeEnabled(),
    );
    expect(within(s).getByRole("status")).toHaveTextContent("The guide hasn't changed.");
  });
});

// 007 T048 — the Help page (contracts/ui.md "Help", research.md R15).
import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { useShortcutsStore } from "../../components/shortcutsStore";
import { SHORTCUTS } from "../../lib/shortcuts";
import { useAppStatusStore } from "../../stores/appStatusStore";
import { renderRoute } from "../../test/renderRoute";
import { FAILURES } from "../player/failures";
import { HELP_SECTIONS } from "./HelpPage";

/** research.md R15, in order, with 009's TV guide. */
const R15 = [
  "Getting started",
  "Sources",
  "TV guide",
  "Health labels",
  "Playing",
  "Playlists and files",
  "Keyboard shortcuts",
  "Privacy",
  "Legal and usage",
  "Troubleshooting",
  "About this version",
];

const main = () => screen.getByRole("main");

/** The section that holds the level-2 heading `name`. */
async function sectionOf(name: string): Promise<HTMLElement> {
  const heading = await screen.findByRole("heading", { level: 2, name });
  const found = heading.closest("section");
  if (!found) throw new Error(`no section for ${name}`);
  return found;
}

describe("HelpPage", () => {
  beforeEach(() => {
    useShortcutsStore.setState({ open: false, returnTo: null });
    useAppStatusStore.setState({ status: null });
  });

  it("lists every section in the contents, each with an h2 and an anchor", async () => {
    renderRoute("/help");
    expect(await screen.findByRole("heading", { level: 1, name: "Help" })).toBeInTheDocument();
    expect(HELP_SECTIONS.map((s) => s.title)).toEqual(R15);

    const contents = screen.getByRole("navigation", { name: "Contents" });
    const links = within(contents).getAllByRole("link");
    expect(links.map((l) => l.textContent)).toEqual(R15);

    const h2s = within(main()).getAllByRole("heading", { level: 2 });
    expect(h2s.map((h) => h.textContent)).toEqual(R15);
    for (const [i, link] of links.entries()) {
      const anchor = (link.getAttribute("href") ?? "").slice(1);
      const target = document.getElementById(anchor);
      expect(target?.tagName, anchor).toBe("SECTION");
      if (target) expect(within(target).getAllByRole("heading", { level: 2 })[0]).toBe(h2s[i]);
    }
  });

  it("moves focus to a section from the contents without leaving the page", async () => {
    const { user, router } = renderRoute("/help");
    const contents = await screen.findByRole("navigation", { name: "Contents" });
    await user.click(within(contents).getByRole("link", { name: "Troubleshooting" }));
    expect(screen.getByRole("heading", { level: 2, name: "Troubleshooting" })).toHaveFocus();
    expect(router.state.location.pathname).toBe("/help");
  });

  it("renders the shortcut registry, and opens it as a dialog", async () => {
    const { user } = renderRoute("/help");
    const section = await sectionOf("Keyboard shortcuts");
    const rows = within(section).getAllByRole("row");
    // One header row per area table, plus one row per shortcut.
    const headers = within(section).getAllByRole("columnheader", { name: "Keys" }).length;
    expect(rows.length - headers).toBe(SHORTCUTS.length);
    for (const s of SHORTCUTS) {
      expect(within(section).getAllByText(s.action).length).toBeGreaterThan(0);
    }

    await user.click(within(section).getByRole("button", { name: "Show as a dialog" }));
    const dialog = await screen.findByRole("dialog", { name: "Keyboard shortcuts" });
    expect(dialog).toBeVisible();
    // The page and the dialog never share element IDs.
    const ids = [...document.querySelectorAll("[id]")].map((e) => e.id);
    expect(new Set(ids).size).toBe(ids.length);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("has no live links to outside pages", async () => {
    renderRoute("/help");
    await screen.findByRole("heading", { level: 1, name: "Help" });
    for (const link of within(main()).getAllByRole("link")) {
      expect(link.getAttribute("href"), link.textContent ?? "").toMatch(/^#help-[a-z-]+$/);
    }
    expect(main().innerHTML).not.toMatch(/https?:\/\//);
  });

  it("explains the TV guide and that guides are only read when the user added them", async () => {
    renderRoute("/help");
    const guide = await sectionOf("TV guide");
    expect(guide).toHaveTextContent("StreamShelf comes with no guides");
    expect(guide).toHaveTextContent("tvg-id");
    expect(guide).toHaveTextContent("6 hours ago to 3 days ahead");
    expect(guide).toHaveTextContent("Nothing is downloaded until you choose it");
    expect(await sectionOf("Privacy")).toHaveTextContent("TV guides you added from a web address");
  });

  // 010 T033: what plays, and the "Can't be played here" label.
  it("explains transport streams, radio and Can't be played here", async () => {
    renderRoute("/help");
    const playing = await sectionOf("Playing");
    expect(playing).toHaveTextContent("MPEG-TS streams");
    expect(playing).toHaveTextContent("internet radio");
    expect(playing).toHaveTextContent("continue from the live point");
    const health = await sectionOf("Health labels");
    expect(health).toHaveTextContent("Working · Can't be played here");
    expect(health).toHaveTextContent("Uses H.265 (HEVC) video");
    expect(health).toHaveTextContent(
      "for example “Uses H.265 (HEVC) video”, “DASH stream”, “FLV stream”. These channels",
    );
  });

  it("explains every player failure message", async () => {
    renderRoute("/help");
    const section = await sectionOf("Troubleshooting");
    for (const f of Object.values(FAILURES)) {
      expect(within(section).getByText(f.message)).toBeInTheDocument();
    }
    expect(within(section).getByText(FAILURES.unreachable.advice)).toBeInTheDocument();
    // 010: the codec message.
    expect(
      within(section).getByText("This channel uses a video format StreamShelf can't play."),
    ).toBeInTheDocument();
  });

  it("shows the version, signing status and checksum note", async () => {
    useAppStatusStore.setState({
      status: {
        appVersion: "1.0.0",
        schemaVersion: 1,
        supportedSchemaVersion: 1,
        dataStore: { state: "ready" },
        dataDir: "C:/data",
      },
    });
    renderRoute("/help");
    const section = await sectionOf("About this version");
    expect(section).toHaveTextContent("This is StreamShelf 1.0.0.");
    expect(section).toHaveTextContent("isn't code-signed yet");
    expect(section).toHaveTextContent("Get-FileHash -Algorithm SHA256");
  });

  // 008 T015: Home's "How it works" opens Help at Getting started.
  it("focuses a section's heading when opened at it", async () => {
    const { router } = renderRoute("/settings");
    await act(() =>
      router.navigate("/help", { state: { focusSection: "help-getting-started-title" } }),
    );
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: "Getting started" })).toHaveFocus(),
    );
  });
});

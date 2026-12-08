// 007 T034 — the Keyboard shortcuts dialog (contracts/ui.md "Keyboard shortcuts dialog").
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { SHORTCUT_AREAS, SHORTCUTS } from "../lib/shortcuts";
import { renderRoute } from "../test/renderRoute";
import { useShortcutsStore } from "./shortcutsStore";

const dialog = () => screen.findByRole("dialog", { name: "Keyboard shortcuts" });

describe("ShortcutsDialog", () => {
  beforeEach(() => useShortcutsStore.setState({ open: false, returnTo: null }));

  it("opens with F1 and returns focus on Esc", async () => {
    const { user } = renderRoute("/");
    const home = screen.getByRole("link", { name: "Home" });
    home.focus();
    await user.keyboard("{F1}");
    expect(await dialog()).toBeVisible();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(home).toHaveFocus();
  });

  it("opens with ? outside text fields", async () => {
    const { user } = renderRoute("/");
    screen.getByRole("link", { name: "Settings" }).focus();
    await user.keyboard("?");
    expect(await dialog()).toBeVisible();
  });

  it("types ? in a search box instead of opening", async () => {
    const { user } = renderRoute("/discover");
    const search = await screen.findByRole("searchbox", { name: "Search channels" });
    await user.click(search);
    await user.keyboard("?");
    expect(search).toHaveValue("?");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    // F1 still works there.
    await user.keyboard("{F1}");
    expect(await dialog()).toBeVisible();
  });

  it("shows one table per area with keys as kbd, and closes with Close", async () => {
    const { user } = renderRoute("/");
    screen.getByRole("link", { name: "Home" }).focus();
    await user.keyboard("{F1}");
    const d = await dialog();
    const tables = within(d).getAllByRole("table");
    expect(tables.map((t) => t.getAttribute("aria-labelledby"))).toEqual(
      SHORTCUT_AREAS.map((a) => `shortcuts-${a.toLowerCase()}`),
    );
    for (const [i, area] of SHORTCUT_AREAS.entries()) {
      expect(within(tables[i]).getAllByRole("row")).toHaveLength(
        SHORTCUTS.filter((s) => s.area === area).length + 1,
      );
    }
    const firstRow = within(tables[0]).getAllByRole("row")[1];
    expect(
      within(firstRow)
        .getAllByText(/./, { selector: "kbd" })
        .map((k) => k.textContent),
    ).toEqual(["Ctrl", "1"]);
    expect(firstRow).toHaveTextContent("Open Home");
    await user.click(within(d).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});

// T020 — primary navigation (spec FR-003, FR-004, FR-007; contracts/ui-routes.md)
import { act, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { NAV_LABELS, renderRoute } from "../test/renderRoute";

function navLinks() {
  const nav = screen.getByRole("navigation", { name: "Primary" });
  return within(nav).getAllByRole("link");
}

describe("NavSidebar", () => {
  it("lists the nine sections in the contract order", () => {
    renderRoute("/");
    const links = navLinks();
    expect(links).toHaveLength(9);
    NAV_LABELS.forEach((label, i) => expect(links[i]).toHaveAccessibleName(label));
  });

  it("marks only the active section with aria-current=page", () => {
    renderRoute("/genres");
    for (const link of navLinks()) {
      if (link.textContent?.includes("Genres")) {
        expect(link).toHaveAttribute("aria-current", "page");
      } else {
        expect(link).not.toHaveAttribute("aria-current");
      }
    }
  });

  it("moves focus with ArrowDown/ArrowUp, wrapping at the ends", async () => {
    const { user } = renderRoute("/");
    const links = navLinks();
    links[0].focus();
    await user.keyboard("{ArrowDown}");
    expect(links[1]).toHaveFocus();
    await user.keyboard("{ArrowUp}{ArrowUp}");
    expect(links[links.length - 1]).toHaveFocus();
    await user.keyboard("{ArrowDown}");
    expect(links[0]).toHaveFocus();
  });

  it("activates a section with Enter", async () => {
    const { user } = renderRoute("/");
    const links = navLinks();
    links[2].focus();
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("heading", { level: 1, name: "Countries" })).toBeVisible();
    expect(navLinks()[2]).toHaveAttribute("aria-current", "page");
  });

  // 007 T041: below 900 CSS px the sidebar is an icon rail (contracts/ui.md "Text size and
  // narrow widths").
  describe("narrow window", () => {
    afterEach(() => vi.unstubAllGlobals());

    function narrowWindow() {
      vi.stubGlobal("matchMedia", (query: string) => ({
        matches: query.includes("max-width: 899"),
        media: query,
        addEventListener: () => {},
        removeEventListener: () => {},
      }));
    }

    it("keeps every link's name and shows it as a tip on focus", () => {
      narrowWindow();
      renderRoute("/");
      const links = navLinks();
      NAV_LABELS.forEach((label, i) => expect(links[i]).toHaveAccessibleName(label));
      expect(screen.getByRole("complementary")).toHaveClass("w-14");
      expect(screen.queryByText("Discover", { selector: "div" })).not.toBeInTheDocument();
      act(() => links[1].focus());
      expect(screen.getByText("Discover", { selector: "div" })).toBeVisible();
      act(() => links[1].blur());
      expect(screen.queryByText("Discover", { selector: "div" })).not.toBeInTheDocument();
    });

    it("moves channel checks under the page", () => {
      narrowWindow();
      renderRoute("/");
      const checks = screen.getByRole("region", { name: "Channel checks" });
      expect(screen.getByRole("complementary")).not.toContainElement(checks);
      expect(screen.getByRole("main").parentElement).toContainElement(checks);
    });

    it("keeps the full sidebar on a wide window", () => {
      renderRoute("/");
      const checks = screen.getByRole("region", { name: "Channel checks" });
      expect(screen.getByRole("complementary")).toContainElement(checks);
      expect(screen.getByRole("complementary")).toHaveClass("w-60");
    });
  });
});

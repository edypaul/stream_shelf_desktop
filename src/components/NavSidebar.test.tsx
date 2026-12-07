// T020 — primary navigation (spec FR-003, FR-004, FR-007; contracts/ui-routes.md)
import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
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
});

// T021 — shell layout, focus management, routes, and empty states
// (spec US1, FR-005, FR-006, FR-007; contracts/ui-routes.md)
import { screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderRoute } from "../test/renderRoute";
import { NAV_ITEMS } from "./NavSidebar";

describe("AppShell", () => {
  it("offers a skip link as the first tab stop that focuses the main content", async () => {
    const { user } = renderRoute("/");
    await user.tab();
    const skip = screen.getByRole("link", { name: "Skip to content" });
    expect(skip).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(screen.getByRole("main")).toHaveFocus();
  });

  it("moves focus to the main region after navigating", async () => {
    const { user } = renderRoute("/");
    await user.click(screen.getByRole("link", { name: "Discover" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Discover" })).toBeVisible();
    expect(screen.getByRole("main")).toHaveFocus();
  });

  it("redirects unknown routes to Home", async () => {
    const { router } = renderRoute("/does-not-exist");
    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
    expect(await screen.findByRole("heading", { level: 1, name: "Home" })).toBeInTheDocument();
  });

  // 008: the Phase 1 placeholder is gone (Home has its own tests in features/home).
  it("never shows the old Home placeholder text", () => {
    renderRoute("/");
    expect(screen.getByRole("heading", { level: 1, name: "Home" })).toBeInTheDocument();
    expect(screen.queryByText("No channel sources loaded yet")).toBeNull();
    expect(screen.queryByText(/Channel discovery arrives in a future update/)).toBeNull();
  });

  // Discover, the browse pages, My Playlists and Recently Played have their own tests
  // (features/discover, features/browse, features/playlists, features/recent).

  // 007 T035: navigation shortcuts (contracts/ui.md "Navigation shortcuts").
  it("opens the sidebar pages with Ctrl+1…9 and focuses each heading", async () => {
    const { user, router } = renderRoute("/settings");
    for (const [i, item] of NAV_ITEMS.entries()) {
      await user.keyboard(`{Control>}${i + 1}{/Control}`);
      await waitFor(() => expect(router.state.location.pathname).toBe(item.to));
      await waitFor(() => expect(document.activeElement?.tagName).toBe("H1"));
      expect(screen.getByRole("main")).toContainElement(document.activeElement as HTMLElement);
    }
    // The page already shown: focus goes back to its heading.
    screen.getByRole("link", { name: "Home" }).focus();
    await user.keyboard("{Control>}9{/Control}");
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Help" })).toHaveFocus(),
    );
  });

  it("opens Discover with the search focused on Ctrl+F", async () => {
    const { user, router } = renderRoute("/settings");
    screen.getByRole("link", { name: "Home" }).focus();
    await user.keyboard("{Control>}f{/Control}");
    await waitFor(() => expect(router.state.location.pathname).toBe("/discover"));
    await waitFor(() =>
      expect(screen.getByRole("searchbox", { name: "Search channels" })).toHaveFocus(),
    );
  });
});

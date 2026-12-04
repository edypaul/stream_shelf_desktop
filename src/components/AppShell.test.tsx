// T021 — shell layout, focus management, routes, and empty states
// (spec US1, FR-005, FR-006, FR-007; contracts/ui-routes.md)
import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderRoute } from "../test/renderRoute";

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
    renderRoute("/does-not-exist");
    expect(
      await screen.findByRole("heading", { level: 1, name: /welcome to streamshelf/i }),
    ).toBeVisible();
  });

  it("shows the Home hero placeholder and the no-sources status line", () => {
    renderRoute("/");
    expect(
      screen.getByRole("heading", { level: 1, name: /welcome to streamshelf/i }),
    ).toBeVisible();
    expect(screen.getByText("No channel sources loaded yet")).toBeVisible();
  });

  // Discover's empty states are covered in features/discover/DiscoverPage.test.tsx.
  it.each([
    ["/countries", "Countries"],
    ["/languages", "Languages"],
    ["/genres", "Genres"],
    ["/playlists", "My Playlists"],
    ["/recent", "Recently Played"],
  ])("renders an explanatory empty state at %s", (path, title) => {
    renderRoute(path);
    expect(screen.getByRole("heading", { level: 1, name: title })).toBeVisible();
    const empty = screen.getByRole("region", { name: /nothing here yet|no .* yet/i });
    expect(empty).toHaveTextContent(/future update|once channel sources/i);
  });
});

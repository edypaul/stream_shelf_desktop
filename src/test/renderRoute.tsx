import { render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { routes } from "../app/router";

/** Render the full app shell at `path` with an in-memory router. */
export function renderRoute(path = "/") {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  const user = userEvent.setup();
  const utils = render(<RouterProvider router={router} />);
  return { router, user, ...utils };
}

export const NAV_LABELS = [
  "Home",
  "Discover",
  "Countries",
  "Languages",
  "Genres",
  "My Playlists",
  "Recently Played",
  "Settings",
  "Help",
] as const;

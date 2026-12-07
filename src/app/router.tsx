import { createHashRouter, Navigate, type RouteObject } from "react-router";
import { AppShell } from "../components/AppShell";
import { CountriesPage } from "../features/countries/CountriesPage";
import { DiscoverPage } from "../features/discover/DiscoverPage";
import { GenresPage } from "../features/genres/GenresPage";
import { HelpPage } from "../features/help/HelpPage";
import { HomePage } from "../features/home/HomePage";
import { LanguagesPage } from "../features/languages/LanguagesPage";
import { PlaylistPage } from "../features/playlists/PlaylistPage";
import { PlaylistsPage } from "../features/playlists/PlaylistsPage";
import { RecentPage } from "../features/recent/RecentPage";
import { SettingsPage } from "../features/settings/SettingsPage";
import { SourceChannelsPage } from "../features/settings/sources/SourceChannelsPage";

// contracts/ui-routes.md
export const routes: RouteObject[] = [
  {
    element: <AppShell />,
    children: [
      { index: true, element: <HomePage /> },
      { path: "discover", element: <DiscoverPage /> },
      { path: "countries", element: <CountriesPage /> },
      { path: "languages", element: <LanguagesPage /> },
      { path: "genres", element: <GenresPage /> },
      { path: "playlists", element: <PlaylistsPage /> },
      // specs/006-playlists-portability/contracts/ui.md "Playlist page"
      { path: "playlists/:id", element: <PlaylistPage /> },
      { path: "recent", element: <RecentPage /> },
      { path: "settings", element: <SettingsPage /> },
      // specs/002-catalog-ingestion/contracts/ui.md
      { path: "settings/sources/:sourceId", element: <SourceChannelsPage /> },
      // specs/007-release-hardening contracts/ui.md "Help"
      { path: "help", element: <HelpPage /> },
      { path: "*", element: <Navigate to="/" replace /> },
    ],
  },
];

/** Hash routing keeps deep links working in the packaged app (research.md R11). */
export const createAppRouter = () => createHashRouter(routes);

// 006 T015 — the playlist page, User Story 1 part (contracts/ui.md "Playlist page").
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { resetToasts } from "../../components/toastStore";
import type { PlaylistEntry } from "../../lib/tauri";
import { initialScanState, useScanStore } from "../../stores/scanStore";
import { initialSettingsState, useSettingsStore } from "../../stores/settingsStore";
import { fakeLayout } from "../../test/layout";
import { makeEntry, makePlaylist, mockPlaylistsBackend } from "../../test/playlistsBackend";
import { renderRoute } from "../../test/renderRoute";
import { called, lastCall } from "../../test/sourcesBackend";
import { resetPlayerStore } from "../player/playerStore";

fakeLayout();

vi.mock("../player/engine", () => ({ attachEngine: () => ({ destroy: () => {} }) }));

const MORNING = makePlaylist(1, { name: "Morning News", description: "Daily shows" });
const NEWS = makeEntry(0, { name: "Euronews" });
const SPORT = makeEntry(1, { name: "Sport TV", healthStatus: "unavailable", countryName: "Spain" });
const OLD = makeEntry(2, {
  name: "Old Movies",
  channelId: null,
  countryName: "Italy",
  healthStatus: null,
  lastCheckedAt: null,
  sourceName: "Retro list",
});

function backend(entries: PlaylistEntry[] = [NEWS, SPORT, OLD]) {
  return mockPlaylistsBackend({
    playlists: [{ ...MORNING, entryCount: entries.length }],
    entries: new Map([[MORNING.id, entries.map((e) => ({ ...e }))]]),
  });
}

const rows = () =>
  within(screen.getByRole("list", { name: "Morning News channels" })).getAllByRole("listitem");

describe("Playlist page", () => {
  beforeEach(() => {
    resetToasts();
    resetPlayerStore();
    useScanStore.setState(initialScanState);
    useSettingsStore.setState(initialSettingsState);
  });

  it("shows the entries in order with country, source and status", async () => {
    backend();
    renderRoute(`/playlists/${MORNING.id}`);
    expect(await screen.findByRole("heading", { level: 1, name: "Morning News" })).toBeVisible();
    expect(screen.getByText("Daily shows")).toBeVisible();
    expect(screen.getByText(/^3 channels ·/)).toBeVisible();
    await screen.findByText("Euronews");
    const [news, sport, old] = rows();
    expect(news).toHaveTextContent(/^1.*Euronews/);
    expect(news).toHaveTextContent("France");
    expect(news).toHaveTextContent("My list");
    expect(within(news).getByText("Working")).toHaveAttribute("data-health", "healthy");
    expect(sport).toHaveTextContent("Not working — this channel failed its last check");
    expect(old).toHaveTextContent("Not in your sources");
    expect(old).toHaveTextContent("Saved from Retro list");
    expect(old).toHaveTextContent("Italy");
    expect(old.querySelector("[data-health]")).toBeNull();
  });

  it("plays an entry and returns focus to it when the player closes", async () => {
    const { calls } = backend();
    const { user } = renderRoute(`/playlists/${MORNING.id}`);
    const play = await screen.findByRole("button", { name: "Play Sport TV" });
    await user.click(play);
    const player = await screen.findByTestId("player");
    expect(lastCall(calls, "play_playlist_entry")?.args).toEqual({
      playlistId: MORNING.id,
      entryId: SPORT.entryId,
    });
    expect(called(calls, "start_playback")).toHaveLength(0);
    await user.click(within(player).getByRole("button", { name: "Close player" }));
    await waitFor(() => expect(screen.queryByTestId("player")).toBeNull());
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Play Sport TV" })).toHaveFocus(),
    );
  });

  it("removes with a toast; Undo puts the entry back", async () => {
    const { calls } = backend();
    const { user } = renderRoute(`/playlists/${MORNING.id}`);
    await user.click(await screen.findByRole("button", { name: "More actions for Euronews" }));
    await user.click(screen.getByRole("menuitem", { name: "Remove from playlist" }));

    const toast = await screen.findByText("Removed Euronews from Morning News");
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(screen.queryByText("Euronews")).toBeNull();
    // Focus moves to the row that took its place.
    await waitFor(() => expect(document.activeElement).toHaveAttribute("data-row", "0"));
    expect(document.activeElement).toHaveTextContent("Sport TV");

    const item = toast.closest("li") as HTMLLIElement;
    await user.click(within(item).getByRole("button", { name: "Undo" }));
    await screen.findByText("Euronews");
    expect(lastCall(calls, "undo_remove_from_playlist")?.args).toEqual({
      playlistId: MORNING.id,
      entryId: NEWS.entryId,
    });
    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(rows()[0]).toHaveTextContent("Euronews");
  });

  it("moves focus to the previous row after removing the last one", async () => {
    backend();
    const { user } = renderRoute(`/playlists/${MORNING.id}`);
    await user.click(await screen.findByRole("button", { name: "More actions for Old Movies" }));
    await user.click(screen.getByRole("menuitem", { name: "Remove from playlist" }));
    await waitFor(() => expect(rows()).toHaveLength(2));
    await waitFor(() => expect(document.activeElement).toHaveAttribute("data-row", "1"));
    expect(document.activeElement).toHaveTextContent("Sport TV");
  });

  it("shows the empty state", async () => {
    backend([]);
    renderRoute(`/playlists/${MORNING.id}`);
    const empty = await screen.findByRole("region", { name: "This playlist is empty" });
    expect(empty).toHaveTextContent("Open a channel's details and choose Add to playlist.");
    expect(within(empty).getByRole("link", { name: "Go to Discover" })).toHaveAttribute(
      "href",
      "/discover",
    );
  });

  it("says when the playlist no longer exists", async () => {
    backend();
    renderRoute("/playlists/pl_gone");
    expect(
      await screen.findByRole("heading", { name: "This playlist no longer exists." }),
    ).toBeVisible();
    expect(screen.getByRole("link", { name: "Back to My Playlists" })).toHaveAttribute(
      "href",
      "/playlists",
    );
  });

  it("renames and describes from the header", async () => {
    backend();
    const { user } = renderRoute(`/playlists/${MORNING.id}`);
    await user.click(await screen.findByRole("button", { name: "Rename" }));
    const dialog = screen.getByRole("dialog", { name: "Rename playlist" });
    const name = within(dialog).getByRole("textbox", { name: "Name" });
    await user.clear(name);
    await user.type(name, "Evening News");
    const description = within(dialog).getByRole("textbox", { name: "Description (optional)" });
    await user.clear(description);
    await user.type(description, "Late shows");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Evening News" })).toBeVisible();
    expect(screen.getByText("Late shows")).toBeVisible();
    expect(screen.getByRole("button", { name: "Rename" })).toHaveFocus();
  });

  it("deletes from More and returns to My Playlists", async () => {
    backend();
    const { user, router } = renderRoute(`/playlists/${MORNING.id}`);
    await user.click(await screen.findByRole("button", { name: "More" }));
    await user.click(screen.getByRole("menuitem", { name: "Delete…" }));
    await user.click(
      within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete" }),
    );
    await waitFor(() => expect(router.state.location.pathname).toBe("/playlists"));
  });
});

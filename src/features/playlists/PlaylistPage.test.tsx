// 006 T015, T027 and T035 — the playlist page (contracts/ui.md "Playlist page", "Reordering").
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { resetToasts } from "../../components/toastStore";
import type { PlaylistEntry } from "../../lib/tauri";
import { initialScanState, useScanStore } from "../../stores/scanStore";
import { initialSettingsState, useSettingsStore } from "../../stores/settingsStore";
import { fakeLayout } from "../../test/layout";
import { makeEntry, makePlaylist, mockPlaylistsBackend } from "../../test/playlistsBackend";
import { renderRoute } from "../../test/renderRoute";
import { NOW, called, emitHealth, lastCall } from "../../test/sourcesBackend";
import { resetPlayerStore } from "../player/playerStore";
import { resetExportNote } from "./exportPlaylists";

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

  // 006 T046.
  it("exports from the header and from More", async () => {
    resetExportNote();
    const { calls } = backend();
    const { user } = renderRoute(`/playlists/${MORNING.id}`);
    await user.click(await screen.findByRole("button", { name: "Export…" }));
    const polite = screen.getByTestId("toasts-polite");
    await waitFor(() =>
      expect(polite).toHaveTextContent(
        "Saved Morning News.streamshelf.json (1 playlist, 3 channels).",
      ),
    );
    expect(polite).toHaveTextContent(
      "The file contains the channels' stream addresses. Share it only with people you trust.",
    );
    expect(lastCall(calls, "export_playlists")?.args).toEqual({ playlistIds: [MORNING.id] });

    await user.click(screen.getByRole("button", { name: "More" }));
    await user.click(screen.getByRole("menuitem", { name: "Export as M3U…" }));
    await waitFor(() => expect(polite).toHaveTextContent("Saved Morning News.m3u (3 channels)."));
    expect(polite).not.toHaveTextContent("left out");
    expect(lastCall(calls, "export_playlist_m3u")?.args).toEqual({ playlistId: MORNING.id });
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

// 006 T027.
describe("Reordering", () => {
  const FIVE = [0, 1, 2, 3, 4].map((i) => makeEntry(i, { name: `Ch ${i}` }));

  beforeEach(() => {
    resetToasts();
    resetPlayerStore();
    useScanStore.setState(initialScanState);
  });

  const names = () => rows().map((r) => within(r).getAllByRole("button")[1].textContent);
  const status = () => screen.getByTestId("reorder-status");
  const rowButton = (i: number) =>
    document.querySelector<HTMLElement>(`[data-row="${i}"]`) as HTMLElement;

  it("moves with Alt and the arrow, Home and End keys, keeping focus and announcing", async () => {
    const { calls } = backend(FIVE);
    const { user } = renderRoute(`/playlists/${MORNING.id}`);
    await screen.findByText("Ch 4");
    rowButton(1).focus();

    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    await waitFor(() => expect(status()).toHaveTextContent("Moved to 3 of 5"));
    expect(lastCall(calls, "move_playlist_entry")?.args).toEqual({
      playlistId: MORNING.id,
      entryId: "pe_1",
      toPosition: 2,
    });
    expect(rowButton(2)).toHaveFocus();
    expect(rowButton(2)).toHaveTextContent("Ch 1");

    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    await waitFor(() => expect(status()).toHaveTextContent("Moved to 2 of 5"));
    expect(rowButton(1)).toHaveFocus();

    await user.keyboard("{Alt>}{End}{/Alt}");
    await waitFor(() => expect(status()).toHaveTextContent("Moved to 5 of 5"));
    expect(rowButton(4)).toHaveFocus();
    expect(names()[4]).toContain("Ch 1");

    await user.keyboard("{Alt>}{Home}{/Alt}");
    await waitFor(() => expect(status()).toHaveTextContent("Moved to 1 of 5"));
    expect(rowButton(0)).toHaveFocus();
    expect(rowButton(0)).toHaveTextContent("Ch 1");
  });

  it("says when a row is already at an edge", async () => {
    const { calls } = backend(FIVE);
    const { user } = renderRoute(`/playlists/${MORNING.id}`);
    await screen.findByText("Ch 4");
    rowButton(0).focus();
    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    expect(status()).toHaveTextContent("Already at the top");
    rowButton(4).focus();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    expect(status()).toHaveTextContent("Already at the bottom");
    expect(called(calls, "move_playlist_entry")).toHaveLength(0);
  });

  it("offers the moves in the More actions menu", async () => {
    const { calls } = backend(FIVE);
    const { user } = renderRoute(`/playlists/${MORNING.id}`);
    await user.click(await screen.findByRole("button", { name: "More actions for Ch 2" }));
    const menu = screen.getByRole("menu");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((i) => i.textContent),
    ).toEqual(["Move up", "Move down", "Move to top", "Move to bottom", "Remove from playlist"]);
    await user.click(within(menu).getByRole("menuitem", { name: "Move to top" }));
    await waitFor(() => expect(status()).toHaveTextContent("Moved to 1 of 5"));
    expect(lastCall(calls, "move_playlist_entry")?.args).toMatchObject({ toPosition: 0 });
    await waitFor(() => expect(rowButton(0)).toHaveFocus());
    expect(rowButton(0)).toHaveTextContent("Ch 2");
  });

  it("drags with the handle and moves once on drop; Escape cancels", async () => {
    const { calls } = backend(FIVE);
    renderRoute(`/playlists/${MORNING.id}`);
    const handle = await screen.findByRole("button", { name: "Reorder Ch 0" });
    expect(handle).toHaveAccessibleDescription(
      "Press Alt with Up, Down, Home or End to move a channel.",
    );

    // Escape cancels: nothing moves.
    fireEvent.pointerDown(handle, { button: 0, pointerId: 1, clientY: 10 });
    fireEvent.pointerMove(handle, { pointerId: 1, clientY: 200 });
    expect(screen.getByTestId("drop-line")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(screen.queryByTestId("drop-line")).toBeNull());
    fireEvent.pointerUp(handle, { pointerId: 1, clientY: 200 });
    expect(called(calls, "move_playlist_entry")).toHaveLength(0);

    // Past two rows (72 px each): dropped below Ch 2.
    fireEvent.pointerDown(handle, { button: 0, pointerId: 1, clientY: 10 });
    fireEvent.pointerMove(handle, { pointerId: 1, clientY: 100 });
    fireEvent.pointerMove(handle, { pointerId: 1, clientY: 200 });
    fireEvent.pointerUp(handle, { pointerId: 1, clientY: 200 });
    await waitFor(() => expect(status()).toHaveTextContent("Moved to 3 of 5"));
    expect(called(calls, "move_playlist_entry")).toHaveLength(1);
    expect(lastCall(calls, "move_playlist_entry")?.args).toMatchObject({
      entryId: "pe_0",
      toPosition: 2,
    });
    expect(rowButton(2)).toHaveTextContent("Ch 0");
  });

  it("puts the order back when saving fails", async () => {
    mockPlaylistsBackend(
      {
        playlists: [{ ...MORNING, entryCount: 5 }],
        entries: new Map([[MORNING.id, FIVE.map((e) => ({ ...e }))]]),
      },
      {
        move_playlist_entry: () => {
          throw { code: "internal", message: "Something went wrong. Please try again." };
        },
      },
    );
    const { user } = renderRoute(`/playlists/${MORNING.id}`);
    await screen.findByText("Ch 4");
    rowButton(0).focus();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    expect(await screen.findByText("Something went wrong. Please try again.")).toBeVisible();
    expect(rowButton(0)).toHaveTextContent("Ch 0");
    expect(rowButton(1)).toHaveTextContent("Ch 1");
  });

  it("only animates rows when motion is allowed", async () => {
    backend(FIVE);
    renderRoute(`/playlists/${MORNING.id}`);
    await screen.findByText("Ch 4");
    for (const row of rows()) {
      const classes = row.className.split(/\s+/);
      expect(classes.filter((c) => c.includes("transition"))).toEqual([
        "motion-safe:transition-colors",
      ]);
    }
  });
});

// 006 T035.
describe("Entry states", () => {
  beforeEach(() => {
    resetToasts();
    resetPlayerStore();
    useScanStore.setState(initialScanState);
  });

  it("keeps an unavailable entry in place with its warning and Play", async () => {
    backend();
    renderRoute(`/playlists/${MORNING.id}`);
    await screen.findByText("Sport TV");
    const sport = rows()[1];
    expect(within(sport).getByText("Not working", { selector: "[data-health]" })).toBeVisible();
    expect(sport).toHaveTextContent("Not working — this channel failed its last check");
    expect(within(sport).getByRole("button", { name: "Play Sport TV" })).toBeEnabled();
  });

  it("opens the saved details of an entry that is not in your sources", async () => {
    const { calls } = backend();
    const { user } = renderRoute(`/playlists/${MORNING.id}`);
    await screen.findByText("Old Movies");
    const old = rows()[2];
    expect(old.querySelector("img")).toBeNull();
    expect(old).toHaveTextContent("OM");

    const row = old.querySelector<HTMLElement>("[data-row]") as HTMLElement;
    row.focus();
    await user.keyboard("{Enter}");
    const panel = await screen.findByRole("dialog", { name: "Old Movies" });
    expect(panel).toHaveTextContent("Not in your sources");
    expect(panel).toHaveAccessibleDescription(
      "This channel is not in any of your turned-on sources. It was saved with the playlist.",
    );
    expect(panel).toHaveTextContent("Saved fromRetro list");
    expect(called(calls, "get_channel")).toHaveLength(0);

    await user.click(within(panel).getByRole("button", { name: "Play" }));
    await screen.findByTestId("player");
    expect(lastCall(calls, "play_playlist_entry")?.args).toEqual({
      playlistId: MORNING.id,
      entryId: OLD.entryId,
    });
    await user.click(screen.getByRole("button", { name: "Close player" }));
    await waitFor(() => expect(screen.queryByTestId("player")).toBeNull());

    await user.click(
      within(screen.getByRole("dialog", { name: "Old Movies" })).getByRole("button", {
        name: "Remove from playlist",
      }),
    );
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(await screen.findByText("Removed Old Movies from Morning News")).toBeVisible();
  });

  it("updates a row's health from live scan results", async () => {
    backend();
    renderRoute(`/playlists/${MORNING.id}`);
    await screen.findByText("Euronews");
    await waitFor(() => expect(useScanStore.getState().subscribed).toBe(true));
    await act(async () => {
      await emitHealth([
        {
          channelId: NEWS.channelId as string,
          health: "unavailable",
          lastCheckedAt: NOW,
          reason: "timeout",
          failureKind: "temporary",
          cannotPlay: null,
        },
      ]);
    });
    await waitFor(() =>
      expect(rows()[0]).toHaveTextContent("Not working — this channel failed its last check"),
    );
  });
});

// 010 T025: playlist entries show the label; Play still starts playback (FR-015).
describe("Playlist page playability", () => {
  beforeEach(() => {
    resetToasts();
    resetPlayerStore();
    useScanStore.setState(initialScanState);
    useSettingsStore.setState(initialSettingsState);
  });

  it("shows Can't be played here on the entry", async () => {
    backend([{ ...NEWS, cannotPlay: "flv" }, SPORT]);
    renderRoute(`/playlists/${MORNING.id}`);
    await screen.findByText("Euronews");
    expect(within(rows()[0]).getByText("Working · Can't be played here")).toBeVisible();
  });
});

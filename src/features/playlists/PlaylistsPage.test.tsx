// 006 T014 — My Playlists (contracts/ui.md "My Playlists").
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { resetToasts } from "../../components/toastStore";
import { makePlaylist, minutesAgo, mockPlaylistsBackend } from "../../test/playlistsBackend";
import { renderRoute } from "../../test/renderRoute";
import { called, lastCall } from "../../test/sourcesBackend";
import { ADDRESS_NOTE, resetExportNote } from "./exportPlaylists";

const MORNING = makePlaylist(1, { name: "Morning News", entryCount: 1, updatedAt: minutesAgo(5) });
const ALPHA = makePlaylist(2, { name: "alpha sports", entryCount: 24, updatedAt: minutesAgo(120) });

describe("My Playlists", () => {
  beforeEach(() => resetToasts());

  it("shows the empty state with New playlist", async () => {
    mockPlaylistsBackend();
    renderRoute("/playlists");
    const empty = await screen.findByRole("region", { name: "No playlists yet" });
    expect(empty).toHaveTextContent("Create a playlist, then add channels from their details.");
    expect(within(empty).getByRole("button", { name: "New playlist" })).toBeEnabled();
    expect(within(empty).getByRole("button", { name: "Import playlists…" })).toBeInTheDocument();
  });

  it("creates a playlist and lists it; a duplicate name is shown under the field", async () => {
    const { calls } = mockPlaylistsBackend({ playlists: [{ ...MORNING }] });
    const { user } = renderRoute("/playlists");
    await user.click(await screen.findByRole("button", { name: "New playlist" }));
    const dialog = screen.getByRole("dialog", { name: "New playlist" });
    const name = within(dialog).getByRole("textbox", { name: "Name" });
    await user.type(name, "morning news");
    await user.click(within(dialog).getByRole("button", { name: "Create" }));

    const error = await within(dialog).findByText("A playlist with this name already exists.");
    expect(error).toHaveAttribute("role", "alert");
    expect(name).toHaveAttribute("aria-invalid", "true");
    expect(name).toHaveAccessibleDescription("A playlist with this name already exists.");

    await user.clear(name);
    await user.type(name, "Evening");
    await user.type(
      within(dialog).getByRole("textbox", { name: "Description (optional)" }),
      "Late shows",
    );
    await user.click(within(dialog).getByRole("button", { name: "Create" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const list = screen.getByRole("list", { name: "My Playlists" });
    await within(list).findByText("Evening");
    expect(lastCall(calls, "create_playlist")?.args).toEqual({
      name: "Evening",
      description: "Late shows",
    });
    // Focus goes back to New playlist.
    expect(screen.getByRole("button", { name: "New playlist" })).toHaveFocus();
  });

  it("shows a counter from 80 characters", async () => {
    mockPlaylistsBackend({ playlists: [{ ...MORNING }] });
    const { user } = renderRoute("/playlists");
    await user.click(await screen.findByRole("button", { name: "New playlist" }));
    const name = screen.getByRole("textbox", { name: "Name" });
    await user.type(name, "x".repeat(79));
    expect(screen.queryByText(/of 100 characters/)).toBeNull();
    await user.type(name, "x");
    expect(screen.getByText("80 of 100 characters")).toBeVisible();
    expect(name).toHaveAccessibleDescription("80 of 100 characters");
    expect(name).toHaveAttribute("maxLength", "100");
  });

  it("lists playlists A–Z with counts and update times", async () => {
    mockPlaylistsBackend({ playlists: [{ ...MORNING }, { ...ALPHA }] });
    renderRoute("/playlists");
    const list = await screen.findByRole("list", { name: "My Playlists" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows.map((r) => within(r).getByRole("link").textContent)).toEqual([
      expect.stringContaining("alpha sports"),
      expect.stringContaining("Morning News"),
    ]);
    expect(rows[0]).toHaveTextContent("24 channels");
    expect(rows[0]).toHaveTextContent("Updated 2 hours ago");
    expect(rows[1]).toHaveTextContent("1 channel ·");
    expect(rows[1]).toHaveTextContent("Updated 5 minutes ago");
  });

  it("renames and deletes from the More actions menu", async () => {
    const { calls } = mockPlaylistsBackend({ playlists: [{ ...MORNING }, { ...ALPHA }] });
    const { user } = renderRoute("/playlists");
    const more = await screen.findByRole("button", { name: "More actions for Morning News" });
    await user.click(more);
    const menu = screen.getByRole("menu");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((i) => i.textContent),
    ).toEqual(["Open", "Rename", "Export…", "Export as M3U…", "Delete…"]);
    await user.click(within(menu).getByRole("menuitem", { name: "Rename" }));
    const dialog = screen.getByRole("dialog", { name: "Rename playlist" });
    const name = within(dialog).getByRole("textbox", { name: "Name" });
    expect(name).toHaveValue("Morning News");
    await user.clear(name);
    await user.type(name, "Breakfast");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    await screen.findByText("Breakfast");
    expect(lastCall(calls, "update_playlist")?.args).toMatchObject({
      playlistId: MORNING.id,
      name: "Breakfast",
    });

    await user.click(screen.getByRole("button", { name: "More actions for Breakfast" }));
    await user.click(screen.getByRole("menuitem", { name: "Delete…" }));
    const confirm = screen.getByRole("alertdialog", { name: "Delete “Breakfast”?" });
    expect(confirm).toHaveTextContent(
      "The playlist and its order are deleted. Channels stay in your sources.",
    );
    expect(within(confirm).getByRole("button", { name: "Cancel" })).toHaveFocus();
    await user.click(within(confirm).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByText("Breakfast")).toBeNull());
    expect(called(calls, "delete_playlist")).toHaveLength(1);
    expect(screen.getByText("alpha sports")).toBeVisible();
  });

  it("opens a playlist with Enter", async () => {
    mockPlaylistsBackend({ playlists: [{ ...MORNING }] });
    const { user, router } = renderRoute("/playlists");
    const link = await screen.findByRole("link", { name: /Morning News/ });
    link.focus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(router.state.location.pathname).toBe(`/playlists/${MORNING.id}`));
  });
});

// 006 T046 — Export (contracts/ui.md "Export").
describe("Export from My Playlists", () => {
  beforeEach(() => {
    resetToasts();
    resetExportNote();
  });

  const polite = () => screen.getByTestId("toasts-polite");
  const urgent = () => screen.getByTestId("toasts-urgent");

  it("Export all… saves every playlist and shows the address note once", async () => {
    const { calls } = mockPlaylistsBackend({ playlists: [{ ...MORNING }, { ...ALPHA }] });
    const { user } = renderRoute("/playlists");
    const all = await screen.findByRole("button", { name: "Export all…" });
    await user.click(all);
    await waitFor(() =>
      expect(polite()).toHaveTextContent(
        "Saved StreamShelf playlists.streamshelf.json (2 playlists, 25 channels).",
      ),
    );
    expect(lastCall(calls, "export_playlists")?.args).toEqual({ playlistIds: null });
    expect(within(polite()).getByText(ADDRESS_NOTE)).toBeVisible();

    await user.click(all);
    await waitFor(() => expect(called(calls, "export_playlists")).toHaveLength(2));
    await waitFor(() =>
      expect(within(polite()).getAllByText(/^Saved StreamShelf playlists/)).toHaveLength(2),
    );
    expect(within(polite()).getAllByText(ADDRESS_NOTE)).toHaveLength(1);
  });

  it("Export… and Export as M3U… from a row's menu", async () => {
    const { calls } = mockPlaylistsBackend(
      { playlists: [{ ...MORNING }] },
      {
        export_playlist_m3u: () => ({
          status: "saved",
          fileName: "Morning News.m3u",
          playlists: 1,
          entries: 0,
          leftOut: 1,
        }),
      },
    );
    const { user } = renderRoute("/playlists");
    await user.click(await screen.findByRole("button", { name: "More actions for Morning News" }));
    await user.click(screen.getByRole("menuitem", { name: "Export…" }));
    await waitFor(() =>
      expect(polite()).toHaveTextContent(
        "Saved Morning News.streamshelf.json (1 playlist, 1 channel).",
      ),
    );
    expect(lastCall(calls, "export_playlists")?.args).toEqual({ playlistIds: [MORNING.id] });

    await user.click(screen.getByRole("button", { name: "More actions for Morning News" }));
    await user.click(screen.getByRole("menuitem", { name: "Export as M3U…" }));
    await waitFor(() => expect(polite()).toHaveTextContent("Saved Morning News.m3u (0 channels)."));
    expect(polite()).toHaveTextContent("1 channel without a usable address was left out.");
    expect(lastCall(calls, "export_playlist_m3u")?.args).toEqual({ playlistId: MORNING.id });
  });

  it("a cancelled dialog shows nothing; an error shows an alert toast", async () => {
    let fail = false;
    const { calls } = mockPlaylistsBackend(
      { playlists: [{ ...MORNING }] },
      {
        export_playlists: () => {
          if (fail) {
            throw {
              code: "internal",
              message: "The file could not be saved: access to the folder or file was denied.",
            };
          }
          return { status: "cancelled" };
        },
      },
    );
    const { user } = renderRoute("/playlists");
    const all = await screen.findByRole("button", { name: "Export all…" });
    await user.click(all);
    await waitFor(() => expect(called(calls, "export_playlists")).toHaveLength(1));
    expect(polite()).toHaveTextContent(/^$/);
    expect(urgent()).toHaveTextContent(/^$/);

    fail = true;
    await user.click(all);
    await waitFor(() =>
      expect(urgent()).toHaveTextContent(
        "The file could not be saved: access to the folder or file was denied.",
      ),
    );
    expect(polite()).toHaveTextContent(/^$/);
  });

  it("there is no Export all… without playlists", async () => {
    mockPlaylistsBackend();
    renderRoute("/playlists");
    await screen.findByRole("region", { name: "No playlists yet" });
    expect(screen.queryByRole("button", { name: "Export all…" })).toBeNull();
  });
});

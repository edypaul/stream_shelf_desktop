// 006 T016 — Add to playlist (contracts/ui.md "Add to playlist").
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { makePlaylist, mockPlaylistsBackend } from "../test/playlistsBackend";
import { called } from "../test/sourcesBackend";
import { AddToPlaylistMenu } from "./AddToPlaylistMenu";
import { Toaster } from "./Toaster";
import { resetToasts } from "./toastStore";

const CHANNEL = "ch_7";
const MORNING = makePlaylist(1, { name: "Morning News" });
const ALPHA = makePlaylist(2, { name: "alpha" });
const FULL = makePlaylist(3, { name: "Zapping", entryCount: 5000 });

function setup(playlists = [MORNING, ALPHA, FULL], containing: string[] = [MORNING.id]) {
  const backend = mockPlaylistsBackend({
    playlists: playlists.map((p) => ({ ...p })),
    members: new Map(containing.map((id) => [id, new Set([CHANNEL])])),
  });
  const user = userEvent.setup();
  render(
    <>
      <AddToPlaylistMenu channelId={CHANNEL} className="button" />
      <Toaster />
    </>,
  );
  return { ...backend, user };
}

const trigger = () => screen.getByRole("button", { name: "Add to playlist" });
const status = () => screen.getByTestId("playlist-menu-status");
const toasts = () => screen.getByTestId("toasts-polite");

describe("AddToPlaylistMenu", () => {
  beforeEach(() => resetToasts());

  it("lists playlists A–Z with what holds the channel; a full one is disabled", async () => {
    const { user, calls } = setup();
    await user.click(trigger());
    const menu = await screen.findByRole("menu");
    const items = await within(menu).findAllByRole("menuitemcheckbox");
    expect(called(calls, "playlists_for_channel")[0].args).toEqual({ channelId: CHANNEL });
    expect(items.map((i) => i.textContent)).toEqual(["alpha", "Morning News", "Zapping(full)"]);
    expect(items.map((i) => i.getAttribute("aria-checked"))).toEqual(["false", "true", "false"]);
    expect(items[2]).toHaveAttribute("aria-disabled", "true");
    expect(within(menu).getByRole("menuitem", { name: "New playlist…" })).toBeInTheDocument();
  });

  it("checking adds and unchecking removes, with an announcement and a toast", async () => {
    const { user, calls } = setup();
    await user.click(trigger());
    await user.click(await screen.findByRole("menuitemcheckbox", { name: "alpha" }));
    await waitFor(() => expect(status()).toHaveTextContent("Added to alpha"));
    expect(within(toasts()).getByText("Added to alpha")).toBeVisible();
    expect(called(calls, "add_to_playlist")[0].args).toEqual({
      playlistId: ALPHA.id,
      channelId: CHANNEL,
    });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(trigger()).toHaveFocus();

    await user.click(trigger());
    await user.click(await screen.findByRole("menuitemcheckbox", { name: "Morning News" }));
    await waitFor(() => expect(status()).toHaveTextContent("Removed from Morning News"));
    expect(within(toasts()).getByText("Removed from Morning News")).toBeVisible();
    expect(called(calls, "remove_channel_from_playlist")[0].args).toEqual({
      playlistId: MORNING.id,
      channelId: CHANNEL,
    });
  });

  it("New playlist… creates a playlist with the channel", async () => {
    const { user, calls } = setup();
    await user.click(trigger());
    await user.click(await screen.findByRole("menuitem", { name: "New playlist…" }));
    const dialog = await screen.findByRole("dialog", { name: "New playlist" });
    expect(within(dialog).queryByRole("textbox", { name: /Description/ })).toBeNull();
    await user.type(within(dialog).getByRole("textbox", { name: "Name" }), "Fresh");
    await user.click(within(dialog).getByRole("button", { name: "Create and add" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(called(calls, "create_playlist_with_channel")[0].args).toEqual({
      name: "Fresh",
      channelId: CHANNEL,
    });
    expect(status()).toHaveTextContent("Added to Fresh");
    await waitFor(() => expect(trigger()).toHaveFocus());
  });

  it("offers only New playlist… when there are no playlists", async () => {
    const { user } = setup([], []);
    await user.click(trigger());
    const menu = await screen.findByRole("menu");
    await waitFor(() => expect(within(menu).queryByText("Loading…")).toBeNull());
    expect(within(menu).queryAllByRole("menuitemcheckbox")).toHaveLength(0);
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((i) => i.textContent),
    ).toEqual(["New playlist…"]);
  });
});

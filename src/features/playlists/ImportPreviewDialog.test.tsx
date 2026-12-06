// 006 T058 — Import playlists with a preview (contracts/ui.md "Import").
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { resetToasts } from "../../components/toastStore";
import type { ImportPreview, ImportPreviewPlaylist, ImportResult } from "../../lib/tauri";
import { makePlaylist, mockPlaylistsBackend } from "../../test/playlistsBackend";
import { renderRoute } from "../../test/renderRoute";
import { called, lastCall } from "../../test/sourcesBackend";
import { IMPORT_NOTICE } from "./ImportPreviewDialog";

const MORNING = makePlaylist(1, { name: "Morning News", entryCount: 24 });

function row(index: number, overrides: Partial<ImportPreviewPlaylist> = {}): ImportPreviewPlaylist {
  return {
    index,
    name: `Imported ${index}`,
    total: 10,
    inSources: 6,
    newToYou: 4,
    skipped: [],
    duplicates: 0,
    trimmed: 0,
    match: null,
    alreadyThere: 0,
    ...overrides,
  };
}

function ready(
  playlists: ImportPreviewPlaylist[],
  limitProblem: string | null = null,
): ImportPreview {
  return {
    status: "ready",
    token: "t".repeat(32),
    fileName: "shared.streamshelf.json",
    exportedAt: "2026-12-06T12:00:00.000Z",
    playlists,
    limitProblem,
  };
}

const MATCHED = row(0, {
  name: "Morning News",
  total: 30,
  inSources: 20,
  newToYou: 10,
  skipped: [
    { reason: "missing_url", count: 12 },
    { reason: "unsupported_scheme", count: 3 },
    { reason: "url_has_credentials", count: 1 },
  ],
  duplicates: 2,
  trimmed: 1,
  match: { playlistId: MORNING.id, name: "Morning News", entryCount: 24 },
  alreadyThere: 5,
});

function setup(preview: ImportPreview | (() => never), result?: ImportResult) {
  return mockPlaylistsBackend(
    { playlists: [{ ...MORNING }] },
    {
      preview_playlist_import: typeof preview === "function" ? preview : () => preview,
      ...(result ? { apply_playlist_import: () => result } : {}),
    },
  );
}

async function openPreview() {
  const view = renderRoute("/playlists");
  await view.user.click(await screen.findByRole("button", { name: "Import playlists…" }));
  return view;
}

describe("Import preview", () => {
  beforeEach(() => resetToasts());

  it("shows the notice, counts and skipped reasons", async () => {
    setup(ready([MATCHED, row(1)]));
    await openPreview();
    const dialog = await screen.findByRole("dialog", {
      name: "Import playlists from shared.streamshelf.json",
    });
    expect(dialog).toHaveTextContent(/Exported/);
    expect(within(dialog).getByRole("note")).toHaveTextContent(IMPORT_NOTICE);
    const rows = within(within(dialog).getByRole("list", { name: "Playlists in this file" }))
      .getAllByRole("listitem")
      .filter((li) => li.getAttribute("aria-labelledby"));
    expect(rows).toHaveLength(2);
    const [first, second] = rows;
    expect(first).toHaveTextContent("30 channels: 20 in your sources, 10 new to you");
    expect(first).toHaveTextContent("16 skipped");
    expect(first).toHaveTextContent("12 without a stream address");
    expect(first).toHaveTextContent("3 with an address that isn't a web address");
    expect(first).toHaveTextContent("1 with a user name or password in the address");
    expect(first).toHaveTextContent("2 duplicates ignored");
    expect(first).toHaveTextContent("1 long name or description shortened");
    expect(second).toHaveTextContent("10 channels: 6 in your sources, 4 new to you");
    expect(within(second).queryByRole("radiogroup")).toBeNull();
  });

  it("a match offers Merge (the default) or Import as new, and Import sends the choices", async () => {
    const { calls } = setup(ready([MATCHED, row(1)]), {
      created: [
        makePlaylist(9, { name: "Morning News (2)", entryCount: 30 }),
        makePlaylist(10, { name: "Imported 1", entryCount: 10 }),
      ],
      merged: [],
      skipped: 16,
    });
    const { user } = await openPreview();
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("You already have “Morning News” (24 channels).");
    const group = within(dialog).getByRole("radiogroup", {
      name: "What to do with “Morning News”",
    });
    const merge = within(group).getByRole("radio", { name: "Merge into it" });
    const asNew = within(group).getByRole("radio", { name: "Import as a new playlist" });
    expect(merge).toBeChecked();
    expect(merge).toHaveAccessibleDescription("Adds 25 channels at the end");
    expect(asNew).toHaveAccessibleDescription("Creates “Morning News (2)”");

    await user.click(asNew);
    await user.click(within(dialog).getByRole("button", { name: "Import" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(lastCall(calls, "apply_playlist_import")?.args).toEqual({
      token: "t".repeat(32),
      choices: [
        { index: 0, mode: "new" },
        { index: 1, mode: "new" },
      ],
    });
    expect(screen.getByTestId("toasts-polite")).toHaveTextContent(
      "Imported 2 playlists (40 channels).",
    );
  });

  it("Cancel drops the preview", async () => {
    const { calls } = setup(ready([row(0)]));
    const { user } = await openPreview();
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(lastCall(calls, "cancel_playlist_import")?.args).toEqual({ token: "t".repeat(32) });
    expect(called(calls, "apply_playlist_import")).toHaveLength(0);
    expect(screen.getByRole("button", { name: "Import playlists…" })).toHaveFocus();
  });

  it("a limit problem replaces the Import button", async () => {
    setup(ready([row(0)], "Importing would make more than 500 playlists."));
    await openPreview();
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByRole("button", { name: "Import" })).toBeNull();
    expect(within(dialog).getByRole("alert")).toHaveTextContent(
      "Importing would make more than 500 playlists.",
    );
  });

  it("a refused file shows an alert dialog with OK", async () => {
    setup(() => {
      throw {
        code: "importRejected",
        message: "This file was made by a newer version of StreamShelf.",
      };
    });
    const { user } = await openPreview();
    const alert = await screen.findByRole("alertdialog", { name: "This file can't be imported" });
    expect(alert).toHaveTextContent("This file was made by a newer version of StreamShelf.");
    await user.click(within(alert).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("a closed file dialog shows nothing", async () => {
    setup({ status: "cancelled" });
    const { user } = await openPreview();
    await user.click(screen.getByRole("button", { name: "Import playlists…" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("merging into one playlist shows its toast and opens it", async () => {
    setup(ready([MATCHED]), {
      created: [],
      merged: [{ playlist: { ...MORNING, entryCount: 49 }, added: 25 }],
      skipped: 16,
    });
    const { user, router } = await openPreview();
    await user.click(
      within(await screen.findByRole("dialog")).getByRole("button", { name: "Import" }),
    );
    await waitFor(() => expect(router.state.location.pathname).toBe(`/playlists/${MORNING.id}`));
    expect(screen.getByTestId("toasts-polite")).toHaveTextContent(
      "Merged 25 channels into Morning News.",
    );
  });
});

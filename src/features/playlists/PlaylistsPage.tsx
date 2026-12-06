// My Playlists (specs/006-playlists-portability contracts/ui.md "My Playlists"): every playlist,
// name A–Z ignoring case, with New playlist and each row's More actions menu.
import { useCallback, useEffect, useRef, useState } from "react";
import { Link, useNavigate } from "react-router";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { Download, ListVideo, MoreHorizontal, Plus, Upload } from "lucide-react";
import { EmptyState } from "../../components/EmptyState";
import { menuContent, menuItem, menuSeparator } from "../../components/menuStyles";
import {
  createPlaylist,
  deletePlaylist,
  errorMessage,
  listPlaylists,
  updatePlaylist,
  type PlaylistSummary,
} from "../../lib/tauri";
import { absoluteTime, relativeTime } from "../../lib/time";
import { buttonPrimary, buttonSecondary } from "../settings/sources/styles";
import { DeletePlaylistDialog, PlaylistNameDialog } from "./PlaylistDialogs";
import { exportToFile, exportToM3u } from "./exportPlaylists";
import { usePlaylistImport } from "./usePlaylistImport";

/** "1 channel" / "24 channels". */
export const channelCount = (n: number) => `${n.toLocaleString()} channel${n === 1 ? "" : "s"}`;

type Editing = { kind: "create" } | { kind: "rename"; playlist: PlaylistSummary } | null;

function RowMenu({
  playlist,
  onRename,
  onDelete,
}: {
  playlist: PlaylistSummary;
  onRename: (trigger: HTMLElement | null) => void;
  onDelete: (trigger: HTMLElement | null) => void;
}) {
  const navigate = useNavigate();
  const trigger = useRef<HTMLButtonElement>(null);
  return (
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger
        ref={trigger}
        aria-label={`More actions for ${playlist.name}`}
        className="rounded-md p-2 text-muted hover:bg-border hover:text-text"
      >
        <MoreHorizontal aria-hidden="true" className="h-5 w-5" />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content align="end" sideOffset={4} className={menuContent}>
          <DropdownMenu.Item
            className={menuItem}
            onSelect={() => void navigate(`/playlists/${playlist.id}`)}
          >
            Open
          </DropdownMenu.Item>
          <DropdownMenu.Item className={menuItem} onSelect={() => onRename(trigger.current)}>
            Rename
          </DropdownMenu.Item>
          <DropdownMenu.Item className={menuItem} onSelect={() => void exportToFile([playlist.id])}>
            Export…
          </DropdownMenu.Item>
          <DropdownMenu.Item className={menuItem} onSelect={() => void exportToM3u(playlist.id)}>
            Export as M3U…
          </DropdownMenu.Item>
          <DropdownMenu.Separator className={menuSeparator} />
          <DropdownMenu.Item className={menuItem} onSelect={() => onDelete(trigger.current)}>
            Delete…
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

/** `#/playlists` — My Playlists. */
export function PlaylistsPage() {
  const [playlists, setPlaylists] = useState<PlaylistSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState<Editing>(null);
  const [deleting, setDeleting] = useState<PlaylistSummary | null>(null);
  const returnTo = useRef<HTMLElement | null>(null);
  const newButton = useRef<HTMLButtonElement>(null);

  const reload = useCallback(() => {
    listPlaylists().then(
      (rows) => {
        setPlaylists(rows);
        setError(null);
      },
      (e: unknown) => setError(errorMessage(e)),
    );
  }, []);

  const importFlow = usePlaylistImport({ onImportedMany: reload });

  useEffect(() => {
    reload();
    // Another window or a menu in the player may have changed them (contracts/commands.md).
    window.addEventListener("focus", reload);
    return () => window.removeEventListener("focus", reload);
  }, [reload]);

  const returnFocus = () => {
    const target = returnTo.current?.isConnected ? returnTo.current : newButton.current;
    target?.focus();
  };

  async function confirmDelete(playlist: PlaylistSummary) {
    try {
      await deletePlaylist(playlist.id);
    } catch (e: unknown) {
      setError(errorMessage(e));
    }
    returnTo.current = newButton.current;
    reload();
  }

  const empty = playlists !== null && playlists.length === 0;

  const newPlaylistButton = (
    <button
      ref={newButton}
      type="button"
      className={buttonPrimary}
      onClick={(e) => {
        returnTo.current = e.currentTarget;
        setEditing({ kind: "create" });
      }}
    >
      <Plus aria-hidden="true" className="h-4 w-4" />
      New playlist
    </button>
  );
  const importButton = (
    <button
      type="button"
      className={buttonSecondary}
      onClick={(e) => void importFlow.start(e.currentTarget)}
    >
      <Upload aria-hidden="true" className="h-4 w-4" />
      Import playlists…
    </button>
  );

  return (
    <div className="flex h-full max-w-4xl flex-col px-10 py-8">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h1 className="font-display text-3xl font-bold tracking-tight">My Playlists</h1>
        {!empty && (
          <div className="flex flex-wrap gap-3">
            {newPlaylistButton}
            {importButton}
            <button
              type="button"
              className={buttonSecondary}
              disabled={!playlists || playlists.length === 0}
              onClick={() => void exportToFile(null)}
            >
              <Download aria-hidden="true" className="h-4 w-4" />
              Export all…
            </button>
          </div>
        )}
      </div>

      {error && (
        <p
          role="alert"
          className="mt-4 rounded-md border border-danger/50 bg-danger/10 px-4 py-3 text-danger"
        >
          {error}
        </p>
      )}

      {empty && (
        <EmptyState
          icon={ListVideo}
          title="No playlists yet"
          message="Create a playlist, then add channels from their details."
        >
          {newPlaylistButton}
          {importButton}
        </EmptyState>
      )}

      {playlists && playlists.length > 0 && (
        <ul
          aria-label="My Playlists"
          className="mt-6 divide-y divide-border overflow-y-auto rounded-xl border border-border bg-surface"
        >
          {playlists.map((p) => (
            <li key={p.id} className="flex items-center gap-2 pr-2 hover:bg-surface-2">
              <Link
                to={`/playlists/${p.id}`}
                className="flex min-w-0 flex-1 flex-col px-4 py-3 focus-visible:-outline-offset-2"
              >
                <span dir="auto" className="truncate font-semibold text-text">
                  {p.name}
                </span>
                <span className="mt-1 text-sm text-muted">
                  {channelCount(p.entryCount)} ·{" "}
                  <time dateTime={p.updatedAt} title={absoluteTime(p.updatedAt)}>
                    Updated {relativeTime(p.updatedAt)}
                  </time>
                </span>
              </Link>
              <RowMenu
                playlist={p}
                onRename={(trigger) => {
                  returnTo.current = trigger;
                  setEditing({ kind: "rename", playlist: p });
                }}
                onDelete={(trigger) => {
                  returnTo.current = trigger;
                  setDeleting(p);
                }}
              />
            </li>
          ))}
        </ul>
      )}

      <PlaylistNameDialog
        open={editing !== null}
        variant={editing?.kind === "rename" ? "rename" : "create"}
        initialName={editing?.kind === "rename" ? editing.playlist.name : ""}
        initialDescription={editing?.kind === "rename" ? editing.playlist.description : ""}
        onOpenChange={(open) => !open && setEditing(null)}
        onReturnFocus={returnFocus}
        onSubmit={async ({ name, description }) => {
          if (editing?.kind === "rename") {
            await updatePlaylist(editing.playlist.id, { name, description });
          } else {
            await createPlaylist(name, description);
          }
          reload();
        }}
      />
      {importFlow.dialogs}
      <DeletePlaylistDialog
        open={deleting !== null}
        name={deleting?.name ?? ""}
        onOpenChange={(open) => !open && setDeleting(null)}
        onReturnFocus={returnFocus}
        onConfirm={() => deleting && void confirmDelete(deleting)}
      />
    </div>
  );
}

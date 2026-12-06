// "Add to playlist" (specs/006-playlists-portability contracts/ui.md "Add to playlist"): a
// Radix dropdown with one checkbox per playlist (research.md R7), in the channel detail panel
// and the player's top bar. Results are announced here as well as shown as a toast, because
// inside the player the toast region is hidden from screen readers.
import { useRef, useState } from "react";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { Check, ListPlus } from "lucide-react";
import {
  addToPlaylist,
  createPlaylistWithChannel,
  errorMessage,
  playlistsForChannel,
  removeChannelFromPlaylist,
  type PlaylistMembership,
} from "../lib/tauri";
import { PlaylistNameDialog } from "../features/playlists/PlaylistDialogs";
import { menuContent, menuItem, menuSeparator } from "./menuStyles";
import { showToast } from "./toastStore";

type AddToPlaylistMenuProps = {
  channelId: string;
  /** Classes of the trigger button, to match where it is shown. */
  className: string;
  /** Hide the button's text (the player's top bar), keeping it as the accessible name. */
  iconOnly?: boolean;
  /** Told when the menu or its dialog opens and closes (the player keeps its controls). */
  onOpenChange?: (open: boolean) => void;
};

export function AddToPlaylistMenu({
  channelId,
  className,
  iconOnly = false,
  onOpenChange,
}: AddToPlaylistMenuProps) {
  const [open, setOpen] = useState(false);
  const [playlists, setPlaylists] = useState<PlaylistMembership[] | null>(null);
  const [naming, setNaming] = useState(false);
  /** New playlist… was chosen: the dialog opens once the menu has closed, so the two modal
   *  layers do not overlap (a dialog opened from an open modal menu leaves the page inert). */
  const nameNext = useRef(false);
  const [announcement, setAnnouncement] = useState("");
  const trigger = useRef<HTMLButtonElement>(null);

  function tell(message: string, tone: "info" | "error" = "info") {
    setAnnouncement(message);
    showToast({ message, tone });
  }

  function changeOpen(next: boolean) {
    setOpen(next);
    onOpenChange?.(next || nameNext.current);
    if (next) {
      setPlaylists(null);
      playlistsForChannel(channelId).then(setPlaylists, (e: unknown) => {
        setOpen(false);
        tell(errorMessage(e), "error");
      });
    }
  }

  async function toggle(playlist: PlaylistMembership, add: boolean) {
    try {
      if (add) {
        await addToPlaylist(playlist.id, channelId);
        tell(`Added to ${playlist.name}`);
      } else {
        await removeChannelFromPlaylist(playlist.id, channelId);
        tell(`Removed from ${playlist.name}`);
      }
    } catch (e: unknown) {
      tell(errorMessage(e), "error");
    }
  }

  return (
    <>
      <DropdownMenu.Root open={open} onOpenChange={changeOpen}>
        <DropdownMenu.Trigger
          ref={trigger}
          aria-label={iconOnly ? "Add to playlist" : undefined}
          className={className}
        >
          <ListPlus aria-hidden="true" className="h-4 w-4" />
          {!iconOnly && "Add to playlist"}
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            align="start"
            sideOffset={4}
            className={`${menuContent} max-h-80 overflow-y-auto`}
            // Keys typed in the menu must not reach the player's shortcuts (Space, K, M, F, the
            // volume arrows). Escape and Tab still reach Radix, which listens on the document.
            onKeyDown={(e) => {
              if (e.key !== "Escape" && e.key !== "Tab") e.stopPropagation();
            }}
            onCloseAutoFocus={(e) => {
              if (!nameNext.current) return;
              e.preventDefault();
              nameNext.current = false;
              setNaming(true);
            }}
          >
            {playlists === null && (
              <DropdownMenu.Item className={menuItem} disabled>
                Loading…
              </DropdownMenu.Item>
            )}
            {playlists?.map((p) => (
              <DropdownMenu.CheckboxItem
                key={p.id}
                checked={p.contains}
                disabled={p.full && !p.contains}
                onCheckedChange={(checked) => void toggle(p, checked)}
                className={`${menuItem} pl-8 relative`}
              >
                <DropdownMenu.ItemIndicator className="absolute left-2 inline-flex">
                  <Check aria-hidden="true" className="h-4 w-4" />
                </DropdownMenu.ItemIndicator>
                <span dir="auto" className="min-w-0 truncate">
                  {p.name}
                </span>
                {p.full && !p.contains && <span className="ml-auto">(full)</span>}
              </DropdownMenu.CheckboxItem>
            ))}
            {playlists !== null && playlists.length > 0 && (
              <DropdownMenu.Separator className={menuSeparator} />
            )}
            <DropdownMenu.Item
              className={`${menuItem} pl-8`}
              onSelect={() => {
                nameNext.current = true;
                onOpenChange?.(true);
              }}
            >
              New playlist…
            </DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
      {/* A live region by attribute, not role, so the panel's and player's own statuses stay
          the only ones with that role. */}
      <p aria-live="polite" data-testid="playlist-menu-status" className="sr-only">
        {announcement}
      </p>
      <PlaylistNameDialog
        open={naming}
        variant="create-and-add"
        onOpenChange={(next) => {
          setNaming(next);
          if (!next) onOpenChange?.(false);
        }}
        onReturnFocus={() => trigger.current?.focus()}
        onSubmit={async ({ name }) => {
          const playlist = await createPlaylistWithChannel(name, channelId);
          tell(`Added to ${playlist.name}`);
        }}
      />
    </>
  );
}

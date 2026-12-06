// Saved details of a playlist entry no turned-on source lists (specs/006 contracts/ui.md
// "Open details"): what was saved with the playlist, with Play and Remove. No logo is fetched
// for such entries (research.md R12): initials only.
import { useRef } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { CloudOff, Play, Trash2, X } from "lucide-react";
import { ChannelLogo } from "../../components/ChannelLogo";
import type { PlaylistEntry } from "../../lib/tauri";
import { buttonPrimary, buttonSecondary, pill } from "../settings/sources/styles";

type SavedEntryPanelProps = {
  entry: PlaylistEntry | null;
  onClose: () => void;
  onReturnFocus: () => void;
  onPlay: (entry: PlaylistEntry, opener: HTMLElement) => void;
  onRemove: (entry: PlaylistEntry) => void;
};

export function SavedEntryPanel({
  entry,
  onClose,
  onReturnFocus,
  onPlay,
  onRemove,
}: SavedEntryPanelProps) {
  const playRef = useRef<HTMLButtonElement>(null);
  const fields: [string, string][] = entry
    ? [
        ["Country", entry.countryName ?? "Unknown"],
        ["Saved from", entry.sourceName ?? "Unknown"],
      ]
    : [];
  return (
    <Dialog.Root open={entry !== null} onOpenChange={(open) => !open && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-black/60" />
        <Dialog.Content
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            onReturnFocus();
          }}
          className="fixed inset-y-0 right-0 w-[26rem] max-w-[90vw] overflow-y-auto border-l border-border bg-surface p-6 text-text shadow-2xl"
        >
          {entry && (
            <>
              <div className="flex items-start gap-4">
                <ChannelLogo name={entry.name} hasLogo={false} className="h-16 w-16 text-xl" />
                <div className="min-w-0 flex-1">
                  <Dialog.Title dir="auto" className="break-words text-lg font-semibold">
                    {entry.name}
                  </Dialog.Title>
                  <span className={`${pill} mt-2 gap-1 border-muted text-muted`}>
                    <CloudOff aria-hidden="true" className="h-3 w-3" />
                    Not in your sources
                  </span>
                </div>
                <Dialog.Close
                  className="rounded p-1 text-muted hover:bg-surface-2 hover:text-text"
                  aria-label="Close"
                >
                  <X aria-hidden="true" className="h-5 w-5" />
                </Dialog.Close>
              </div>
              <Dialog.Description className="mt-4 text-text">
                This channel is not in any of your turned-on sources. It was saved with the
                playlist.
              </Dialog.Description>
              <div className="mt-4 flex flex-wrap gap-2">
                <button
                  ref={playRef}
                  type="button"
                  className={buttonPrimary}
                  onClick={(e) => onPlay(entry, e.currentTarget)}
                >
                  <Play aria-hidden="true" className="h-4 w-4" />
                  Play
                </button>
                <button type="button" className={buttonSecondary} onClick={() => onRemove(entry)}>
                  <Trash2 aria-hidden="true" className="h-4 w-4" />
                  Remove from playlist
                </button>
              </div>
              <dl className="mt-6 grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
                {fields.map(([label, value]) => (
                  <div key={label} className="contents">
                    <dt className="text-muted">{label}</dt>
                    <dd dir="auto" className="break-words">
                      {value}
                    </dd>
                  </div>
                ))}
              </dl>
            </>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

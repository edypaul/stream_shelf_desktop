// Import playlists… (specs/006-playlists-portability contracts/ui.md "Import"): the open dialog
// (in Rust), the preview, the refused-file alert and the result. Shared by My Playlists and
// Settings.
import { useRef, useState, type ReactNode } from "react";
import { useNavigate } from "react-router";
import * as AlertDialog from "@radix-ui/react-alert-dialog";
import { showToast } from "../../components/toastStore";
import { errorMessage, previewPlaylistImport, type ImportResult } from "../../lib/tauri";
import { buttonPrimary } from "../settings/sources/styles";
import { ImportPreviewDialog, type ReadyPreview } from "./ImportPreviewDialog";

const channelCount = (n: number) => `${n.toLocaleString()} channel${n === 1 ? "" : "s"}`;

/** The confirmation toasts of an import (contracts/ui.md "Import", "Result"). */
export function announceImport(result: ImportResult) {
  if (result.created.length > 0) {
    const channels = result.created.reduce((n, p) => n + p.entryCount, 0);
    const n = result.created.length;
    showToast({
      message: `Imported ${n.toLocaleString()} playlist${n === 1 ? "" : "s"} (${channelCount(channels)}).`,
    });
  }
  for (const m of result.merged) {
    showToast({
      message: `Merged ${channelCount(m.added)} into ${m.playlist.name}.`,
    });
  }
}

/** The file could not be used: its message and OK. */
function RefusedDialog({
  message,
  onClose,
  onReturnFocus,
}: {
  message: string | null;
  onClose: () => void;
  onReturnFocus: () => void;
}) {
  return (
    <AlertDialog.Root open={message !== null} onOpenChange={(open) => !open && onClose()}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-[70] bg-black/70" />
        <AlertDialog.Content
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            onReturnFocus();
          }}
          className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto z-[70] w-[28rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 text-text shadow-2xl"
        >
          <AlertDialog.Title className="text-lg font-semibold">
            This file can't be imported
          </AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-text">{message}</AlertDialog.Description>
          <div className="mt-6 flex justify-end">
            <AlertDialog.Action className={buttonPrimary}>OK</AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

type Options = {
  /** After an import that touched more than one playlist (one playlist opens instead). */
  onImportedMany?: () => void;
};

/** `start(trigger)` opens the file dialog; render `dialogs` once in the page. */
export function usePlaylistImport({ onImportedMany }: Options = {}): {
  start: (trigger: HTMLElement) => Promise<void>;
  dialogs: ReactNode;
} {
  const [preview, setPreview] = useState<ReadyPreview | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  const trigger = useRef<HTMLElement | null>(null);
  const navigate = useNavigate();

  async function start(from: HTMLElement) {
    trigger.current = from;
    try {
      const result = await previewPlaylistImport();
      if (result.status === "ready") setPreview(result);
    } catch (e: unknown) {
      setRefused(errorMessage(e));
    }
  }

  function imported(result: ImportResult) {
    announceImport(result);
    const touched = [...result.created, ...result.merged.map((m) => m.playlist)];
    if (touched.length === 1) {
      void navigate(`/playlists/${touched[0].id}`);
    } else {
      onImportedMany?.();
    }
  }

  const returnFocus = () => {
    if (trigger.current?.isConnected) trigger.current.focus();
  };

  return {
    start,
    dialogs: (
      <>
        <ImportPreviewDialog
          preview={preview}
          onClose={() => setPreview(null)}
          onImported={imported}
          onReturnFocus={returnFocus}
        />
        <RefusedDialog
          message={refused}
          onClose={() => setRefused(null)}
          onReturnFocus={returnFocus}
        />
      </>
    ),
  };
}

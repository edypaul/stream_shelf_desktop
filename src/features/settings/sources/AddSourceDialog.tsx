import { useId, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { Loader2, Plus } from "lucide-react";
import { useSourcesStore } from "../../../stores/sourcesStore";
import { MAX_SOURCE_NAME } from "./skipReasonText";
import { buttonPrimary, buttonSecondary } from "./styles";

/** "Add playlist file…" → optional name → native picker (contracts/ui.md). */
export function AddSourceDialog() {
  const importing = useSourcesStore((s) => s.importing);
  const add = useSourcesStore((s) => s.add);
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const nameId = useId();
  const hintId = useId();

  async function choose() {
    const result = await add(name);
    // Stay open if the picker was cancelled; close once there is something to show.
    if (result !== "cancelled") {
      setOpen(false);
      setName("");
    }
  }

  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Trigger className={buttonPrimary} disabled={importing}>
        <Plus aria-hidden="true" className="h-4 w-4" />
        Add playlist file…
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-black/70" />
        <Dialog.Content className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto w-[28rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 shadow-2xl">
          <Dialog.Title className="text-lg font-semibold">Add a playlist file</Dialog.Title>
          <Dialog.Description className="mt-2 text-muted">
            Choose an M3U or M3U8 file on this computer. Nothing is downloaded or played.
          </Dialog.Description>

          <label htmlFor={nameId} className="mt-5 block text-sm font-medium">
            Name
          </label>
          <input
            id={nameId}
            type="text"
            value={name}
            maxLength={MAX_SOURCE_NAME}
            aria-describedby={hintId}
            onChange={(e) => setName(e.target.value)}
            disabled={importing}
            className="mt-1 w-full rounded-md border border-border bg-bg px-3 py-2 text-text"
          />
          <p id={hintId} className="mt-1 text-sm text-muted">
            Leave empty to use the file name.
          </p>

          <div className="mt-6 flex items-center justify-end gap-3">
            {importing && (
              <span className="mr-auto flex items-center gap-2 text-sm text-muted">
                <Loader2 aria-hidden="true" className="h-4 w-4 motion-safe:animate-spin" />
                Importing…
              </span>
            )}
            <Dialog.Close className={buttonSecondary} disabled={importing}>
              Cancel
            </Dialog.Close>
            <button
              type="button"
              className={buttonPrimary}
              disabled={importing}
              onClick={() => void choose()}
            >
              Choose file…
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

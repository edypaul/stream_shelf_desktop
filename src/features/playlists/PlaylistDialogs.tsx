// Playlist dialogs (specs/006-playlists-portability contracts/ui.md "My Playlists"): the name
// and description dialog for New playlist, Rename and the menu's "Create and add", and the
// Delete confirmation. Both are controlled by the page that opens them.
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import * as AlertDialog from "@radix-ui/react-alert-dialog";
import * as Dialog from "@radix-ui/react-dialog";
import { errorMessage } from "../../lib/tauri";
import { buttonDanger, buttonPrimary, buttonSecondary } from "../settings/sources/styles";

/** data-model.md `Playlist.name`, in characters. */
export const NAME_MAX = 100;
/** data-model.md `Playlist.description`, in characters. */
export const DESCRIPTION_MAX = 500;
/** The name counter shows from this many characters on. */
const COUNTER_FROM = 80;

export type NameDialogVariant = "create" | "rename" | "create-and-add";

const TITLE: Record<NameDialogVariant, string> = {
  create: "New playlist",
  rename: "Rename playlist",
  "create-and-add": "New playlist",
};
const SUBMIT: Record<NameDialogVariant, string> = {
  create: "Create",
  rename: "Save",
  "create-and-add": "Create and add",
};

type NameDialogProps = {
  open: boolean;
  variant: NameDialogVariant;
  initialName?: string;
  initialDescription?: string;
  /** Throws an `AppError` to show its message under the field it concerns. */
  onSubmit: (values: { name: string; description: string }) => Promise<void>;
  onOpenChange: (open: boolean) => void;
  /** Where focus goes when the dialog closes. */
  onReturnFocus?: () => void;
};

const field =
  "mt-1 w-full rounded-md border border-border bg-bg px-3 py-2 text-text placeholder:text-muted";

export function PlaylistNameDialog({
  open,
  variant,
  initialName = "",
  initialDescription = "",
  onSubmit,
  onOpenChange,
  onReturnFocus,
}: NameDialogProps) {
  const [name, setName] = useState(initialName);
  const [description, setDescription] = useState(initialDescription);
  const [nameError, setNameError] = useState<string | null>(null);
  const [descriptionError, setDescriptionError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const nameId = useId();
  const nameErrorId = useId();
  const counterId = useId();
  const descriptionId = useId();
  const descriptionErrorId = useId();
  const withDescription = variant !== "create-and-add";

  // Start from the given values each time the dialog opens.
  const wasOpen = useRef(false);
  useEffect(() => {
    if (open && !wasOpen.current) {
      setName(initialName);
      setDescription(initialDescription);
      setNameError(null);
      setDescriptionError(null);
      setSaving(false);
    }
    wasOpen.current = open;
  }, [open, initialName, initialDescription]);

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!name.trim()) {
      setNameError("Enter a playlist name.");
      return;
    }
    setSaving(true);
    try {
      await onSubmit({ name, description });
      onOpenChange(false);
    } catch (err: unknown) {
      const message = errorMessage(err);
      if (message.startsWith("Descriptions")) setDescriptionError(message);
      else setNameError(message);
    } finally {
      setSaving(false);
    }
  }

  const length = [...name].length;
  const showCounter = length >= COUNTER_FROM;
  const nameDescribedBy =
    [nameError ? nameErrorId : null, showCounter ? counterId : null].filter(Boolean).join(" ") ||
    undefined;

  return (
    <Dialog.Root open={open} onOpenChange={(next) => !saving && onOpenChange(next)}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/70" />
        <Dialog.Content
          aria-describedby={undefined}
          onCloseAutoFocus={(e) => {
            if (!onReturnFocus) return;
            e.preventDefault();
            onReturnFocus();
          }}
          className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto z-[70] w-[30rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 text-text shadow-2xl"
        >
          <Dialog.Title className="text-lg font-semibold">{TITLE[variant]}</Dialog.Title>
          <form onSubmit={(e) => void submit(e)} noValidate>
            <label htmlFor={nameId} className="mt-5 block text-sm font-medium">
              Name
            </label>
            <input
              id={nameId}
              type="text"
              dir="auto"
              required
              aria-required="true"
              autoComplete="off"
              maxLength={NAME_MAX}
              value={name}
              aria-invalid={nameError ? true : undefined}
              aria-describedby={nameDescribedBy}
              onChange={(e) => {
                setName(e.target.value);
                setNameError(null);
              }}
              disabled={saving}
              className={field}
            />
            {showCounter && (
              <p id={counterId} className="mt-1 text-right text-xs text-muted">
                {length} of {NAME_MAX} characters
              </p>
            )}
            {nameError && (
              <p id={nameErrorId} role="alert" className="mt-2 text-sm text-danger">
                {nameError}
              </p>
            )}

            {withDescription && (
              <>
                <label htmlFor={descriptionId} className="mt-4 block text-sm font-medium">
                  Description <span className="font-normal text-muted">(optional)</span>
                </label>
                <textarea
                  id={descriptionId}
                  dir="auto"
                  rows={3}
                  maxLength={DESCRIPTION_MAX}
                  value={description}
                  aria-invalid={descriptionError ? true : undefined}
                  aria-describedby={descriptionError ? descriptionErrorId : undefined}
                  onChange={(e) => {
                    setDescription(e.target.value);
                    setDescriptionError(null);
                  }}
                  disabled={saving}
                  className={`${field} resize-y`}
                />
                {descriptionError && (
                  <p id={descriptionErrorId} role="alert" className="mt-2 text-sm text-danger">
                    {descriptionError}
                  </p>
                )}
              </>
            )}

            <div className="mt-6 flex justify-end gap-3">
              <Dialog.Close className={buttonSecondary} disabled={saving}>
                Cancel
              </Dialog.Close>
              <button type="submit" className={buttonPrimary} disabled={saving}>
                {SUBMIT[variant]}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

type DeleteDialogProps = {
  open: boolean;
  name: string;
  onConfirm: () => void;
  onOpenChange: (open: boolean) => void;
  onReturnFocus?: () => void;
};

/** "Delete “<name>”?" — Cancel is focused first. */
export function DeletePlaylistDialog({
  open,
  name,
  onConfirm,
  onOpenChange,
  onReturnFocus,
}: DeleteDialogProps) {
  return (
    <AlertDialog.Root open={open} onOpenChange={onOpenChange}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-[70] bg-black/70" />
        <AlertDialog.Content
          onCloseAutoFocus={(e) => {
            if (!onReturnFocus) return;
            e.preventDefault();
            onReturnFocus();
          }}
          className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto z-[70] w-[28rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 text-text shadow-2xl"
        >
          <AlertDialog.Title dir="auto" className="break-words text-lg font-semibold">
            Delete “{name}”?
          </AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-muted">
            The playlist and its order are deleted. Channels stay in your sources.
          </AlertDialog.Description>
          <div className="mt-6 flex justify-end gap-3">
            <AlertDialog.Cancel className={buttonSecondary}>Cancel</AlertDialog.Cancel>
            <AlertDialog.Action className={buttonDanger} onClick={onConfirm}>
              Delete
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

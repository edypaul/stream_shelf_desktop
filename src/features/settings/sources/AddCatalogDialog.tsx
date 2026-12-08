import { useId, useState, type FormEvent } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { Globe, Loader2 } from "lucide-react";
import { useSourcesStore } from "../../../stores/sourcesStore";
import { MAX_SOURCE_NAME } from "./skipReasonText";
import { buttonPrimary, buttonSecondary } from "./styles";

/** "Add catalog from web address…" (specs/003-stream-validation-scan/contracts/ui.md). */
export function AddCatalogDialog() {
  const importing = useSourcesStore((s) => s.importing);
  const addFromUrl = useSourcesStore((s) => s.addFromUrl);
  const [open, setOpen] = useState(false);
  const [address, setAddress] = useState("");
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [downloading, setDownloading] = useState(false);
  const addressId = useId();
  const nameId = useId();
  const errorId = useId();

  function onOpenChange(next: boolean) {
    if (downloading) return;
    setOpen(next);
    if (!next) {
      setAddress("");
      setName("");
      setError(null);
    }
  }

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!address.trim()) {
      setError("Enter the catalog's web address.");
      return;
    }
    setError(null);
    setDownloading(true);
    const failure = await addFromUrl(address, name);
    setDownloading(false);
    if (failure) setError(failure);
    else onOpenChange(false);
  }

  const busy = downloading || importing;

  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Trigger className={buttonSecondary} disabled={importing}>
        <Globe aria-hidden="true" className="h-4 w-4" />
        Add catalog from web address…
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-black/70" />
        <Dialog.Content className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto w-[30rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 shadow-2xl">
          <Dialog.Title className="text-lg font-semibold">Add a catalog from the web</Dialog.Title>
          <Dialog.Description className="mt-2 text-muted">
            Only add catalogs you are allowed to use.
          </Dialog.Description>

          <form onSubmit={(e) => void submit(e)} noValidate>
            <label htmlFor={addressId} className="mt-5 block text-sm font-medium">
              Address
            </label>
            <input
              id={addressId}
              type="url"
              required
              aria-required="true"
              inputMode="url"
              autoComplete="off"
              spellCheck={false}
              placeholder="https://example.com/channels.m3u"
              value={address}
              aria-invalid={error ? true : undefined}
              aria-describedby={error ? errorId : undefined}
              onChange={(e) => {
                setAddress(e.target.value);
                setError(null);
              }}
              disabled={busy}
              className="mt-1 w-full rounded-md border border-border bg-bg px-3 py-2 text-text placeholder:text-muted"
            />

            <label htmlFor={nameId} className="mt-4 block text-sm font-medium">
              Name <span className="font-normal text-muted">(optional)</span>
            </label>
            <input
              id={nameId}
              type="text"
              value={name}
              maxLength={MAX_SOURCE_NAME}
              onChange={(e) => setName(e.target.value)}
              disabled={busy}
              className="mt-1 w-full rounded-md border border-border bg-bg px-3 py-2 text-text"
            />

            {error && (
              <p id={errorId} role="alert" className="mt-3 text-sm text-danger">
                {error}
              </p>
            )}

            <div className="mt-6 flex items-center justify-end gap-3">
              {downloading && (
                <span className="mr-auto flex items-center gap-2 text-sm text-muted">
                  <Loader2 aria-hidden="true" className="h-4 w-4 motion-safe:animate-spin" />
                  Downloading…
                </span>
              )}
              <Dialog.Close className={buttonSecondary} disabled={busy}>
                Cancel
              </Dialog.Close>
              <button type="submit" className={buttonPrimary} disabled={busy}>
                Add
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

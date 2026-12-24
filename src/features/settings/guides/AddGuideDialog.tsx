// "Add guide from web address…" (specs/009-tv-guide contracts/ui.md "Settings → TV guide").
import { useId, useState, type FormEvent } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { Globe, Loader2 } from "lucide-react";
import { useGuidesStore } from "../../../stores/guidesStore";
import { buttonPrimary, buttonSecondary } from "../sources/styles";

export function AddGuideDialog() {
  const reading = useGuidesStore((s) => s.reading);
  const addUrl = useGuidesStore((s) => s.addUrl);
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
      setError("Enter the guide's web address.");
      return;
    }
    setError(null);
    setDownloading(true);
    const failure = await addUrl(address.trim(), name.trim() || undefined);
    setDownloading(false);
    if (failure) setError(failure);
    else onOpenChange(false);
  }

  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Trigger className={buttonSecondary} disabled={reading !== null}>
        <Globe aria-hidden="true" className="h-4 w-4" />
        Add guide from web address…
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-black/70" />
        <Dialog.Content className="fixed left-1/2 top-1/2 max-h-[90vh] w-[30rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-xl border border-border bg-surface p-6 shadow-2xl">
          <Dialog.Title className="text-lg font-semibold">Add a TV guide from the web</Dialog.Title>
          <Dialog.Description className="mt-2 text-muted">
            An XMLTV guide, plain or gzip-compressed. Only add guides you are allowed to use.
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
              placeholder="https://example.com/guide.xml.gz"
              value={address}
              aria-invalid={error ? true : undefined}
              aria-describedby={error ? errorId : undefined}
              onChange={(e) => {
                setAddress(e.target.value);
                setError(null);
              }}
              className="mt-1 w-full rounded-md border border-border bg-bg px-3 py-2 text-text"
            />
            <label htmlFor={nameId} className="mt-4 block text-sm font-medium">
              Name (optional)
            </label>
            <input
              id={nameId}
              type="text"
              maxLength={80}
              value={name}
              onChange={(e) => setName(e.target.value)}
              className="mt-1 w-full rounded-md border border-border bg-bg px-3 py-2 text-text"
            />
            {error && (
              <p id={errorId} role="alert" className="mt-3 text-sm text-danger">
                {error}
              </p>
            )}
            <div className="mt-6 flex justify-end gap-3">
              <Dialog.Close className={buttonSecondary} disabled={downloading}>
                Cancel
              </Dialog.Close>
              <button type="submit" className={buttonPrimary} disabled={downloading}>
                {downloading && (
                  <Loader2 aria-hidden="true" className="h-4 w-4 motion-safe:animate-spin" />
                )}
                {downloading ? "Reading…" : "Add"}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

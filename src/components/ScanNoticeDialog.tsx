// First-scan notice (FR-026; contracts/ui.md "First-scan notice"). Shown before the first scan
// starts, at startup or from Check now, until it is acknowledged.
import { useRef } from "react";
import * as AlertDialog from "@radix-ui/react-alert-dialog";
import { useScanStore } from "../stores/scanStore";
import { buttonPrimary, buttonSecondary } from "../features/settings/sources/styles";

export function ScanNoticeDialog() {
  const open = useScanStore((s) => s.notice !== null);
  const accept = useScanStore((s) => s.acceptNotice);
  const decline = useScanStore((s) => s.declineNotice);
  const dismiss = useScanStore((s) => s.dismissNotice);
  const continueRef = useRef<HTMLButtonElement>(null);

  return (
    <AlertDialog.Root open={open} onOpenChange={(next) => !next && dismiss()}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 bg-black/70" />
        <AlertDialog.Content
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            continueRef.current?.focus();
          }}
          className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto w-[30rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 shadow-2xl"
        >
          <AlertDialog.Title className="text-lg font-semibold">
            Check your channels?
          </AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-muted">
            StreamShelf checks each channel by contacting its stream server for a few seconds. This
            uses your internet connection and shows your IP address to those servers. You can turn
            automatic checks off at any time in Settings.
          </AlertDialog.Description>
          <div className="mt-6 flex flex-wrap justify-end gap-3">
            <button type="button" className={buttonSecondary} onClick={() => void decline()}>
              Turn off automatic checks
            </button>
            <button
              ref={continueRef}
              type="button"
              className={buttonPrimary}
              onClick={() => void accept()}
            >
              Continue
            </button>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

// Keyboard shortcuts dialog (specs/007-release-hardening contracts/ui.md): one table per area,
// built from the same registry as the global key handler (research.md R11).
import { Fragment } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { SHORTCUT_AREAS, SHORTCUTS, type Shortcut } from "../lib/shortcuts";
import { buttonSecondary } from "../features/settings/sources/styles";
import { useShortcutsStore } from "./shortcutsStore";

/** Keys as `<kbd>` elements joined with "+". */
export function Keys({ keys }: { keys: string[] }) {
  return (
    <>
      {keys.map((key, i) => (
        <Fragment key={key}>
          {i > 0 && <span aria-hidden="true"> + </span>}
          <kbd className="rounded border border-border bg-bg px-1.5 py-0.5 font-mono text-[13px] text-text">
            {key}
          </kbd>
        </Fragment>
      ))}
    </>
  );
}

/** The tables, also used by Help → Keyboard shortcuts (with its own `idPrefix`, so the two
 *  never share element IDs). */
export function ShortcutTables({
  headingLevel = 3,
  idPrefix = "shortcuts",
}: {
  headingLevel?: 2 | 3;
  idPrefix?: string;
}) {
  const Heading = headingLevel === 2 ? "h2" : "h3";
  return (
    <>
      {SHORTCUT_AREAS.map((area) => {
        const rows: Shortcut[] = SHORTCUTS.filter((s) => s.area === area);
        const id = `${idPrefix}-${area.toLowerCase()}`;
        return (
          <section key={area} aria-labelledby={id} className="mt-5">
            <Heading id={id} className="text-base font-semibold">
              {area}
            </Heading>
            <table aria-labelledby={id} className="mt-2 w-full border-collapse text-sm">
              <thead>
                <tr className="border-b border-border text-left text-muted">
                  <th scope="col" className="w-48 py-1.5 pr-4 font-medium">
                    Keys
                  </th>
                  <th scope="col" className="py-1.5 font-medium">
                    Action
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((s) => (
                  <tr key={s.keys.join("+")} className="border-b border-border/60 align-top">
                    <td className="whitespace-nowrap py-1.5 pr-4">
                      <Keys keys={s.keys} />
                    </td>
                    <td className="py-1.5">{s.action}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        );
      })}
    </>
  );
}

export function ShortcutsDialog() {
  const open = useShortcutsStore((s) => s.open);
  const close = useShortcutsStore((s) => s.close);
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-black/70" />
        <Dialog.Content
          onCloseAutoFocus={(e) => {
            // Opened by a key, not a trigger: return focus to where it was.
            e.preventDefault();
            const target = useShortcutsStore.getState().returnTo;
            if (target?.isConnected) target.focus();
          }}
          className="fixed left-1/2 top-1/2 flex max-h-[90vh] w-[40rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-xl border border-border bg-surface shadow-2xl"
        >
          <div className="px-6 pt-6">
            <Dialog.Title className="text-lg font-semibold">Keyboard shortcuts</Dialog.Title>
            <Dialog.Description className="mt-2 text-sm text-muted">
              Single-letter keys don&apos;t work while you type in a text field. Ctrl and F1
              shortcuts always do.
            </Dialog.Description>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto px-6 pb-2">
            <ShortcutTables />
          </div>
          <div className="flex justify-end border-t border-border px-6 py-4">
            <Dialog.Close className={buttonSecondary}>Close</Dialog.Close>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

// Whether the Keyboard shortcuts dialog is open (007 contracts/ui.md). Opened by F1 or ? from
// the app shell, and by Help → Keyboard shortcuts.
import { create } from "zustand";

type ShortcutsState = {
  open: boolean;
  /** Where focus was when the dialog opened; it goes back there on close. */
  returnTo: HTMLElement | null;
  show: () => void;
  close: () => void;
};

export const useShortcutsStore = create<ShortcutsState>()((set) => ({
  open: false,
  returnTo: null,
  show: () =>
    set((s) =>
      s.open
        ? s
        : {
            open: true,
            returnTo: document.activeElement instanceof HTMLElement ? document.activeElement : null,
          },
    ),
  close: () => set({ open: false }),
}));

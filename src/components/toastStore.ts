// Confirmation toasts (specs/006 research.md R13): a short message, optionally with one action
// such as Undo. Shown by `Toaster`, which the app shell renders once.
import { create } from "zustand";

/** Most toasts on screen; a new one drops the oldest. */
export const MAX_TOASTS = 3;
/** How long a toast stays, not counting time while hovered or focused (WCAG 2.2.1). */
export const TOAST_MS = 8_000;

export type ToastTone = "info" | "error";

export type Toast = {
  id: number;
  message: string;
  tone: ToastTone;
  action?: { label: string; run: () => void };
};

type ToastState = {
  toasts: Toast[];
  show: (toast: Omit<Toast, "id" | "tone"> & { tone?: ToastTone }) => number;
  dismiss: (id: number) => void;
};

let nextId = 1;

export const useToastStore = create<ToastState>()((set) => ({
  toasts: [],
  show(toast) {
    const id = nextId++;
    const added: Toast = { ...toast, tone: toast.tone ?? "info", id };
    set((s) => ({ toasts: [...s.toasts, added].slice(-MAX_TOASTS) }));
    return id;
  },
  dismiss(id) {
    set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
  },
}));

/** Show a toast from anywhere; returns its ID. */
export const showToast = (toast: Parameters<ToastState["show"]>[0]) =>
  useToastStore.getState().show(toast);

/** Tests: start with no toasts. */
export function resetToasts() {
  useToastStore.setState({ toasts: [] });
}

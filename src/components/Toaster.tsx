// Confirmation toasts (specs/006 research.md R13, contracts/ui.md): bottom right, above the
// player. Confirmations are read politely and errors at once. While the player is open its
// dialog hides the rest of the page from screen readers, so menus inside the player announce
// their own results; the toast is then only visual.
import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { TOAST_MS, useToastStore, type Toast } from "./toastStore";

function ToastItem({ toast }: { toast: Toast }) {
  const dismiss = useToastStore((s) => s.dismiss);
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const remaining = useRef(TOAST_MS);
  const paused = hovered || focused;

  // Count down only while neither hovered nor focused; keep what is left between pauses.
  useEffect(() => {
    if (paused) return;
    const started = Date.now();
    const timer = setTimeout(() => dismiss(toast.id), remaining.current);
    return () => {
      clearTimeout(timer);
      remaining.current = Math.max(0, remaining.current - (Date.now() - started));
    };
  }, [paused, dismiss, toast.id]);

  const error = toast.tone === "error";
  return (
    <li
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onFocus={() => setFocused(true)}
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) setFocused(false);
      }}
      className={`pointer-events-auto flex w-96 max-w-[90vw] items-start gap-3 rounded-lg border px-4 py-3 text-sm shadow-2xl ${
        error ? "border-danger/60 bg-surface-2 text-text" : "border-border bg-surface-2 text-text"
      }`}
    >
      <p className="min-w-0 flex-1 py-1" dir="auto">
        {toast.message}
      </p>
      {toast.action && (
        <button
          type="button"
          onClick={() => {
            toast.action?.run();
            dismiss(toast.id);
          }}
          className="rounded-md px-2 py-1 font-semibold text-text underline underline-offset-2 hover:bg-border"
        >
          {toast.action.label}
        </button>
      )}
      <button
        type="button"
        aria-label={`Dismiss: ${toast.message}`}
        onClick={() => dismiss(toast.id)}
        className="rounded-md p-1 text-muted hover:text-text"
      >
        <X aria-hidden="true" className="h-4 w-4" />
      </button>
    </li>
  );
}

export function Toaster() {
  const toasts = useToastStore((s) => s.toasts);
  const info = toasts.filter((t) => t.tone !== "error");
  const errors = toasts.filter((t) => t.tone === "error");
  return (
    <div className="pointer-events-none fixed bottom-4 right-4 z-[60] flex flex-col items-end gap-2">
      {/* Both regions stay mounted so screen readers notice what is added to them. They are
          live regions by attribute, not by role, so pages' own alerts and statuses stay the
          only ones with those roles. */}
      <div aria-live="assertive" data-testid="toasts-urgent">
        <ul className="flex flex-col items-end gap-2">
          {errors.map((t) => (
            <ToastItem key={t.id} toast={t} />
          ))}
        </ul>
      </div>
      <div aria-live="polite" data-testid="toasts-polite">
        <ul className="flex flex-col items-end gap-2">
          {info.map((t) => (
            <ToastItem key={t.id} toast={t} />
          ))}
        </ul>
      </div>
    </div>
  );
}

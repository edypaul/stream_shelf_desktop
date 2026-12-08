// Narrow layout (007 contracts/ui.md "Text size and narrow widths"): below 900 CSS px, which
// a 1024 px window reaches at 125% Text size, the sidebar becomes an icon rail.
import { useSyncExternalStore } from "react";

export const NARROW_QUERY = "(max-width: 899.98px)";

function query(): MediaQueryList | null {
  return typeof window.matchMedia === "function" ? window.matchMedia(NARROW_QUERY) : null;
}

function subscribe(onChange: () => void) {
  const list = query();
  list?.addEventListener("change", onChange);
  return () => list?.removeEventListener("change", onChange);
}

/** True while the window is narrower than 900 CSS px. */
export function useNarrow(): boolean {
  return useSyncExternalStore(subscribe, () => query()?.matches ?? false);
}

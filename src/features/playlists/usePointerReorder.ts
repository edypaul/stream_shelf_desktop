// Drag to reorder with pointer events (specs/006 research.md R6): HTML5 drag and drop does not
// reach the page while Tauri's window drop handler is on. The handle captures the pointer; the
// drop place comes from the row geometry of the virtual list (fixed row height); the list
// scrolls when the pointer is within 48 px of its edges; Escape cancels; a drop moves once.
import { useCallback, useEffect, useRef, useState, type PointerEvent, type RefObject } from "react";

/** Distance from the list's top or bottom edge that scrolls it during a drag. */
export const EDGE_PX = 48;
/** Pixels scrolled per tick near an edge. */
const SCROLL_STEP_PX = 12;
const SCROLL_TICK_MS = 30;

export type DragState = {
  /** Index of the dragged row. */
  from: number;
  /** The gap the row would drop into: 0 = above the first row, `count` = below the last. */
  gap: number;
};

type Options = {
  scrollRef: RefObject<HTMLElement | null>;
  rowHeight: number;
  count: number;
  /** Called once on a drop that changes the order; `to` is the final index. */
  onDrop: (from: number, to: number) => void;
};

/** The final index of a row dropped from `from` into `gap`. */
export const targetIndex = (from: number, gap: number) => (gap > from ? gap - 1 : gap);

export function usePointerReorder({ scrollRef, rowHeight, count, onDrop }: Options) {
  const [drag, setDrag] = useState<DragState | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const pointerY = useRef(0);
  const timer = useRef<ReturnType<typeof setInterval> | null>(null);

  const update = useCallback((next: DragState | null) => {
    dragRef.current = next;
    setDrag(next);
  }, []);

  const stopScrolling = () => {
    if (timer.current) clearInterval(timer.current);
    timer.current = null;
  };

  /** The gap under the pointer, from the list's top and scroll position. */
  const gapAt = useCallback(
    (clientY: number) => {
      const el = scrollRef.current;
      if (!el) return 0;
      const y = clientY - el.getBoundingClientRect().top + el.scrollTop;
      return Math.max(0, Math.min(count, Math.round(y / rowHeight)));
    },
    [scrollRef, rowHeight, count],
  );

  const cancel = useCallback(() => {
    stopScrolling();
    update(null);
  }, [update]);

  // Escape cancels a drag in progress.
  useEffect(() => {
    if (!drag) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        cancel();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [drag, cancel]);

  useEffect(() => stopScrolling, []);

  /** Scroll while the pointer stays near an edge. */
  const autoScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const y = pointerY.current;
    const direction = y < rect.top + EDGE_PX ? -1 : y > rect.bottom - EDGE_PX ? 1 : 0;
    if (direction === 0 || rect.height === 0) {
      stopScrolling();
      return;
    }
    if (timer.current) return;
    timer.current = setInterval(() => {
      const current = dragRef.current;
      if (!current) return stopScrolling();
      el.scrollTop += direction * SCROLL_STEP_PX;
      update({ ...current, gap: gapAt(pointerY.current) });
    }, SCROLL_TICK_MS);
  };

  /** Props for the drag handle of row `index`. */
  const handleProps = (index: number) => ({
    onPointerDown: (e: PointerEvent<HTMLElement>) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.currentTarget.setPointerCapture?.(e.pointerId);
      pointerY.current = e.clientY;
      update({ from: index, gap: index });
    },
    onPointerMove: (e: PointerEvent<HTMLElement>) => {
      const current = dragRef.current;
      if (!current) return;
      pointerY.current = e.clientY;
      const gap = gapAt(e.clientY);
      if (gap !== current.gap) update({ ...current, gap });
      autoScroll();
    },
    onPointerUp: (e: PointerEvent<HTMLElement>) => {
      const current = dragRef.current;
      e.currentTarget.releasePointerCapture?.(e.pointerId);
      cancel();
      if (!current) return;
      const to = targetIndex(current.from, current.gap);
      if (to !== current.from) onDrop(current.from, to);
    },
    onPointerCancel: () => cancel(),
  });

  return { drag, handleProps };
}

// Discover's virtual grid (specs/004-discovery-experience research.md R11): rows of N cards, N from
// the container width; pages requested for the rows near the viewport; one tabbable card
// (roving focus) and the keys of contracts/ui.md "Grid keyboard".
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { ChannelCard as Card } from "../../lib/tauri";
import { ChannelCard } from "./ChannelCard";

/** Card width and gap (research.md R11). */
export const CARD_WIDTH = 176;
export const GAP = 16;
/** Card height plus the gap under it. */
export const ROW_HEIGHT = 264;
/**
 * Space kept inside the scroll area on every side, so the focus outline (2 px, 2 px away) and the
 * 2 px hover lift of edge cards are not clipped. Offset by a negative margin, so cards stay
 * aligned with the search box.
 */
export const INSET = 6;

/** Cards per row for a container width. */
export const columnsFor = (width: number) =>
  Math.max(1, Math.floor((width + GAP) / (CARD_WIDTH + GAP)));

type ChannelGridProps = {
  label: string;
  total: number;
  pageSize: number;
  /** The loaded card at `index`, with live health applied; undefined while loading. */
  cardAt: (index: number) => Card | undefined;
  isMissing: (channelId: string) => boolean;
  /** Load page `page` if needed. */
  onNeedPage: (page: number) => void;
  onOpen: (card: Card, index: number) => void;
  /** Restored on return (FR-013). */
  initialScrollTop: number;
  focusIndex: number;
  onFocusIndex: (index: number) => void;
  /** Called on unmount with the last scroll offset. */
  onLeave: (scrollTop: number) => void;
  /** Old results while a reload runs. */
  dimmed?: boolean;
};

function SkeletonCard() {
  return (
    <span
      aria-hidden="true"
      className="flex h-full w-full flex-col items-center rounded-xl border border-border bg-surface p-3"
    >
      <span className="h-28 w-28 rounded-lg bg-surface-2 motion-safe:animate-pulse" />
      <span className="mt-3 h-3 w-3/4 rounded bg-surface-2 motion-safe:animate-pulse" />
      <span className="mt-2 h-3 w-1/2 rounded bg-surface-2 motion-safe:animate-pulse" />
    </span>
  );
}

export function ChannelGrid(props: ChannelGridProps) {
  const { total, pageSize, cardAt, onNeedPage, focusIndex, onFocusIndex } = props;
  const scrollRef = useRef<HTMLDivElement>(null);
  const scrollTop = useRef(props.initialScrollTop);
  const focusPending = useRef(false);
  const [width, setWidth] = useState(0);

  // Columns follow the container width.
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const measure = () => setWidth(el.clientWidth - 2 * INSET);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  // Back where the user left Discover (FR-013); `initialOffset` only seeds the virtualizer.
  const restoreTo = useRef(props.initialScrollTop);
  useLayoutEffect(() => {
    if (scrollRef.current && restoreTo.current > 0) {
      scrollRef.current.scrollTop = restoreTo.current;
    }
  }, []);

  const cols = columnsFor(width);
  const rows = Math.ceil(total / cols);
  const active = Math.min(focusIndex, Math.max(0, total - 1));

  const virtualizer = useVirtualizer({
    count: rows,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    paddingStart: INSET,
    paddingEnd: INSET,
    overscan: 2,
    initialOffset: props.initialScrollTop,
  });
  const items = virtualizer.getVirtualItems();

  // Request the pages of the rendered rows.
  const firstRow = items[0]?.index;
  const lastRow = items[items.length - 1]?.index;
  useEffect(() => {
    if (firstRow === undefined || lastRow === undefined) return;
    const from = Math.floor((firstRow * cols) / pageSize);
    const to = Math.floor(Math.min(total - 1, (lastRow + 1) * cols - 1) / pageSize);
    for (let p = from; p <= to; p++) onNeedPage(p);
  }, [firstRow, lastRow, cols, total, pageSize, onNeedPage]);

  // Save the scroll offset when Discover is left.
  const { onLeave } = props;
  useEffect(() => () => onLeave(scrollTop.current), [onLeave]);

  // Move focus to the active card once it is rendered and loaded.
  useEffect(() => {
    if (!focusPending.current) return;
    const card = scrollRef.current?.querySelector<HTMLElement>(`[data-index="${active}"]`);
    if (card) {
      focusPending.current = false;
      card.focus();
    }
  });

  function moveTo(index: number) {
    const next = Math.max(0, Math.min(total - 1, index));
    focusPending.current = true;
    onFocusIndex(next);
    virtualizer.scrollToIndex(Math.floor(next / cols));
  }

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (total === 0) return;
    const row = Math.floor(active / cols);
    const rowStart = row * cols;
    const lastIndex = total - 1;
    const visibleRows = Math.max(
      1,
      Math.floor((scrollRef.current?.clientHeight ?? 0) / ROW_HEIGHT),
    );
    let next: number | null = null;
    switch (e.key) {
      case "ArrowRight":
        next = active + 1;
        break;
      case "ArrowLeft":
        next = active - 1;
        break;
      case "ArrowDown":
        // Same column on the next row, or the last card when that row is shorter.
        if (row < rows - 1) next = Math.min(active + cols, lastIndex);
        break;
      case "ArrowUp":
        if (row > 0) next = active - cols;
        break;
      case "Home":
        next = e.ctrlKey ? 0 : rowStart;
        break;
      case "End":
        next = e.ctrlKey ? lastIndex : Math.min(rowStart + cols - 1, lastIndex);
        break;
      case "PageDown":
        next = Math.min(active + visibleRows * cols, lastIndex);
        break;
      case "PageUp":
        next = Math.max(active - visibleRows * cols, active % cols);
        break;
      default:
        return;
    }
    e.preventDefault();
    if (next !== null && next !== active) moveTo(next);
  }

  return (
    <div
      ref={scrollRef}
      data-testid="discover-scroll"
      onScroll={(e) => {
        scrollTop.current = e.currentTarget.scrollTop;
      }}
      style={{ margin: `-${INSET}px -${INSET}px 0` }}
      className={`min-h-64 flex-1 overflow-y-auto motion-safe:transition-opacity ${
        props.dimmed ? "opacity-50" : ""
      }`}
    >
      {/* Arrow, Home/End and Page keys bubble up from the focused card (roving tabindex), so */}
      {/* the card inside takes focus, not the grid itself. */}
      {/* eslint-disable-next-line jsx-a11y/interactive-supports-focus */}
      <div
        role="grid"
        aria-label={props.label}
        aria-rowcount={rows}
        aria-colcount={cols}
        aria-busy={props.dimmed || undefined}
        onKeyDown={onKeyDown}
        className="relative w-full"
        style={{ height: virtualizer.getTotalSize() }}
      >
        {items.map((item) => (
          <div
            key={item.key}
            role="row"
            aria-rowindex={item.index + 1}
            className="absolute top-0 flex"
            style={{
              left: INSET,
              right: INSET,
              height: ROW_HEIGHT,
              gap: GAP,
              paddingBottom: GAP,
              transform: `translateY(${item.start}px)`,
            }}
          >
            {Array.from({ length: cols }, (_, c) => {
              const index = item.index * cols + c;
              if (index >= total) return null;
              const card = cardAt(index);
              return (
                <div
                  key={c}
                  role="gridcell"
                  aria-colindex={c + 1}
                  className="h-full shrink-0"
                  style={{ width: CARD_WIDTH }}
                >
                  {card ? (
                    <ChannelCard
                      card={card}
                      index={index}
                      missing={props.isMissing(card.id)}
                      tabbable={index === active}
                      onOpen={() => {
                        onFocusIndex(index);
                        props.onOpen(card, index);
                      }}
                      onFocus={() => index !== active && onFocusIndex(index)}
                    />
                  ) : (
                    <SkeletonCard />
                  )}
                </div>
              );
            })}
          </div>
        ))}
      </div>
    </div>
  );
}

/** Focus the card at `index` if it is rendered (used when the detail panel closes). */
export function focusCard(root: ParentNode | null, index: number): boolean {
  const card = root?.querySelector<HTMLElement>(`[data-index="${index}"]`);
  card?.focus();
  return card !== null && card !== undefined;
}

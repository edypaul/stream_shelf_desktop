// One Home row (specs/008-home-screen contracts/ui.md "Rows", research.md R9): a titled list
// of at most 12 items that wraps onto more lines (never sideways), with "See all". One tab
// stop per row: arrow keys move between items, across wrapped lines too, Home/End go to the
// ends, and Tab leaves the row.
import { useId, useState, type KeyboardEvent, type ReactNode } from "react";
import { Link } from "react-router";

export type RowItemProps = {
  index: number;
  /** Only the row's active item is in the tab order. */
  tabbable: boolean;
  onFocus: () => void;
};

type HomeRowProps<T> = {
  title: string;
  /** Where "See all" goes, and what to do first (e.g. set Discover's filters). */
  seeAll: { to: string; onClick?: () => void };
  items: T[];
  itemKey: (item: T) => string;
  renderItem: (item: T, props: RowItemProps) => ReactNode;
  /** `cards`: Discover-sized cards; `wide`: one-line entries (Recently Played, playlists). */
  variant?: "cards" | "wide";
};

const GRID = {
  cards: "grid-cols-[repeat(auto-fill,minmax(10rem,1fr))]",
  wide: "grid-cols-[repeat(auto-fill,minmax(18rem,1fr))]",
};

/** The focusable element of each item, in order. */
function itemTargets(list: HTMLElement): HTMLElement[] {
  return [...list.querySelectorAll<HTMLElement>(":scope > li")]
    .map((li) => li.querySelector<HTMLElement>("button, a"))
    .filter((el): el is HTMLElement => el !== null);
}

/** Items per line: how many share the first item's top edge (all of them when not laid out). */
function columns(targets: HTMLElement[]): number {
  const top = targets[0]?.getBoundingClientRect().top;
  const n = targets.findIndex((t) => t.getBoundingClientRect().top !== top);
  return n === -1 ? targets.length : n;
}

export function HomeRow<T>({
  title,
  seeAll,
  items,
  itemKey,
  renderItem,
  variant = "cards",
}: HomeRowProps<T>) {
  const headingId = useId();
  const [active, setActive] = useState(0);
  const current = Math.min(active, items.length - 1);

  function onKeyDown(e: KeyboardEvent<HTMLUListElement>) {
    const targets = itemTargets(e.currentTarget);
    const from = targets.indexOf(document.activeElement as HTMLElement);
    if (from === -1 || e.altKey || e.ctrlKey || e.metaKey) return;
    const cols = columns(targets);
    const last = targets.length - 1;
    const next = {
      ArrowRight: Math.min(from + 1, last),
      ArrowLeft: Math.max(from - 1, 0),
      ArrowDown: from + cols <= last ? from + cols : from,
      ArrowUp: from - cols >= 0 ? from - cols : from,
      Home: 0,
      End: last,
    }[e.key];
    if (next === undefined) return;
    e.preventDefault();
    setActive(next);
    targets[next]?.focus();
  }

  return (
    <section aria-labelledby={headingId} className="mt-10">
      <div className="flex items-baseline justify-between gap-4">
        <h2 id={headingId} className="text-xl font-semibold">
          {title}
        </h2>
        <Link
          to={seeAll.to}
          onClick={seeAll.onClick}
          aria-label={`See all ${title}`}
          className="shrink-0 text-sm text-text underline underline-offset-2 hover:text-accent"
        >
          See all
        </Link>
      </div>
      {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- arrow keys move between the row's items */}
      <ul
        aria-labelledby={headingId}
        onKeyDown={onKeyDown}
        className={`mt-3 grid gap-4 ${GRID[variant]}`}
      >
        {items.map((item, index) => (
          <li key={itemKey(item)}>
            {renderItem(item, {
              index,
              tabbable: index === current,
              onFocus: () => setActive(index),
            })}
          </li>
        ))}
      </ul>
    </section>
  );
}

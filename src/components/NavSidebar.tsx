import { useState, type FocusEvent, type KeyboardEvent, type MouseEvent } from "react";
import { NavLink } from "react-router";
import {
  CircleHelp,
  Clapperboard,
  Compass,
  Globe,
  History,
  House,
  Languages,
  ListVideo,
  Settings,
  type LucideIcon,
} from "lucide-react";
import { useNarrow } from "../lib/useNarrow";
import { ScanStatusIndicator } from "./ScanStatusIndicator";

type NavItem = { to: string; label: string; icon: LucideIcon };

// Order and routes fixed by contracts/ui-routes.md (FR-003).
export const NAV_ITEMS: readonly NavItem[] = [
  { to: "/", label: "Home", icon: House },
  { to: "/discover", label: "Discover", icon: Compass },
  { to: "/countries", label: "Countries", icon: Globe },
  { to: "/languages", label: "Languages", icon: Languages },
  { to: "/genres", label: "Genres", icon: Clapperboard },
  { to: "/playlists", label: "My Playlists", icon: ListVideo },
  { to: "/recent", label: "Recently Played", icon: History },
  { to: "/settings", label: "Settings", icon: Settings },
  // specs/007-release-hardening contracts/ui.md "Help"
  { to: "/help", label: "Help", icon: CircleHelp },
];

/** Arrow Up/Down (wrapping), Home and End move focus between nav links. */
function handleKeyDown(event: KeyboardEvent<HTMLUListElement>) {
  const links = Array.from(event.currentTarget.querySelectorAll<HTMLAnchorElement>("a"));
  const current = links.indexOf(document.activeElement as HTMLAnchorElement);
  if (current === -1) return;

  const last = links.length - 1;
  const next: Record<string, number> = {
    ArrowDown: current === last ? 0 : current + 1,
    ArrowUp: current === 0 ? last : current - 1,
    Home: 0,
    End: last,
  };
  if (event.key in next) {
    event.preventDefault();
    links[next[event.key]].focus();
  }
}

/** A rail item's name, shown beside it on hover or focus. */
type Tip = { label: string; top: number; left: number };

export function NavSidebar() {
  // Below 900 CSS px the sidebar is a 56 px icon rail (007 contracts/ui.md "Text size and
  // narrow widths"); each link keeps its name for assistive technology and shows it as a tip.
  const narrow = useNarrow();
  const [tip, setTip] = useState<Tip | null>(null);
  const showTip = (label: string) => (e: MouseEvent<HTMLElement> | FocusEvent<HTMLElement>) => {
    if (!narrow) return;
    const box = e.currentTarget.getBoundingClientRect();
    setTip({ label, top: box.top + box.height / 2, left: box.right + 8 });
  };
  const hideTip = () => setTip(null);

  return (
    <aside
      className={`flex shrink-0 flex-col border-r border-border bg-surface ${narrow ? "w-14" : "w-60"}`}
    >
      <div className={narrow ? "pb-4 pt-5 text-center" : "px-6 pb-6 pt-7"}>
        <span className="font-display text-2xl font-bold tracking-tight">
          {narrow ? (
            <>
              <span aria-hidden="true" className="text-accent">
                S
              </span>
              <span className="sr-only">StreamShelf</span>
            </>
          ) : (
            <>
              <span className="text-accent">Stream</span>Shelf
            </>
          )}
        </span>
      </div>
      <nav aria-label="Primary" className={`flex-1 overflow-y-auto ${narrow ? "px-1.5" : "px-3"}`}>
        {/* Arrow-key handling on the list is a progressive enhancement over Tab. */}
        {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions */}
        <ul className="space-y-1" onKeyDown={handleKeyDown}>
          {NAV_ITEMS.map(({ to, label, icon: Icon }) => (
            <li key={to}>
              <NavLink
                to={to}
                end={to === "/"}
                onMouseEnter={showTip(label)}
                onMouseLeave={hideTip}
                onFocus={showTip(label)}
                onBlur={hideTip}
                className={({ isActive }) =>
                  [
                    "group relative flex items-center gap-3 rounded-md py-2.5 text-[15px]",
                    // The focus ring is drawn just inside the item, so it neither covers the
                    // active bar nor is cut off at the sidebar's edges.
                    "focus-visible:-outline-offset-2",
                    narrow ? "justify-center px-0" : "px-3",
                    // High contrast: the selected item gets a border as well as its marker.
                    "forced-colors:border",
                    "motion-safe:transition-colors",
                    isActive
                      ? "bg-surface-2 font-semibold text-text forced-colors:border-[CanvasText]"
                      : "text-muted hover:bg-surface-2 hover:text-text forced-colors:border-transparent",
                  ].join(" ")
                }
              >
                {({ isActive }) => (
                  <>
                    {/* Active indicator: a bar + bold weight, not color alone (FR-004). */}
                    <span
                      aria-hidden="true"
                      className={`absolute inset-y-1.5 left-1 w-1 rounded-full ${
                        isActive ? "bg-accent forced-colors:bg-[Highlight]" : "bg-transparent"
                      }`}
                    />
                    <Icon aria-hidden="true" className="h-5 w-5 shrink-0" />
                    <span className={narrow ? "sr-only" : undefined}>{label}</span>
                  </>
                )}
              </NavLink>
            </li>
          ))}
        </ul>
      </nav>
      {/* Reached after the navigation items (contracts/ui.md "Keyboard"). In the rail, the
          app shell shows it under the page instead. */}
      {!narrow && <ScanStatusIndicator />}
      {narrow && tip && (
        <div
          aria-hidden="true"
          className="pointer-events-none fixed z-[90] -translate-y-1/2 whitespace-nowrap rounded-md border border-border bg-surface-2 px-2.5 py-1 text-sm text-text shadow-xl forced-colors:border-[CanvasText]"
          style={{ top: tip.top, left: tip.left }}
        >
          {tip.label}
        </div>
      )}
    </aside>
  );
}

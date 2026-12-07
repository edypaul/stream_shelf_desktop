import type { KeyboardEvent } from "react";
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

export function NavSidebar() {
  return (
    <aside className="flex w-60 shrink-0 flex-col border-r border-border bg-surface">
      <div className="px-6 pb-6 pt-7">
        <span className="font-display text-2xl font-bold tracking-tight">
          <span className="text-accent">Stream</span>Shelf
        </span>
      </div>
      <nav aria-label="Primary" className="flex-1 overflow-y-auto px-3">
        {/* Arrow-key handling on the list is a progressive enhancement over Tab. */}
        {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions */}
        <ul className="space-y-1" onKeyDown={handleKeyDown}>
          {NAV_ITEMS.map(({ to, label, icon: Icon }) => (
            <li key={to}>
              <NavLink
                to={to}
                end={to === "/"}
                className={({ isActive }) =>
                  [
                    "group relative flex items-center gap-3 rounded-md px-3 py-2.5 text-[15px]",
                    "motion-safe:transition-colors",
                    isActive
                      ? "bg-surface-2 font-semibold text-text"
                      : "text-muted hover:bg-surface-2 hover:text-text",
                  ].join(" ")
                }
              >
                {({ isActive }) => (
                  <>
                    {/* Active indicator: a bar + bold weight, not color alone (FR-004). */}
                    <span
                      aria-hidden="true"
                      className={`absolute inset-y-1.5 left-0 w-1 rounded-full ${
                        isActive ? "bg-accent" : "bg-transparent"
                      }`}
                    />
                    <Icon aria-hidden="true" className="h-5 w-5 shrink-0" />
                    <span>{label}</span>
                  </>
                )}
              </NavLink>
            </li>
          ))}
        </ul>
      </nav>
      {/* Reached after the navigation items (contracts/ui.md "Keyboard"). */}
      <ScanStatusIndicator />
    </aside>
  );
}

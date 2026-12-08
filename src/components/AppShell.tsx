import { useEffect, useRef, type MouseEvent } from "react";
import { Outlet, useLocation, useNavigate } from "react-router";
import { PlayerView } from "../features/player/PlayerView";
import { usePlayerStore } from "../features/player/playerStore";
import { globalAction, isTextField } from "../lib/shortcuts";
import { useNarrow } from "../lib/useNarrow";
import { useScanStore } from "../stores/scanStore";
import { NAV_ITEMS, NavSidebar } from "./NavSidebar";
import { ScanNoticeDialog } from "./ScanNoticeDialog";
import { ScanStatusIndicator } from "./ScanStatusIndicator";
import { ShortcutsDialog } from "./ShortcutsDialog";
import { useShortcutsStore } from "./shortcutsStore";
import { Toaster } from "./Toaster";

/** What gets focus after a navigation. */
type FocusAfterNav = "main" | "heading" | "none";

/** Frames to wait for a page heading that renders after its data loads. */
const HEADING_WAIT_FRAMES = 30;

/** Focus the page's `h1` (made focusable), or the main region until it appears. */
function focusHeading(main: HTMLElement | null, frames = HEADING_WAIT_FRAMES) {
  const h1 = main?.querySelector("h1");
  if (h1) {
    if (!h1.hasAttribute("tabindex")) h1.setAttribute("tabindex", "-1");
    h1.focus();
    return;
  }
  main?.focus();
  if (frames > 0) requestAnimationFrame(() => focusHeading(main, frames - 1));
}

/** A modal (dialog, alert or the player) is open: page shortcuts stay with it. */
function modalOpen(): boolean {
  return (
    usePlayerStore.getState().status !== "idle" ||
    document.querySelector('[role="dialog"], [role="alertdialog"]') !== null
  );
}

/** Layout: skip link → primary navigation → main content (contracts/ui-routes.md), with the
 *  player over everything while it is open (005 research.md R11). */
export function AppShell() {
  const playerOpen = usePlayerStore((s) => s.status !== "idle");
  const mainRef = useRef<HTMLElement>(null);
  const { pathname, state: navState } = useLocation();
  // Read in the pathname effect below without re-running it when only the state changes.
  const navStateRef = useRef(navState);
  navStateRef.current = navState;
  const navigate = useNavigate();
  const isFirstRender = useRef(true);
  const focusAfterNav = useRef<FocusAfterNav>("main");
  const showShortcuts = useShortcutsStore((s) => s.show);
  const narrow = useNarrow();

  // Move focus after each navigation (not on first load): to the main region after a click, to
  // the page heading after Ctrl+1…9, and nowhere after Ctrl+F (Discover focuses its search).
  useEffect(() => {
    if (isFirstRender.current) {
      isFirstRender.current = false;
      return;
    }
    const target = focusAfterNav.current;
    focusAfterNav.current = "main";
    // A link that names a section to focus (008, `useFocusSection`): the page does it.
    if ((navStateRef.current as { focusSection?: string } | null)?.focusSection) return;
    if (target === "heading") focusHeading(mainRef.current);
    else if (target === "main") mainRef.current?.focus();
  }, [pathname]);

  // Global shortcuts (007 research.md R11; src/lib/shortcuts.ts). Pages register their own
  // listeners first, so a key a page has handled (Discover's Ctrl+F) arrives prevented.
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.defaultPrevented || e.repeat || modalOpen()) return;
      const action = globalAction(e, isTextField(document.activeElement));
      // On Discover, its own Ctrl+F handler focuses the search.
      if (!action || (action.kind === "search" && pathname === "/discover")) return;
      e.preventDefault();
      if (action.kind === "shortcuts") {
        showShortcuts();
      } else if (action.kind === "search") {
        focusAfterNav.current = "none";
        void navigate("/discover", { state: { focusSearch: true } });
      } else {
        const to = NAV_ITEMS[action.index].to;
        if (to === pathname) {
          focusHeading(mainRef.current);
        } else {
          focusAfterNav.current = "heading";
          void navigate(to);
        }
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [navigate, pathname, showShortcuts]);

  // The shell renders stored data first; then the startup scan is requested once per app
  // run (FR-016, SC-003). The store and the backend both ignore repeats.
  const requestStartupScan = useScanStore((s) => s.requestStartupScan);
  useEffect(() => {
    void requestStartupScan();
  }, [requestStartupScan]);

  // The router uses the URL hash, so the skip link must not change it.
  const skipToContent = (event: MouseEvent<HTMLAnchorElement>) => {
    event.preventDefault();
    mainRef.current?.focus();
  };

  return (
    <>
      {/* The page stays mounted under the player, so closing it returns to the same state
          (FR-006); `inert` keeps it out of reach meanwhile. */}
      <div className="flex h-full min-h-0" inert={playerOpen} data-testid="app-page">
        <a
          href="#content"
          onClick={skipToContent}
          className="sr-only focus:not-sr-only focus:absolute focus:left-3 focus:top-3 focus:z-50 focus:rounded-md focus:bg-surface-2 focus:px-4 focus:py-2"
        >
          Skip to content
        </a>
        <NavSidebar />
        {/* `relative` keeps screen-reader-only (absolutely positioned) text inside the scroll
          area; otherwise it can sit below the window and add a second scrollbar. */}
        <div className="flex min-w-0 flex-1 flex-col">
          <main
            id="content"
            ref={mainRef}
            tabIndex={-1}
            className="relative min-h-0 min-w-0 flex-1 overflow-y-auto"
          >
            <Outlet />
          </main>
          {/* The icon rail has no room for channel checks: they sit under the page. */}
          {narrow && <ScanStatusIndicator />}
        </div>
        <ScanNoticeDialog />
      </div>
      <PlayerView />
      <ShortcutsDialog />
      {/* After the player, so confirmations show above it (006 research.md R13). */}
      <Toaster />
    </>
  );
}

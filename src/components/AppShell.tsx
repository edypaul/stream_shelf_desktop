import { useEffect, useRef, type MouseEvent } from "react";
import { Outlet, useLocation } from "react-router";
import { PlayerView } from "../features/player/PlayerView";
import { usePlayerStore } from "../features/player/playerStore";
import { useScanStore } from "../stores/scanStore";
import { NavSidebar } from "./NavSidebar";
import { ScanNoticeDialog } from "./ScanNoticeDialog";
import { Toaster } from "./Toaster";

/** Layout: skip link → primary navigation → main content (contracts/ui-routes.md), with the
 *  player over everything while it is open (005 research.md R11). */
export function AppShell() {
  const playerOpen = usePlayerStore((s) => s.status !== "idle");
  const mainRef = useRef<HTMLElement>(null);
  const { pathname } = useLocation();
  const isFirstRender = useRef(true);

  // Move focus to the main region after each navigation (not on first load).
  useEffect(() => {
    if (isFirstRender.current) {
      isFirstRender.current = false;
      return;
    }
    mainRef.current?.focus();
  }, [pathname]);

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
        <main
          id="content"
          ref={mainRef}
          tabIndex={-1}
          className="relative min-w-0 flex-1 overflow-y-auto"
        >
          <Outlet />
        </main>
        <ScanNoticeDialog />
      </div>
      <PlayerView />
      {/* After the player, so confirmations show above it (006 research.md R13). */}
      <Toaster />
    </>
  );
}

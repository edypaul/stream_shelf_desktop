import { useEffect, useRef, type MouseEvent } from "react";
import { Outlet, useLocation } from "react-router";
import { NavSidebar } from "./NavSidebar";

/** Layout: skip link → primary navigation → main content (contracts/ui-routes.md). */
export function AppShell() {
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

  // The router uses the URL hash, so the skip link must not change it.
  const skipToContent = (event: MouseEvent<HTMLAnchorElement>) => {
    event.preventDefault();
    mainRef.current?.focus();
  };

  return (
    <div className="flex h-full min-h-0">
      <a
        href="#content"
        onClick={skipToContent}
        className="sr-only focus:not-sr-only focus:absolute focus:left-3 focus:top-3 focus:z-50 focus:rounded-md focus:bg-surface-2 focus:px-4 focus:py-2"
      >
        Skip to content
      </a>
      <NavSidebar />
      <main id="content" ref={mainRef} tabIndex={-1} className="min-w-0 flex-1 overflow-y-auto">
        <Outlet />
      </main>
    </div>
  );
}

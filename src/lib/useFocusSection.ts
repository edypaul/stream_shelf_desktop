// Open a page at a section (specs/008-home-screen T015): a link passes
// `state: { focusSection: <heading id> }`, and the page scrolls to that heading and focuses it
// once it is rendered. AppShell leaves focus alone for such navigations.
import { useEffect } from "react";
import { useLocation } from "react-router";

/** Frames to wait for the heading, for pages that render after loading. */
const WAIT_FRAMES = 30;

export type FocusSectionState = { focusSection?: string };

/** Focus the heading named in the location state, once it exists. */
export function useFocusSection() {
  const { state, key } = useLocation();
  const id = (state as FocusSectionState | null)?.focusSection;
  useEffect(() => {
    if (!id) return;
    let frame = 0;
    let handle = 0;
    const attempt = () => {
      const el = document.getElementById(id);
      if (el) {
        if (!el.hasAttribute("tabindex")) el.setAttribute("tabindex", "-1");
        el.scrollIntoView?.({ block: "start" });
        el.focus();
      } else if (frame++ < WAIT_FRAMES) {
        handle = requestAnimationFrame(attempt);
      }
    };
    attempt();
    return () => cancelAnimationFrame(handle);
  }, [id, key]);
}

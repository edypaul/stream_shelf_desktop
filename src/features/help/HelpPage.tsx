// `#/help` (specs/007-release-hardening contracts/ui.md "Help", research.md R15): the user guide,
// one component per section, with a contents list. Works offline.
import {
  GettingStarted,
  HealthLabels,
  KeyboardShortcuts,
  Playing,
  PlaylistsAndFiles,
  Sources,
  TvGuide,
} from "./guideSections";
import { useFocusSection } from "../../lib/useFocusSection";
import { HelpLink } from "./HelpSection";
import { AboutThisVersion, LegalAndUsage, Privacy, Troubleshooting } from "./policySections";

/** The sections in order (research.md R15; TV guide added by 009). `id` is the section's anchor. */
export const HELP_SECTIONS = [
  { id: "help-getting-started", title: "Getting started", Section: GettingStarted },
  { id: "help-sources", title: "Sources", Section: Sources },
  { id: "help-tv-guide", title: "TV guide", Section: TvGuide },
  { id: "help-health", title: "Health labels", Section: HealthLabels },
  { id: "help-playing", title: "Playing", Section: Playing },
  { id: "help-playlists", title: "Playlists and files", Section: PlaylistsAndFiles },
  { id: "help-shortcuts", title: "Keyboard shortcuts", Section: KeyboardShortcuts },
  { id: "help-privacy", title: "Privacy", Section: Privacy },
  { id: "help-legal", title: "Legal and usage", Section: LegalAndUsage },
  { id: "help-troubleshooting", title: "Troubleshooting", Section: Troubleshooting },
  { id: "help-about", title: "About this version", Section: AboutThisVersion },
] as const;

export function HelpPage() {
  // Home's "How it works" opens Help at Getting started (008).
  useFocusSection();
  return (
    <div className="px-10 py-8">
      <h1 tabIndex={-1} className="font-display text-3xl font-bold tracking-tight">
        Help
      </h1>
      <nav aria-label="Contents" className="mt-6">
        <ol className="grid max-w-3xl list-decimal gap-x-8 gap-y-1 pl-6 sm:grid-cols-2">
          {HELP_SECTIONS.map(({ id, title }) => (
            <li key={id}>
              <HelpLink to={id}>{title}</HelpLink>
            </li>
          ))}
        </ol>
      </nav>
      {HELP_SECTIONS.map(({ id, Section }) => (
        <Section key={id} />
      ))}
    </div>
  );
}

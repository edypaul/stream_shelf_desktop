// One Help section: an `h2` and an anchor (specs/007-release-hardening contracts/ui.md "Help").
import type { ReactNode } from "react";

export function HelpSection({
  id,
  title,
  children,
}: {
  id: string;
  title: string;
  children: ReactNode;
}) {
  return (
    <section id={id} aria-labelledby={`${id}-title`} className="mt-12 scroll-mt-6">
      {/* tabIndex -1: the contents list moves focus here. */}
      <h2 id={`${id}-title`} tabIndex={-1} className="text-xl font-semibold">
        {title}
      </h2>
      <div className="mt-3 max-w-3xl space-y-3 leading-relaxed text-text [&_li]:mt-1 [&_ol]:list-decimal [&_ol]:pl-6 [&_ul]:list-disc [&_ul]:pl-6">
        {children}
      </div>
    </section>
  );
}

/**
 * A link to a Help section. The app uses hash routes (`#/help`), so a plain `#anchor` would
 * change the page: this scrolls to the section and moves focus to its heading instead.
 */
export function HelpLink({ to, children }: { to: string; children: ReactNode }) {
  return (
    <a
      href={`#${to}`}
      // The app's in-text link style: accent red is for large text and icons only.
      className="text-text underline underline-offset-2 hover:text-accent"
      onClick={(e) => {
        e.preventDefault();
        const heading = document.getElementById(`${to}-title`);
        heading?.scrollIntoView?.({ block: "start" });
        heading?.focus();
      }}
    >
      {children}
    </a>
  );
}

/** A name in the app's interface: a button, page, setting or message. */
export function Ui({ children }: { children: ReactNode }) {
  return <strong className="font-semibold">{children}</strong>;
}

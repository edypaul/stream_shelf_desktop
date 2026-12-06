import { useId, type ComponentType, type ReactNode, type SVGProps } from "react";

type EmptyStateProps = {
  icon: ComponentType<SVGProps<SVGSVGElement>>;
  title: string;
  message: string;
  /** Actions under the message, such as a button or a link. */
  children?: ReactNode;
};

/** Explanatory placeholder for sections whose content arrives later (FR-005). */
export function EmptyState({ icon: Icon, title, message, children }: EmptyStateProps) {
  const titleId = useId();
  return (
    <section
      aria-labelledby={titleId}
      className="mx-auto mt-16 flex max-w-md flex-col items-center rounded-2xl border border-border bg-surface px-8 py-12 text-center"
    >
      <Icon aria-hidden="true" className="mb-4 h-12 w-12 text-muted" />
      <h2 id={titleId} className="text-xl font-semibold text-text">
        {title}
      </h2>
      <p className="mt-2 text-muted">{message}</p>
      {children && <div className="mt-6 flex flex-wrap justify-center gap-3">{children}</div>}
    </section>
  );
}

type PlaceholderPageProps = Omit<EmptyStateProps, "children"> & { heading: string };

/** A page consisting of a title and an empty state. */
export function PlaceholderPage({ heading, ...empty }: PlaceholderPageProps) {
  return (
    <div className="px-10 py-8">
      <h1 className="font-display text-3xl font-bold tracking-tight">{heading}</h1>
      <EmptyState {...empty} />
    </div>
  );
}

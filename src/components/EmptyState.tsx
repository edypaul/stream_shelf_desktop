import { useId, type ComponentType, type SVGProps } from "react";

type EmptyStateProps = {
  icon: ComponentType<SVGProps<SVGSVGElement>>;
  title: string;
  message: string;
};

/** Explanatory placeholder for sections whose content arrives later (FR-005). */
export function EmptyState({ icon: Icon, title, message }: EmptyStateProps) {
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
    </section>
  );
}

type PlaceholderPageProps = EmptyStateProps & { heading: string };

/** A page consisting of a title and an empty state. */
export function PlaceholderPage({ heading, ...empty }: PlaceholderPageProps) {
  return (
    <div className="px-10 py-8">
      <h1 className="font-display text-3xl font-bold tracking-tight">{heading}</h1>
      <EmptyState {...empty} />
    </div>
  );
}

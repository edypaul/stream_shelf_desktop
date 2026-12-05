// Countries, Languages and Genres (specs/004-discovery-experience contracts/ui.md "Browse pages"):
// every value among the listed channels with its number of working channels; choosing one opens
// Discover with only that filter (FR-018, FR-019).
import { useEffect, useState, type ComponentType, type SVGProps } from "react";
import { Link } from "react-router";
import { ChevronRight } from "lucide-react";
import { EmptyState } from "../../components/EmptyState";
import {
  errorMessage,
  listBrowseEntries,
  type BrowseEntry,
  type BrowseKind,
} from "../../lib/tauri";
import { useDiscoverStore } from "../../stores/discoverStore";

/** "120 working channels", "1 working channel", "No working channels". */
export function workingText(count: number): string {
  if (count === 0) return "No working channels";
  return `${count.toLocaleString()} working channel${count === 1 ? "" : "s"}`;
}

type BrowsePageProps = {
  kind: BrowseKind;
  heading: string;
  icon: ComponentType<SVGProps<SVGSVGElement>>;
};

export function BrowsePage({ kind, heading, icon }: BrowsePageProps) {
  const [entries, setEntries] = useState<BrowseEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const showOnly = useDiscoverStore((s) => s.showOnly);

  useEffect(() => {
    let alive = true;
    setError(null);
    listBrowseEntries(kind).then(
      (e) => alive && setEntries(e),
      (e: unknown) => alive && setError(errorMessage(e)),
    );
    return () => {
      alive = false;
    };
  }, [kind, attempt]);

  return (
    <div className="max-w-3xl px-10 py-8">
      <h1 className="font-display text-3xl font-bold tracking-tight">{heading}</h1>

      {error && (
        <div
          role="alert"
          className="mt-6 flex flex-wrap items-center gap-3 rounded-md border border-danger/50 bg-danger/10 px-4 py-3 text-danger"
        >
          <span>{error}</span>
          <button
            type="button"
            onClick={() => setAttempt((n) => n + 1)}
            className="rounded-md border border-border px-3 py-1.5 text-sm font-semibold text-text hover:bg-surface-2"
          >
            Try again
          </button>
        </div>
      )}

      {entries === null && !error && (
        <p className="mt-6 text-muted" aria-busy="true">
          Loading…
        </p>
      )}

      {entries?.length === 0 && (
        <>
          <EmptyState
            icon={icon}
            title="No channels yet"
            message="Channels come from the sources you add."
          />
          <p className="mt-4 text-center">
            <Link
              to="/settings"
              className="rounded-md border border-border px-3 py-1.5 text-sm font-semibold text-text hover:bg-surface-2"
            >
              Go to Settings → Sources
            </Link>
          </p>
        </>
      )}

      {entries && entries.length > 0 && (
        <ul
          aria-label={heading}
          className="mt-6 divide-y divide-border rounded-xl border border-border bg-surface"
        >
          {entries.map((e) => (
            <li key={e.value}>
              <Link
                to="/discover"
                aria-label={`${e.label} — ${workingText(e.count)}`}
                onClick={() => showOnly(kind, e.value)}
                className="flex items-center gap-3 px-4 py-3 hover:bg-surface-2 focus-visible:-outline-offset-2"
              >
                <span dir="auto" className="min-w-0 flex-1 truncate font-semibold text-text">
                  {e.label}
                </span>
                <span className={e.count === 0 ? "text-muted" : "text-text"}>
                  {workingText(e.count)}
                </span>
                <ChevronRight aria-hidden="true" className="h-4 w-4 text-muted" />
              </Link>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

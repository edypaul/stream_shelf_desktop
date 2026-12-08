// Home's status line (specs/008-home-screen contracts/ui.md "Status line"): channel and source
// counts and the last check, or the running check's progress, with Check now or Stop from the
// scan store (so the first-run notice still guards the first check).
import { Link } from "react-router";
import { Play, Square } from "lucide-react";
import type { LibrarySummary } from "../../lib/tauri";
import { absoluteTime, relativeTime } from "../../lib/time";
import { useDiscoverStore } from "../../stores/discoverStore";
import { useScanStore } from "../../stores/scanStore";

const button =
  "inline-flex items-center gap-1.5 rounded-md border border-border bg-surface-2 px-2.5 py-1 text-sm text-text motion-safe:transition-colors hover:bg-border disabled:cursor-not-allowed disabled:opacity-50";

const n = (v: number) => v.toLocaleString();
const plural = (v: number, one: string, many: string) => `${n(v)} ${v === 1 ? one : many}`;

export function HomeStatus({
  library,
  /** False when the hero already says that nothing worked (contracts/ui.md, D1). */
  showNothingWorked,
}: {
  library: LibrarySummary;
  showNothingWorked: boolean;
}) {
  const status = useScanStore((s) => s.status);
  const busy = useScanStore((s) => s.busy);
  const checkNow = useScanStore((s) => s.checkNow);
  const stop = useScanStore((s) => s.stop);
  const showSorted = useDiscoverStore((s) => s.showSorted);
  const running = status?.state === "running" || status?.state === "stopping";

  const counts = `${plural(library.channels, "channel", "channels")} from ${plural(
    library.enabledSources,
    "source",
    "sources",
  )}`;

  return (
    <section aria-label="Library status" className="mt-6 text-sm text-muted">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        {running && status ? (
          <>
            <span className="text-text">
              Checking channels — {n(status.checked)} of {n(status.due)}
            </span>
            <button
              type="button"
              className={button}
              disabled={busy || status.state === "stopping"}
              onClick={() => void stop()}
            >
              <Square aria-hidden="true" className="h-3.5 w-3.5" />
              {status.state === "stopping" ? "Stopping…" : "Stop"}
            </button>
          </>
        ) : (
          <>
            <span>
              {counts}
              <span aria-hidden="true"> · </span>
              {library.lastCheckedAt ? (
                <time dateTime={library.lastCheckedAt} title={absoluteTime(library.lastCheckedAt)}>
                  Last checked {relativeTime(library.lastCheckedAt)}
                </time>
              ) : (
                "Not checked yet"
              )}
            </span>
            <button
              type="button"
              className={button}
              disabled={busy}
              onClick={() => void checkNow()}
            >
              <Play aria-hidden="true" className="h-3.5 w-3.5" />
              Check now
            </button>
          </>
        )}
      </div>
      {showNothingWorked && library.checked > 0 && library.playable === 0 && (
        <p className="mt-2">
          No channel worked at the last check.{" "}
          <Link
            to="/discover"
            onClick={() => showSorted("name", "all")}
            className="text-text underline underline-offset-2 hover:text-accent"
          >
            Show all channels
          </Link>
        </p>
      )}
    </section>
  );
}

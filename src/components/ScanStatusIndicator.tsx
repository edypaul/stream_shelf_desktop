// Scan status indicator at the bottom of the sidebar, on every screen
// (specs/003-stream-validation-scan/contracts/ui.md "Scan status indicator").
import { useEffect } from "react";
import { Loader2, Play, Square } from "lucide-react";
import { NOTHING_DUE, useScanStore } from "../stores/scanStore";
import type { ScanStatus, ScanSummary } from "../lib/tauri";
import { absoluteTime, relativeTime } from "../lib/time";

const button =
  "inline-flex items-center gap-1.5 rounded-md border border-border bg-surface-2 px-2.5 py-1 text-sm text-text motion-safe:transition-colors hover:bg-border disabled:cursor-not-allowed disabled:opacity-50";

const OUTCOME: Record<ScanSummary["outcome"], string> = {
  running: "Running",
  finished: "Finished",
  stopped: "Stopped",
  offline: "No internet connection",
  failed: "Could not finish",
};

const n = (v: number) => v.toLocaleString();

/** "1,820 working · 90 unstable · 190 not working", or "Nothing was due". */
export function scanCountsText(s: ScanSummary): string {
  if (s.checked === 0) return "No channels needed checking";
  return `${n(s.healthy)} working · ${n(s.degraded)} unstable · ${n(s.unavailable)} not working`;
}

function Progress({ status }: { status: ScanStatus }) {
  const total = Math.max(status.due, 1);
  const done = Math.min(status.checked, total);
  return (
    <>
      <p className="text-text">
        Checking channels — {n(status.checked)} of {n(status.due)}
      </p>
      <div
        role="progressbar"
        aria-label="Checking channels"
        aria-valuemin={0}
        aria-valuemax={status.due}
        aria-valuenow={status.checked}
        aria-valuetext={`${n(status.checked)} of ${n(status.due)}`}
        className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-surface-2 forced-colors:border forced-colors:border-[CanvasText]"
      >
        <div
          className="h-full rounded-full bg-accent motion-safe:transition-[width] forced-colors:bg-[Highlight]"
          style={{ width: `${(done / total) * 100}%` }}
        />
      </div>
    </>
  );
}

export function ScanStatusIndicator() {
  const status = useScanStore((s) => s.status);
  const announcement = useScanStore((s) => s.announcement);
  const busy = useScanStore((s) => s.busy);
  const init = useScanStore((s) => s.init);
  const checkNow = useScanStore((s) => s.checkNow);
  const stop = useScanStore((s) => s.stop);

  useEffect(() => {
    void init();
  }, [init]);

  const state = status?.state ?? "idle";
  const last = status?.lastScan ?? null;

  let body;
  if (state === "running" || state === "stopping") {
    body = (
      <>
        {state === "stopping" ? (
          <p className="flex items-center gap-2 text-text">
            <Loader2 aria-hidden="true" className="h-4 w-4 motion-safe:animate-spin" />
            Stopping…
          </p>
        ) : status?.phase === "refreshing_catalogs" ? (
          <p className="flex items-center gap-2 text-text">
            <Loader2 aria-hidden="true" className="h-4 w-4 motion-safe:animate-spin" />
            Updating catalogs…
          </p>
        ) : status && status.phase === "checking" ? (
          <Progress status={status} />
        ) : (
          <p className="text-text">Starting checks…</p>
        )}
        <button
          type="button"
          className={`${button} mt-2`}
          aria-label="Stop checking channels"
          disabled={state === "stopping" || busy}
          onClick={() => void stop()}
        >
          <Square aria-hidden="true" className="h-3.5 w-3.5" />
          Stop
        </button>
      </>
    );
  } else {
    const notice = status?.notice ?? null;
    body = (
      <>
        {notice ? (
          <p className="text-text">{notice}</p>
        ) : last?.endedAt ? (
          <p className="text-text">
            <time dateTime={last.endedAt} title={absoluteTime(last.endedAt)}>
              Last checked {relativeTime(last.endedAt)}
            </time>
          </p>
        ) : (
          <p className="text-muted">Not checked yet</p>
        )}
        {last && !notice && (
          <p className="mt-0.5 text-xs text-muted">
            {OUTCOME[last.outcome]} · {scanCountsText(last)}
          </p>
        )}
        <div className="mt-2 flex flex-wrap gap-2">
          {notice === NOTHING_DUE ? (
            <button
              type="button"
              className={button}
              disabled={busy}
              onClick={() => void checkNow(true)}
            >
              <Play aria-hidden="true" className="h-3.5 w-3.5" />
              Check all anyway
            </button>
          ) : (
            <button
              type="button"
              className={button}
              disabled={busy}
              onClick={() => void checkNow(false)}
            >
              <Play aria-hidden="true" className="h-3.5 w-3.5" />
              Check now
            </button>
          )}
        </div>
      </>
    );
  }

  return (
    <section aria-label="Channel checks" className="border-t border-border px-5 py-4 text-sm">
      {/* Start, end and notices only; never per-second progress. */}
      <p role="status" aria-live="polite" className="sr-only">
        {announcement}
      </p>
      {body}
    </section>
  );
}

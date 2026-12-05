// Settings → Scanning, playback & privacy: Check now / Stop and the last scan summary
// (specs/003-stream-validation-scan/contracts/ui.md). Shares the indicator's store; the
// indicator owns the scan announcements, so this has no live region of its own.
import { useEffect } from "react";
import { Play, Square } from "lucide-react";
import { scanCountsText } from "../../components/ScanStatusIndicator";
import { absoluteTime, relativeTime } from "../../lib/time";
import { NOTHING_DUE, useScanStore } from "../../stores/scanStore";
import { buttonPrimary, buttonSecondary } from "./sources/styles";

export function ScanControls() {
  const status = useScanStore((s) => s.status);
  const busy = useScanStore((s) => s.busy);
  const error = useScanStore((s) => s.error);
  const init = useScanStore((s) => s.init);
  const checkNow = useScanStore((s) => s.checkNow);
  const stop = useScanStore((s) => s.stop);

  useEffect(() => {
    void init();
  }, [init]);

  const state = status?.state ?? "idle";
  const running = state !== "idle";
  const last = status?.lastScan ?? null;
  const notice = !running ? (status?.notice ?? null) : null;

  let line: string;
  if (state === "stopping") line = "Stopping…";
  else if (running && status?.phase === "refreshing_catalogs") line = "Updating catalogs…";
  else if (running && status?.phase === "checking") {
    line = `Checking channels — ${status.checked.toLocaleString()} of ${status.due.toLocaleString()}`;
  } else if (running) line = "Starting checks…";
  else line = notice ?? "";

  return (
    <div className="py-5">
      <div className="flex flex-wrap items-center gap-3">
        {running ? (
          <button
            type="button"
            className={buttonSecondary}
            aria-label="Stop checking channels"
            disabled={busy || state === "stopping"}
            onClick={() => void stop()}
          >
            <Square aria-hidden="true" className="h-4 w-4" />
            Stop
          </button>
        ) : (
          <button
            type="button"
            className={buttonPrimary}
            disabled={busy}
            onClick={() => void checkNow(false)}
          >
            <Play aria-hidden="true" className="h-4 w-4" />
            Check now
          </button>
        )}
        {notice === NOTHING_DUE && (
          <button
            type="button"
            className={buttonSecondary}
            disabled={busy}
            onClick={() => void checkNow(true)}
          >
            Check all anyway
          </button>
        )}
        {line && <span className="text-sm text-text">{line}</span>}
      </div>
      {error && (
        <p role="alert" className="mt-2 text-sm text-danger">
          {error}
        </p>
      )}
      <p className="mt-2 text-sm text-muted">
        {last?.endedAt ? (
          <>
            Last check:{" "}
            <time dateTime={last.endedAt} title={absoluteTime(last.endedAt)}>
              {relativeTime(last.endedAt)}
            </time>{" "}
            · {scanCountsText(last)}
            {last.catalogsRefreshed + last.catalogsFailed > 0 &&
              ` · ${last.catalogsRefreshed} catalog${last.catalogsRefreshed === 1 ? "" : "s"} updated` +
                (last.catalogsFailed > 0 ? `, ${last.catalogsFailed} failed` : "")}
          </>
        ) : (
          "Channels have not been checked yet."
        )}
      </p>
    </div>
  );
}

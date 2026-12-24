import { useId, useState, type KeyboardEvent } from "react";
import { Link } from "react-router";
import * as AlertDialog from "@radix-ui/react-alert-dialog";
import * as Switch from "@radix-ui/react-switch";
import {
  CircleAlert,
  ExternalLink,
  FileUp,
  List,
  Pencil,
  RefreshCw,
  Trash2,
  Tv,
} from "lucide-react";
import { showToast } from "../../../components/toastStore";
import { healthTotalsText, refreshErrorText } from "../../../lib/health";
import { errorMessage, openSourceTerms, type SourceSummary } from "../../../lib/tauri";
import { absoluteTime, relativeTime } from "../../../lib/time";
import { NEW_GUIDE, useGuidesStore } from "../../../stores/guidesStore";
import { useSourcesStore } from "../../../stores/sourcesStore";
import { ImportReportView } from "./ImportReportView";
import { MAX_SOURCE_NAME, sourceNameError } from "./skipReasonText";
import { buttonDanger, buttonPrimary, buttonSecondary, buttonSmall } from "./styles";

function When({ iso, prefix }: { iso: string; prefix: string }) {
  return (
    <time dateTime={iso} title={absoluteTime(iso)}>
      {prefix} {relativeTime(iso)}
    </time>
  );
}

function RenameField({ source, onDone }: { source: SourceSummary; onDone: () => void }) {
  const rename = useSourcesStore((s) => s.rename);
  const [value, setValue] = useState(source.displayName);
  const [error, setError] = useState<string | null>(null);
  const inputId = useId();
  const errorId = useId();

  async function save() {
    const problem = sourceNameError(value);
    if (problem) {
      setError(problem);
      return;
    }
    const failure = await rename(source.id, value.trim());
    if (failure) setError(failure);
    else onDone();
  }

  function onKeyDown(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "Enter") {
      e.preventDefault();
      void save();
    } else if (e.key === "Escape") {
      e.preventDefault();
      onDone();
    }
  }

  return (
    <div>
      <label htmlFor={inputId} className="sr-only">
        Source name
      </label>
      <input
        id={inputId}
        type="text"
        value={value}
        // Allow one extra character so an over-long name shows the message instead of
        // being silently cut off.
        maxLength={MAX_SOURCE_NAME + 1}
        aria-invalid={error ? true : undefined}
        aria-describedby={error ? errorId : undefined}
        onChange={(e) => {
          setValue(e.target.value);
          setError(null);
        }}
        onKeyDown={onKeyDown}
        // eslint-disable-next-line jsx-a11y/no-autofocus -- focus follows the Rename action
        autoFocus
        className="w-full max-w-sm rounded-md border border-border bg-bg px-2 py-1 text-base font-semibold text-text"
      />
      <p className="mt-1 text-xs text-muted">Enter to save, Escape to cancel.</p>
      {error && (
        <p id={errorId} className="mt-1 text-sm text-danger">
          {error}
        </p>
      )}
    </div>
  );
}

/** One source in Settings → Sources (contracts/ui.md → "Source row"). */
/** The guide address the playlist names (009 contracts/ui.md "Settings → Sources"): offered,
 * never fetched until the user confirms. */
function GuideOffer({ sourceId, display }: { sourceId: string; display: string }) {
  const reading = useGuidesStore((s) => s.reading);
  const addFromSource = useGuidesStore((s) => s.addFromSource);
  const importing = useSourcesStore((s) => s.importing);

  async function add() {
    await addFromSource(sourceId);
    // The offer goes away once the guide exists.
    await useSourcesStore.getState().load();
  }

  return (
    <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
      <p className="text-text">
        This playlist names a TV guide: <span className="break-all">{display}</span>
      </p>
      <AlertDialog.Root>
        <AlertDialog.Trigger className={buttonSmall} disabled={reading !== null || importing}>
          <Tv aria-hidden="true" className="h-4 w-4" />
          {reading === NEW_GUIDE ? "Reading…" : "Add this guide"}
        </AlertDialog.Trigger>
        <AlertDialog.Portal>
          <AlertDialog.Overlay className="fixed inset-0 bg-black/70" />
          <AlertDialog.Content className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto w-[28rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 shadow-2xl">
            <AlertDialog.Title className="break-words text-lg font-semibold">
              Add the TV guide from {display}?
            </AlertDialog.Title>
            <AlertDialog.Description className="mt-2 text-muted">
              StreamShelf will download it now.
            </AlertDialog.Description>
            <div className="mt-6 flex justify-end gap-3">
              <AlertDialog.Cancel className={buttonSecondary}>Cancel</AlertDialog.Cancel>
              <AlertDialog.Action className={buttonPrimary} onClick={() => void add()}>
                Add
              </AlertDialog.Action>
            </div>
          </AlertDialog.Content>
        </AlertDialog.Portal>
      </AlertDialog.Root>
    </div>
  );
}

export function SourceRow({ source }: { source: SourceSummary }) {
  const importing = useSourcesStore((s) => s.importing);
  const updatingThis = useSourcesStore((s) => s.importingSourceId === source.id);
  const update = useSourcesStore((s) => s.update);
  const refresh = useSourcesStore((s) => s.refresh);
  const noChanges = useSourcesStore((s) => s.unchanged.has(source.id));
  const setEnabled = useSourcesStore((s) => s.setEnabled);
  const remove = useSourcesStore((s) => s.remove);
  const [renaming, setRenaming] = useState(false);
  const nameId = useId();
  const switchLabelId = useId();

  const report = source.lastReport;
  const skipped = report?.skipped.reduce((sum, s) => sum + s.count, 0) ?? 0;
  const channels = `${source.channelCount.toLocaleString()} channel${source.channelCount === 1 ? "" : "s"}`;
  const web = source.kind === "web";
  const totals = source.healthTotals ? healthTotalsText(source.healthTotals) : "";
  const failure = web ? source.lastRefreshError : null;

  return (
    <li className="rounded-xl border border-border bg-surface p-5" aria-labelledby={nameId}>
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0 flex-1">
          {renaming ? (
            <RenameField source={source} onDone={() => setRenaming(false)} />
          ) : (
            <div className="flex items-center gap-2">
              <h3 id={nameId} className="truncate text-base font-semibold">
                {source.displayName}
              </h3>
              <button
                type="button"
                className="rounded p-1 text-muted hover:bg-surface-2 hover:text-text"
                aria-label={`Rename ${source.displayName}`}
                onClick={() => setRenaming(true)}
              >
                <Pencil aria-hidden="true" className="h-4 w-4" />
              </button>
            </div>
          )}
          {/* 007 research.md R16: the provider's credit, or "Added by you". */}
          <p className="mt-1 text-sm text-muted">{source.attribution ?? "Added by you"}</p>
          <p className="mt-1 text-sm text-muted">
            <span className="rounded border border-border px-1.5 py-0.5 text-xs text-text">
              {web ? "Web" : "File"}
            </span>{" "}
            <span className="break-all">{web ? source.catalogDisplay : source.fileName}</span>
            {" · "}
            {channels}
            {web
              ? source.lastRefreshAt && (
                  <>
                    {" · "}
                    {noChanges && "No changes · "}
                    <When iso={source.lastRefreshAt} prefix="Refreshed" />
                  </>
                )
              : source.lastImportedAt && (
                  <>
                    {" · "}
                    <When iso={source.lastImportedAt} prefix="Imported" />
                  </>
                )}
          </p>
          {totals && <p className="mt-1 text-sm text-text">{totals}</p>}
          {failure && (
            <p className="mt-1 flex items-center gap-1.5 text-sm text-danger">
              <CircleAlert aria-hidden="true" className="h-4 w-4 shrink-0" />
              <span>
                Last refresh failed: {refreshErrorText(failure.reason)} (
                <time dateTime={failure.at} title={absoluteTime(failure.at)}>
                  {relativeTime(failure.at)}
                </time>
                )
              </span>
            </p>
          )}
          {report && (
            <p className="mt-1 text-sm text-muted">
              {report.added.toLocaleString()} added
              {report.updated > 0 && ` · ${report.updated.toLocaleString()} updated`}
              {report.removed > 0 && ` · ${report.removed.toLocaleString()} removed`}
              {` · ${skipped.toLocaleString()} skipped`}
            </p>
          )}
          {!source.enabled && (
            <p className="mt-1 text-sm font-medium text-text">Off: channels kept</p>
          )}
          {source.guideOffer && (
            <GuideOffer sourceId={source.id} display={source.guideOffer.display} />
          )}
        </div>

        <div className="flex items-center gap-2">
          <span id={switchLabelId} className="text-sm text-muted">
            Use this source
          </span>
          <Switch.Root
            checked={source.enabled}
            onCheckedChange={(on) => void setEnabled(source.id, on)}
            aria-labelledby={`${switchLabelId} ${nameId}`}
            className="relative h-6 w-11 rounded-full border border-border bg-surface-2 data-[state=checked]:bg-accent-button motion-safe:transition-colors"
          >
            <Switch.Thumb className="block h-5 w-5 translate-x-0.5 rounded-full bg-text motion-safe:transition-transform data-[state=checked]:translate-x-5" />
          </Switch.Root>
        </div>
      </div>

      <div className="mt-4 flex flex-wrap gap-2">
        {source.enabled ? (
          <Link to={`/settings/sources/${source.id}`} className={buttonSmall}>
            <List aria-hidden="true" className="h-4 w-4" />
            View channels
          </Link>
        ) : (
          <button type="button" className={buttonSmall} disabled>
            <List aria-hidden="true" className="h-4 w-4" />
            View channels
          </button>
        )}
        {web ? (
          <button
            type="button"
            className={buttonSmall}
            disabled={importing}
            onClick={() => void refresh(source.id)}
          >
            <RefreshCw
              aria-hidden="true"
              className={`h-4 w-4 ${updatingThis ? "motion-safe:animate-spin" : ""}`}
            />
            {updatingThis ? "Refreshing…" : "Refresh now"}
          </button>
        ) : (
          <button
            type="button"
            className={buttonSmall}
            disabled={importing}
            onClick={() => void update(source.id)}
          >
            <FileUp aria-hidden="true" className="h-4 w-4" />
            {updatingThis ? "Updating…" : "Update from file…"}
          </button>
        )}

        {source.hasTerms && (
          <button
            type="button"
            className={buttonSmall}
            aria-label={`Terms for ${source.displayName} (${source.termsHost ?? ""})`}
            onClick={() => {
              openSourceTerms(source.id).catch((e: unknown) =>
                showToast({ message: errorMessage(e), tone: "error" }),
              );
            }}
          >
            <ExternalLink aria-hidden="true" className="h-4 w-4" />
            Terms
          </button>
        )}

        <AlertDialog.Root>
          <AlertDialog.Trigger className={buttonSmall} disabled={importing}>
            <Trash2 aria-hidden="true" className="h-4 w-4" />
            Remove
          </AlertDialog.Trigger>
          <AlertDialog.Portal>
            <AlertDialog.Overlay className="fixed inset-0 bg-black/70" />
            <AlertDialog.Content className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto w-[28rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 shadow-2xl">
              <AlertDialog.Title className="text-lg font-semibold">
                Remove {source.displayName}?
              </AlertDialog.Title>
              <AlertDialog.Description className="mt-2 text-muted">
                Its {channels} will be deleted from StreamShelf. Playlist entries that refer to them
                stay, marked Not in your sources.
              </AlertDialog.Description>
              <div className="mt-6 flex justify-end gap-3">
                {/* Radix focuses Cancel first in an AlertDialog. */}
                <AlertDialog.Cancel className={buttonSecondary}>Cancel</AlertDialog.Cancel>
                <AlertDialog.Action className={buttonDanger} onClick={() => void remove(source.id)}>
                  Remove
                </AlertDialog.Action>
              </div>
            </AlertDialog.Content>
          </AlertDialog.Portal>
        </AlertDialog.Root>
      </div>

      {report && (
        <details className="mt-4">
          <summary className="cursor-pointer text-sm text-muted hover:text-text">
            Last import details
          </summary>
          <div className="mt-3">
            <ImportReportView report={report} />
          </div>
        </details>
      )}
    </li>
  );
}

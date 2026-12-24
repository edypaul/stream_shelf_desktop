// One guide in Settings → TV guide (specs/009-tv-guide contracts/ui.md).
import { useId, useState, type KeyboardEvent } from "react";
import * as AlertDialog from "@radix-ui/react-alert-dialog";
import * as Switch from "@radix-ui/react-switch";
import { CircleAlert, FileUp, Pencil, RefreshCw, Trash2 } from "lucide-react";
import type { GuideError, GuideSummary } from "../../../lib/tauri";
import { absoluteTime, relativeTime } from "../../../lib/time";
import { useGuidesStore } from "../../../stores/guidesStore";
import { buttonDanger, buttonSecondary, buttonSmall } from "../sources/styles";
import { GuideReportView } from "./GuideReportView";

/** Short reasons for "Last refresh failed: …". */
const ERROR_TEXT: Record<GuideError, string> = {
  too_large: "larger than 100 MB",
  too_large_unpacked: "larger than 500 MB when unpacked",
  too_many_channels: "more than 20,000 channels",
  too_many_programmes: "more than 1,000,000 programmes",
  not_xmltv: "not an XMLTV guide",
  unsafe_xml: "uses XML features StreamShelf doesn't accept",
  unsupported_encoding: "not UTF-8 text",
  damaged: "damaged or incomplete",
  blocked_address: "local network address",
  download_failed: "download failed",
  already_added: "already added",
};

const n = (v: number) => v.toLocaleString();

function RenameField({ guide, onDone }: { guide: GuideSummary; onDone: () => void }) {
  const rename = useGuidesStore((s) => s.rename);
  const [value, setValue] = useState(guide.name);
  const [error, setError] = useState<string | null>(null);
  const inputId = useId();
  const errorId = useId();

  async function save() {
    const failure = await rename(guide.id, value);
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
        Guide name
      </label>
      <input
        id={inputId}
        type="text"
        value={value}
        maxLength={81}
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

export function GuideRow({ guide }: { guide: GuideSummary }) {
  const reading = useGuidesStore((s) => s.reading);
  const refresh = useGuidesStore((s) => s.refresh);
  const update = useGuidesStore((s) => s.update);
  const setEnabled = useGuidesStore((s) => s.setEnabled);
  const remove = useGuidesStore((s) => s.remove);
  const [renaming, setRenaming] = useState(false);
  const nameId = useId();
  const switchLabelId = useId();
  const web = guide.kind === "web";
  const readingThis = reading === guide.id;
  const report = guide.lastReport;

  return (
    <li className="rounded-xl border border-border bg-surface p-5" aria-labelledby={nameId}>
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0 flex-1">
          {renaming ? (
            <RenameField guide={guide} onDone={() => setRenaming(false)} />
          ) : (
            <div className="flex items-center gap-2">
              <h3 id={nameId} dir="auto" className="truncate text-base font-semibold">
                {guide.name}
              </h3>
              <button
                type="button"
                className="rounded p-1 text-muted hover:bg-surface-2 hover:text-text"
                aria-label={`Rename ${guide.name}`}
                onClick={() => setRenaming(true)}
              >
                <Pencil aria-hidden="true" className="h-4 w-4" />
              </button>
            </div>
          )}
          <p className="mt-1 text-sm text-muted">{guide.attribution ?? "Added by you"}</p>
          <p className="mt-1 text-sm text-muted">
            <span className="rounded border border-border px-1.5 py-0.5 text-xs text-text">
              {web ? "Web" : "File"}
            </span>{" "}
            <span className="break-all">{guide.display}</span>
            {guide.lastReadAt && (
              <>
                {" · "}
                <time dateTime={guide.lastReadAt} title={absoluteTime(guide.lastReadAt)}>
                  Read {relativeTime(guide.lastReadAt)}
                </time>
              </>
            )}
          </p>
          {report && (
            <p className="mt-1 text-sm text-text">
              {n(report.guideChannels)} guide channels · {n(report.programmesKept)} programmes ·{" "}
              {n(report.matchedChannels)} of your channels matched when read
            </p>
          )}
          {guide.lastError && (
            <p className="mt-1 flex items-center gap-1.5 text-sm text-danger">
              <CircleAlert aria-hidden="true" className="h-4 w-4 shrink-0" />
              <span>
                Last refresh failed: {ERROR_TEXT[guide.lastError.reason]} (
                <time dateTime={guide.lastError.at} title={absoluteTime(guide.lastError.at)}>
                  {relativeTime(guide.lastError.at)}
                </time>
                )
              </span>
            </p>
          )}
          {!guide.enabled && (
            <p className="mt-1 text-sm font-medium text-text">Off: programmes kept</p>
          )}
        </div>
        <div className="flex items-center gap-2">
          <span id={switchLabelId} className="text-sm text-muted">
            Use this guide
          </span>
          <Switch.Root
            checked={guide.enabled}
            onCheckedChange={(on) => void setEnabled(guide.id, on)}
            aria-labelledby={`${switchLabelId} ${nameId}`}
            className="relative h-6 w-11 rounded-full border border-border bg-surface-2 data-[state=checked]:bg-accent-button motion-safe:transition-colors"
          >
            <Switch.Thumb className="block h-5 w-5 translate-x-0.5 rounded-full bg-text motion-safe:transition-transform data-[state=checked]:translate-x-5" />
          </Switch.Root>
        </div>
      </div>

      <div className="mt-4 flex flex-wrap gap-2">
        {web ? (
          <button
            type="button"
            className={buttonSmall}
            disabled={reading !== null}
            onClick={() => void refresh(guide.id)}
          >
            <RefreshCw
              aria-hidden="true"
              className={`h-4 w-4 ${readingThis ? "motion-safe:animate-spin" : ""}`}
            />
            {readingThis ? "Reading…" : "Refresh now"}
          </button>
        ) : (
          <button
            type="button"
            className={buttonSmall}
            disabled={reading !== null}
            onClick={() => void update(guide.id)}
          >
            <FileUp aria-hidden="true" className="h-4 w-4" />
            {readingThis ? "Reading…" : "Update from file…"}
          </button>
        )}
        <AlertDialog.Root>
          <AlertDialog.Trigger className={buttonSmall} disabled={reading !== null}>
            <Trash2 aria-hidden="true" className="h-4 w-4" />
            Remove
          </AlertDialog.Trigger>
          <AlertDialog.Portal>
            <AlertDialog.Overlay className="fixed inset-0 bg-black/70" />
            <AlertDialog.Content className="fixed left-1/2 top-1/2 max-h-[90vh] w-[28rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-xl border border-border bg-surface p-6 shadow-2xl">
              <AlertDialog.Title className="text-lg font-semibold">
                Remove {guide.name}?
              </AlertDialog.Title>
              <AlertDialog.Description className="mt-2 text-muted">
                Its programmes will be deleted. Channels are not affected.
              </AlertDialog.Description>
              <div className="mt-6 flex justify-end gap-3">
                <AlertDialog.Cancel className={buttonSecondary}>Cancel</AlertDialog.Cancel>
                <AlertDialog.Action className={buttonDanger} onClick={() => void remove(guide.id)}>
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
            Last read details
          </summary>
          <div className="mt-3">
            <GuideReportView report={report} />
          </div>
        </details>
      )}
    </li>
  );
}

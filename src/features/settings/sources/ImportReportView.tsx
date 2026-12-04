import { useId } from "react";
import type { ImportReport } from "../../../lib/tauri";
import { SKIP_REASON_TEXT } from "./skipReasonText";

/** Counts and skipped entries for one import (contracts/ui.md → "Import report"). */
export function ImportReportView({ report }: { report: ImportReport }) {
  const listId = useId();
  const skippedTotal = report.skipped.reduce((sum, s) => sum + s.count, 0);
  const notListed = skippedTotal - report.skippedEntries.length;
  const counts: [string, number][] = [
    ["Added", report.added],
    ["Updated", report.updated],
    ["Unchanged", report.unchanged],
    ["Removed", report.removed],
    ["Duplicates combined", report.duplicatesCombined],
    ["Skipped", skippedTotal],
  ];
  if (report.replacedCharacters > 0) {
    counts.push(["Invalid characters replaced", report.replacedCharacters]);
  }

  return (
    <div className="text-sm">
      <dl className="grid grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-3">
        {counts.map(([label, value]) => (
          <div key={label} className="rounded-md border border-border bg-bg px-3 py-2">
            <dt className="text-muted">{label}</dt>
            <dd className="m-0 text-lg font-semibold text-text">{value.toLocaleString()}</dd>
          </div>
        ))}
      </dl>

      {report.skipped.length > 0 && (
        <ul className="mt-3 space-y-0.5 text-muted">
          {report.skipped.map((s) => (
            <li key={s.reason}>
              {SKIP_REASON_TEXT[s.reason]}: {s.count.toLocaleString()}
            </li>
          ))}
        </ul>
      )}

      {report.skippedEntries.length > 0 && (
        <>
          <h4 id={listId} className="mt-4 font-semibold text-text">
            Skipped entries
          </h4>
          <div
            role="region"
            aria-labelledby={listId}
            // Focusable so keyboard users can scroll a long list.
            // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
            tabIndex={0}
            className="mt-1 max-h-48 overflow-y-auto rounded-md border border-border bg-bg px-3 py-2"
          >
            <ul className="space-y-0.5">
              {report.skippedEntries.map((e) => (
                <li key={`${e.line}-${e.reason}`}>
                  Line {e.line}: {SKIP_REASON_TEXT[e.reason]}
                </li>
              ))}
            </ul>
            {report.skippedEntriesTruncated && notListed > 0 && (
              <p className="mt-1 text-muted">…and {notListed.toLocaleString()} more</p>
            )}
          </div>
        </>
      )}
    </div>
  );
}

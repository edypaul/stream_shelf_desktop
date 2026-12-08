import { useState } from "react";
import { showToast } from "../../components/toastStore";
import {
  errorMessage,
  openLogFolder,
  saveDiagnosticsReport,
  type AppStatus,
} from "../../lib/tauri";
import { buttonSecondary } from "./sources/styles";

/** Shown after a report is saved (007 contracts/ui.md). */
export const DIAGNOSTICS_SAVED =
  "Diagnostics report saved. It has no names or addresses; read it before you send it.";

/** About & diagnostics (spec FR-024; 007 FR-013–FR-015). */
export function AboutDiagnostics({ status }: { status: AppStatus }) {
  const [saving, setSaving] = useState(false);
  const ready = status.dataStore.state === "ready";
  const rows: [string, string][] = [
    ["App version", status.appVersion],
    ["Data store", ready ? "Ready" : "Error"],
    [
      "Schema version",
      `${status.schemaVersion ?? "Unknown"} (supports up to ${status.supportedSchemaVersion})`,
    ],
    ["Data folder", status.dataDir],
  ];

  const save = async () => {
    setSaving(true);
    try {
      const outcome = await saveDiagnosticsReport();
      if (outcome.status === "saved") showToast({ message: DIAGNOSTICS_SAVED });
    } catch (e: unknown) {
      showToast({ message: errorMessage(e), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const openLogs = async () => {
    try {
      await openLogFolder();
    } catch (e: unknown) {
      showToast({ message: errorMessage(e), tone: "error" });
    }
  };

  return (
    <section aria-labelledby="about-diagnostics" className="mt-12">
      <h2 id="about-diagnostics" className="text-xl font-semibold">
        About &amp; diagnostics
      </h2>
      <dl className="mt-4 grid grid-cols-[12rem_1fr] gap-x-6 gap-y-3 rounded-xl border border-border bg-surface p-6 text-sm">
        {rows.map(([term, value]) => (
          <div key={term} className="contents">
            <dt className="text-muted">{term}</dt>
            <dd className="m-0 break-all font-medium text-text">{value}</dd>
          </div>
        ))}
      </dl>
      <div className="mt-4 flex flex-wrap gap-3">
        <button
          type="button"
          className={buttonSecondary}
          disabled={saving}
          onClick={() => void save()}
        >
          Save diagnostics report…
        </button>
        <button type="button" className={buttonSecondary} onClick={() => void openLogs()}>
          Open log folder
        </button>
      </div>
    </section>
  );
}

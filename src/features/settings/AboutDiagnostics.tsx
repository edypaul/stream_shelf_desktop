import type { AppStatus } from "../../lib/tauri";

/** About & diagnostics (spec FR-024). */
export function AboutDiagnostics({ status }: { status: AppStatus }) {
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
    </section>
  );
}

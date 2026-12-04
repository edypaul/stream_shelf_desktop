import { useEffect } from "react";
import { useSourcesStore } from "../../../stores/sourcesStore";
import { AddCatalogDialog } from "./AddCatalogDialog";
import { AddSourceDialog } from "./AddSourceDialog";
import { ImportReportView } from "./ImportReportView";
import { SourceRow } from "./SourceRow";

/** Settings → Sources (spec US1/US3; contracts/ui.md → "Sources section"). */
export function SourcesSection() {
  const { sources, loadError, lastOutcome, error, announcement, load } = useSourcesStore();

  useEffect(() => {
    if (!sources) void load();
  }, [sources, load]);

  const lastSource = lastOutcome && sources?.find((s) => s.id === lastOutcome.sourceId);

  return (
    <section aria-labelledby="settings-sources" className="mt-12">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h2 id="settings-sources" className="text-xl font-semibold">
          Sources
        </h2>
        <div className="flex flex-wrap gap-2">
          <AddSourceDialog />
          <AddCatalogDialog />
        </div>
      </div>
      <p className="mt-2 text-muted">
        Add M3U playlists of free, legally available channels, from a file or a web address.
        Channels are checked in the background; nothing is played yet.
      </p>

      {/* Import results and errors for screen readers (FR-031). */}
      <p role="status" aria-live="polite" className="sr-only">
        {announcement}
      </p>

      {(error ?? loadError) && (
        <p
          role="alert"
          className="mt-4 rounded-md border border-danger/50 bg-danger/10 px-4 py-3 text-danger"
        >
          {error ?? loadError}
        </p>
      )}

      {lastOutcome && lastSource && (
        <div className="mt-4 rounded-xl border border-border bg-surface p-5">
          <h3 className="mb-3 font-semibold">Last import: {lastSource.displayName}</h3>
          <ImportReportView report={lastOutcome.report} />
        </div>
      )}

      {sources && sources.length === 0 && (
        <p className="mt-6 rounded-xl border border-dashed border-border px-6 py-8 text-center text-muted">
          No sources yet. Add a playlist file or a catalog address to get started.
        </p>
      )}

      {sources && sources.length > 0 && (
        <ul aria-label="Sources" className="mt-6 space-y-3">
          {sources.map((source) => (
            <SourceRow key={source.id} source={source} />
          ))}
        </ul>
      )}
    </section>
  );
}

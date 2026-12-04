import { Info } from "lucide-react";

/** "Channel health changed — Update results" (contracts/ui.md "Discover", FR-021). */
export function UpdateNotice({ onUpdate }: { onUpdate: () => void }) {
  return (
    <div className="mt-3 flex flex-wrap items-center gap-3 rounded-lg border border-border bg-surface px-4 py-2 text-sm">
      <p role="status" className="inline-flex items-center gap-2 text-text">
        <Info aria-hidden="true" className="h-4 w-4 text-muted" />
        Channel health changed
      </p>
      <button
        type="button"
        onClick={onUpdate}
        className="rounded-md border border-border px-3 py-1 font-semibold text-text hover:bg-surface-2"
      >
        Update results
      </button>
    </div>
  );
}

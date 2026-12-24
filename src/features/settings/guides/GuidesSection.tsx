// Settings → TV guide (specs/009-tv-guide contracts/ui.md): guides the user adds from a file
// or a web address. StreamShelf comes with none (constitution Principle I).
import { useEffect } from "react";
import { FileUp } from "lucide-react";
import { NEW_GUIDE, useGuidesStore } from "../../../stores/guidesStore";
import { buttonSecondary } from "../sources/styles";
import { AddGuideDialog } from "./AddGuideDialog";
import { GuideRow } from "./GuideRow";

export function GuidesSection() {
  const guides = useGuidesStore((s) => s.guides);
  const loadError = useGuidesStore((s) => s.loadError);
  const error = useGuidesStore((s) => s.error);
  const reading = useGuidesStore((s) => s.reading);
  const announcement = useGuidesStore((s) => s.announcement);
  const load = useGuidesStore((s) => s.load);
  const addFile = useGuidesStore((s) => s.addFile);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <section aria-labelledby="settings-guides" className="mt-12">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <h2 id="settings-guides" className="text-xl font-semibold">
          TV guide
        </h2>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            className={buttonSecondary}
            disabled={reading !== null}
            onClick={() => void addFile()}
          >
            <FileUp aria-hidden="true" className="h-4 w-4" />
            {reading === NEW_GUIDE ? "Reading…" : "Add guide file…"}
          </button>
          <AddGuideDialog />
        </div>
      </div>
      <p className="mt-2 text-muted">
        Add an XMLTV guide from a file or a web address to see what&apos;s on now and next.
        StreamShelf comes with no guides.
      </p>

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

      {guides && guides.length === 0 && <p className="mt-6 text-muted">No guides yet.</p>}
      {guides && guides.length > 0 && (
        <ul aria-label="TV guides" className="mt-6 space-y-4">
          {guides.map((g) => (
            <GuideRow key={g.id} guide={g} />
          ))}
        </ul>
      )}
    </section>
  );
}

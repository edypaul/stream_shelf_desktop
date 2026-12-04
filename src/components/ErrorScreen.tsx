import { useState } from "react";
import { Copy, DatabaseZap } from "lucide-react";

type ErrorScreenProps = {
  message: string;
  dataDir: string | null;
};

/** Full-window error shown when local data cannot be used (spec US3, FR-017). */
export function ErrorScreen({ message, dataDir }: ErrorScreenProps) {
  const [copied, setCopied] = useState(false);

  const copyPath = async () => {
    if (!dataDir) return;
    try {
      await navigator.clipboard.writeText(dataDir);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  };

  return (
    <main className="flex h-full items-center justify-center px-8">
      <div className="max-w-xl rounded-2xl border border-border bg-surface p-10">
        <DatabaseZap aria-hidden="true" className="mb-5 h-12 w-12 text-danger" />
        <h1 className="font-display text-2xl font-bold">Your data could not be opened</h1>
        <p className="mt-3 text-muted">{message}</p>
        {dataDir && (
          <div className="mt-6">
            <p className="text-sm text-muted">Data folder</p>
            <div className="mt-1 flex items-center gap-3">
              <code className="min-w-0 flex-1 break-all rounded-md bg-surface-2 px-3 py-2 text-sm text-text">
                {dataDir}
              </code>
              <button
                type="button"
                onClick={() => void copyPath()}
                aria-label="Copy data folder path"
                className="flex items-center gap-2 rounded-md border border-border bg-surface-2 px-3 py-2 text-sm hover:bg-border"
              >
                <Copy aria-hidden="true" className="h-4 w-4" />
                <span aria-hidden="true">Copy</span>
              </button>
            </div>
            <p role="status" className="mt-2 h-5 text-sm text-success">
              {copied ? "Copied" : ""}
            </p>
          </div>
        )}
        <p className="mt-4 text-sm text-muted">
          StreamShelf has not changed or deleted anything. Close the app, then update it or move the
          data file elsewhere to start fresh.
        </p>
      </div>
    </main>
  );
}

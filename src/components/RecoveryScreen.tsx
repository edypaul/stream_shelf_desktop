// Recovery screen (specs/007-release-hardening contracts/ui.md "Recovery screen"): shown instead
// of the app when the local data can't be used. Offers only the actions that apply to the
// problem; restore and start-empty move the damaged file aside and restart the app.
import { useEffect, useRef, useState } from "react";
import * as AlertDialog from "@radix-ui/react-alert-dialog";
import { DatabaseZap } from "lucide-react";
import {
  errorMessage,
  openDataFolder,
  quitApp,
  recoverDataStore,
  saveDiagnosticsReport,
  type Recovery,
  type RecoveryAction,
} from "../lib/tauri";
import { DIAGNOSTICS_SAVED } from "../features/settings/AboutDiagnostics";
import { buttonPrimary, buttonSecondary } from "../features/settings/sources/styles";

type RecoveryScreenProps = {
  message: string;
  /**
   * What may be offered; absent when even the app status couldn't be read. Then only Quit is
   * offered, since no other command would get through either.
   */
  recovery?: Recovery;
};

const NO_RECOVERY: Recovery = {
  canRestore: false,
  latestBackupAt: null,
  canStartEmpty: false,
  canOpenFolder: false,
};

const BUSY_TEXT: Record<RecoveryAction, string> = {
  restore_latest: "Restoring…",
  start_empty: "Starting with empty data…",
};

function backupTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(
    date,
  );
}

export function RecoveryScreen({ message, recovery: offered }: RecoveryScreenProps) {
  const recovery = offered ?? NO_RECOVERY;
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [busy, setBusy] = useState<RecoveryAction | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  /** A confirmation for the status line; there is no toast area on this screen. */
  const [notice, setNotice] = useState("");

  useEffect(() => {
    headingRef.current?.focus();
  }, []);

  const recover = async (action: RecoveryAction) => {
    setConfirming(false);
    setError(null);
    setNotice("");
    setBusy(action);
    try {
      // On success the app restarts and this never settles.
      await recoverDataStore(action);
    } catch (e: unknown) {
      setError(errorMessage(e));
      setBusy(null);
    }
  };

  const run = async (action: () => Promise<void>) => {
    setError(null);
    setNotice("");
    try {
      await action();
    } catch (e: unknown) {
      setError(errorMessage(e));
    }
  };

  const saveReport = async () => {
    const outcome = await saveDiagnosticsReport();
    if (outcome.status === "saved") setNotice(DIAGNOSTICS_SAVED);
  };

  const disabled = busy !== null;

  return (
    <main className="flex h-full items-center justify-center overflow-y-auto px-8 py-8">
      <div className="max-w-xl rounded-2xl border border-border bg-surface p-10">
        <DatabaseZap aria-hidden="true" className="mb-5 h-12 w-12 text-danger" />
        <h1
          ref={headingRef}
          tabIndex={-1}
          className="font-display text-2xl font-bold focus:outline-none"
        >
          StreamShelf can&apos;t read its data
        </h1>
        <p className="mt-3 text-muted">{message}</p>

        <div className="mt-8 flex flex-col items-start gap-3">
          {recovery.canRestore && (
            <div>
              <button
                type="button"
                className={buttonPrimary}
                disabled={disabled}
                aria-describedby={recovery.latestBackupAt ? "restore-hint" : undefined}
                onClick={() => void recover("restore_latest")}
              >
                Restore the latest backup
              </button>
              {recovery.latestBackupAt && (
                <p id="restore-hint" className="mt-1 text-sm text-muted">
                  From {backupTime(recovery.latestBackupAt)}.
                </p>
              )}
            </div>
          )}
          {recovery.canStartEmpty && (
            <button
              type="button"
              className={buttonSecondary}
              disabled={disabled}
              onClick={() => setConfirming(true)}
            >
              Start with empty data
            </button>
          )}
          {recovery.canOpenFolder && (
            <button
              type="button"
              className={buttonSecondary}
              disabled={disabled}
              onClick={() => void run(openDataFolder)}
            >
              Open the data folder
            </button>
          )}
          {offered && (
            <button
              type="button"
              className={buttonSecondary}
              disabled={disabled}
              onClick={() => void run(saveReport)}
            >
              Save diagnostics report…
            </button>
          )}
          <button
            type="button"
            className={buttonSecondary}
            disabled={disabled}
            onClick={() => void run(quitApp)}
          >
            Quit
          </button>
        </div>

        <p role="status" className="mt-4 min-h-5 text-sm text-muted">
          {busy ? BUSY_TEXT[busy] : notice}
        </p>
        {error && (
          <p role="alert" className="mt-1 text-sm text-danger">
            {error}
          </p>
        )}
      </div>

      <AlertDialog.Root open={confirming} onOpenChange={setConfirming}>
        <AlertDialog.Portal>
          <AlertDialog.Overlay className="fixed inset-0 bg-black/70" />
          <AlertDialog.Content className="fixed left-1/2 top-1/2 max-h-[90vh] w-[30rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-xl border border-border bg-surface p-6 shadow-2xl">
            <AlertDialog.Title className="text-lg font-semibold">
              Start with empty data?
            </AlertDialog.Title>
            <AlertDialog.Description className="mt-2 text-muted">
              Your current data file will be kept in the data folder under a new name. StreamShelf
              will start with no sources, channels or playlists.
            </AlertDialog.Description>
            <div className="mt-6 flex flex-wrap justify-end gap-3">
              <AlertDialog.Cancel className={buttonSecondary}>Cancel</AlertDialog.Cancel>
              <AlertDialog.Action
                className={buttonPrimary}
                onClick={() => void recover("start_empty")}
              >
                Start with empty data
              </AlertDialog.Action>
            </div>
          </AlertDialog.Content>
        </AlertDialog.Portal>
      </AlertDialog.Root>
    </main>
  );
}

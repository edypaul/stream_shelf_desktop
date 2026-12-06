// Import preview (specs/006-playlists-portability contracts/ui.md "Import"): what the chosen
// file holds, the safety notice, Merge or Import as new for matching playlists, then one
// all-or-nothing apply. The file itself stays in Rust; only counts and names are shown.
import { useEffect, useId, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { ShieldAlert } from "lucide-react";
import {
  applyPlaylistImport,
  cancelPlaylistImport,
  errorMessage,
  type ImportChoice,
  type ImportPreviewPlaylist,
  type ImportResult,
  type ImportSkipReason,
} from "../../lib/tauri";
import { absoluteTime } from "../../lib/time";
import { buttonPrimary, buttonSecondary } from "../settings/sources/styles";

export const IMPORT_NOTICE =
  "Stream addresses come from this file. They may be unsafe, unavailable or not allowed for you to use. StreamShelf won't check or play them until you ask.";

/** A ready preview (contracts/commands.md `ImportPreview`, status `ready`). */
export type ReadyPreview = {
  token: string;
  fileName: string;
  exportedAt: string | null;
  playlists: ImportPreviewPlaylist[];
  limitProblem: string | null;
};

type Mode = ImportChoice["mode"];

const count = (n: number, noun: string) => `${n.toLocaleString()} ${noun}${n === 1 ? "" : "s"}`;

/** "12 without a stream address", … (contracts/ui.md "Preview"). */
export function skipText(reason: ImportSkipReason, n: number): string {
  const what: Record<ImportSkipReason, string> = {
    missing_name: "without a name",
    missing_url: "without a stream address",
    invalid_url: "with an address that can't be read",
    unsupported_scheme: "with an address that isn't a web address",
    url_has_credentials: "with a user name or password in the address",
    field_too_long: "with an address that is too long",
  };
  return `${n.toLocaleString()} ${what[reason]}`;
}

function ModeOption({
  group,
  value,
  checked,
  onChange,
  label,
  hint,
}: {
  group: string;
  value: Mode;
  checked: boolean;
  onChange: (mode: Mode) => void;
  label: string;
  hint: string;
}) {
  const id = useId();
  return (
    <div className="mt-2 flex items-start gap-2 text-sm">
      <input
        id={id}
        type="radio"
        name={group}
        value={value}
        checked={checked}
        onChange={() => onChange(value)}
        aria-describedby={`${id}-hint`}
        className="mt-1"
      />
      <div>
        <label htmlFor={id} className="text-text">
          {label}
        </label>
        <p id={`${id}-hint`} dir="auto" className="text-muted">
          {hint}
        </p>
      </div>
    </div>
  );
}

function PlaylistRow({
  playlist,
  mode,
  onMode,
}: {
  playlist: ImportPreviewPlaylist;
  mode: Mode;
  onMode: (mode: Mode) => void;
}) {
  const name = useId();
  const skipped = playlist.skipped.reduce((n, s) => n + s.count, 0);
  const match = playlist.match;
  const adds = playlist.total - playlist.alreadyThere;
  return (
    <li aria-labelledby={name} className="py-4">
      <h3 id={name} dir="auto" className="break-words font-semibold">
        {playlist.name}
      </h3>
      <p className="mt-1 text-sm text-muted">
        {count(playlist.total, "channel")}: {playlist.inSources.toLocaleString()} in your sources,{" "}
        {playlist.newToYou.toLocaleString()} new to you
      </p>
      {skipped > 0 && (
        <details className="mt-1 text-sm">
          <summary className="cursor-pointer text-text">{skipped.toLocaleString()} skipped</summary>
          <ul className="ml-5 mt-1 list-disc text-muted">
            {playlist.skipped.map((s) => (
              <li key={s.reason}>{skipText(s.reason, s.count)}</li>
            ))}
          </ul>
        </details>
      )}
      {playlist.duplicates > 0 && (
        <p className="mt-1 text-sm text-muted">{count(playlist.duplicates, "duplicate")} ignored</p>
      )}
      {playlist.trimmed > 0 && (
        <p className="mt-1 text-sm text-muted">
          {playlist.trimmed.toLocaleString()} long{" "}
          {playlist.trimmed === 1 ? "name or description" : "names or descriptions"} shortened
        </p>
      )}
      {match && (
        <div className="mt-3">
          <p dir="auto" className="text-sm text-text">
            You already have “{match.name}” ({count(match.entryCount, "channel")}).
          </p>
          <div role="radiogroup" aria-label={`What to do with “${playlist.name}”`}>
            <ModeOption
              group={name}
              value="merge"
              checked={mode === "merge"}
              onChange={onMode}
              label="Merge into it"
              hint={`Adds ${count(adds, "channel")} at the end`}
            />
            <ModeOption
              group={name}
              value="new"
              checked={mode === "new"}
              onChange={onMode}
              label="Import as a new playlist"
              hint={`Creates “${match.name} (2)”`}
            />
          </div>
        </div>
      )}
    </li>
  );
}

type Props = {
  preview: ReadyPreview | null;
  /** Called after Cancel, Escape or a finished import. */
  onClose: () => void;
  onImported: (result: ImportResult) => void;
  onReturnFocus?: () => void;
};

export function ImportPreviewDialog({ preview, onClose, onImported, onReturnFocus }: Props) {
  const [modes, setModes] = useState<Map<number, Mode>>(new Map());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const token = preview?.token;

  useEffect(() => {
    setModes(new Map());
    setBusy(false);
    setError(null);
  }, [token]);

  if (!preview) return null;

  const modeOf = (p: ImportPreviewPlaylist): Mode => modes.get(p.index) ?? "merge";

  function cancel() {
    if (preview) void cancelPlaylistImport(preview.token).catch(() => undefined);
    onClose();
  }

  async function apply() {
    if (!preview) return;
    setBusy(true);
    setError(null);
    const choices: ImportChoice[] = preview.playlists.map((p) => ({
      index: p.index,
      mode: p.match ? modeOf(p) : "new",
    }));
    try {
      const result = await applyPlaylistImport(preview.token, choices);
      onImported(result);
      onClose();
    } catch (e: unknown) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }

  return (
    <Dialog.Root open onOpenChange={(open) => !open && cancel()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/70" />
        <Dialog.Content
          onCloseAutoFocus={(e) => {
            if (!onReturnFocus) return;
            e.preventDefault();
            onReturnFocus();
          }}
          className="fixed left-1/2 top-1/2 z-[70] flex max-h-[85vh] w-[36rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-xl border border-border bg-surface p-6 text-text shadow-2xl"
        >
          <Dialog.Title dir="auto" className="break-words text-lg font-semibold">
            Import playlists from {preview.fileName}
          </Dialog.Title>
          <Dialog.Description className="mt-1 text-sm text-muted">
            {preview.exportedAt
              ? `Exported ${absoluteTime(preview.exportedAt)}`
              : `${count(preview.playlists.length, "playlist")} in this file`}
          </Dialog.Description>
          <div
            role="note"
            className="mt-4 flex gap-3 rounded-md border border-border bg-surface-2 px-4 py-3 text-sm text-text"
          >
            <ShieldAlert aria-hidden="true" className="mt-0.5 h-5 w-5 shrink-0 text-accent" />
            <p>{IMPORT_NOTICE}</p>
          </div>

          {preview.playlists.length === 0 ? (
            <p className="mt-4 text-muted">This file has no playlists.</p>
          ) : (
            <ul
              aria-label="Playlists in this file"
              className="mt-2 divide-y divide-border overflow-y-auto"
            >
              {preview.playlists.map((p) => (
                <PlaylistRow
                  key={p.index}
                  playlist={p}
                  mode={modeOf(p)}
                  onMode={(mode) => setModes((m) => new Map(m).set(p.index, mode))}
                />
              ))}
            </ul>
          )}

          {error && (
            <p role="alert" className="mt-4 text-danger">
              {error}
            </p>
          )}
          <div className="mt-6 flex items-center justify-end gap-3">
            {preview.limitProblem ? (
              <p role="alert" className="mr-auto text-sm text-danger">
                {preview.limitProblem}
              </p>
            ) : (
              <button
                type="button"
                className={buttonPrimary}
                disabled={busy || preview.playlists.length === 0}
                onClick={() => void apply()}
              >
                {busy ? "Importing…" : "Import"}
              </button>
            )}
            <button type="button" className={buttonSecondary} onClick={cancel}>
              Cancel
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

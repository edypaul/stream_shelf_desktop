import { useId, useState, type KeyboardEvent } from "react";
import * as Switch from "@radix-ui/react-switch";
import type { Settings } from "../../lib/tauri";
import type { FieldStatus } from "../../stores/settingsStore";
import {
  FUTURE_HINT,
  validateIntInput,
  type BoolField,
  type IntField,
  type SettingField as FieldDef,
} from "./settingsRules";

type SettingFieldProps = {
  field: FieldDef;
  settings: Settings;
  status: FieldStatus | undefined;
  onSave: (value: boolean | number) => void;
};

function StatusText({ status }: { status: FieldStatus | undefined }) {
  if (status?.state === "saving") return <span className="text-sm text-muted">Saving…</span>;
  if (status?.state === "saved") return <span className="text-sm text-success">Saved</span>;
  return null;
}

function Hints({ id, field }: { id: string; field: FieldDef }) {
  return (
    <div id={id} className="mt-1 space-y-0.5">
      <p className="text-sm text-muted">{field.description}</p>
      {field.kind === "int" && (
        <p className="text-sm text-muted">
          Allowed: {field.min}–{field.max} {field.unit}
        </p>
      )}
      {field.future && <p className="text-xs uppercase tracking-wide text-muted">{FUTURE_HINT}</p>}
    </div>
  );
}

function BoolSetting({
  field,
  checked,
  status,
  onSave,
}: {
  field: BoolField;
  checked: boolean;
  status: FieldStatus | undefined;
  onSave: (value: boolean) => void;
}) {
  const id = useId();
  const hintId = `${id}-hint`;
  const errorId = `${id}-error`;
  const error = status?.state === "error" ? status.message : null;
  return (
    <div className="flex items-start justify-between gap-6 py-5">
      <div className="min-w-0">
        <label htmlFor={id} className="font-medium text-text">
          {field.label}
        </label>
        <Hints id={hintId} field={field} />
        {error && (
          <p id={errorId} className="mt-1 text-sm text-danger">
            {error}
          </p>
        )}
      </div>
      <div className="flex shrink-0 items-center gap-3">
        <StatusText status={status} />
        <Switch.Root
          id={id}
          checked={checked}
          onCheckedChange={onSave}
          aria-describedby={error ? `${hintId} ${errorId}` : hintId}
          className="relative h-7 w-12 rounded-full border border-border bg-surface-2 data-[state=checked]:border-accent data-[state=checked]:bg-accent motion-safe:transition-colors forced-colors:border-[CanvasText] forced-colors:data-[state=checked]:bg-[Highlight]"
        >
          <Switch.Thumb className="block h-5 w-5 translate-x-1 rounded-full bg-text shadow data-[state=checked]:translate-x-6 forced-colors:bg-[CanvasText] forced-colors:data-[state=checked]:bg-[HighlightText] motion-safe:transition-transform" />
        </Switch.Root>
      </div>
    </div>
  );
}

function IntSetting({
  field,
  value,
  status,
  onSave,
}: {
  field: IntField;
  value: number;
  status: FieldStatus | undefined;
  onSave: (value: number) => void;
}) {
  const id = useId();
  const hintId = `${id}-hint`;
  const errorId = `${id}-error`;
  const [draft, setDraft] = useState(String(value));
  const [localError, setLocalError] = useState<string | null>(null);
  const error = localError ?? (status?.state === "error" ? status.message : null);

  const commit = () => {
    if (draft.trim() === String(value)) {
      setLocalError(null);
      return;
    }
    const problem = validateIntInput(field, draft);
    setLocalError(problem);
    if (!problem) onSave(Number(draft.trim()));
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") commit();
  };

  return (
    <div className="flex items-start justify-between gap-6 py-5">
      <div className="min-w-0">
        <label htmlFor={id} className="font-medium text-text">
          {field.label}
        </label>
        <Hints id={hintId} field={field} />
        {error && (
          <p id={errorId} className="mt-1 text-sm text-danger">
            {error}
          </p>
        )}
      </div>
      <div className="flex shrink-0 items-center gap-3">
        <StatusText status={localError ? undefined : status} />
        <input
          id={id}
          type="number"
          inputMode="numeric"
          min={field.min}
          max={field.max}
          step={1}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={onKeyDown}
          aria-invalid={error ? true : undefined}
          aria-describedby={error ? `${hintId} ${errorId}` : hintId}
          className="w-24 rounded-md border border-border bg-surface-2 px-3 py-2 text-right text-text aria-[invalid=true]:border-danger"
        />
        <span className="w-16 text-sm text-muted">{field.unit}</span>
      </div>
    </div>
  );
}

/** One setting row: switch for booleans, number input for integers (contracts/ui-routes.md). */
export function SettingField({ field, settings, status, onSave }: SettingFieldProps) {
  const value = settings[field.key];
  if (field.kind === "bool") {
    return <BoolSetting field={field} checked={Boolean(value)} status={status} onSave={onSave} />;
  }
  // Re-mount when the persisted value changes (e.g. after Restore defaults) to reset the draft.
  return (
    <IntSetting
      key={Number(value)}
      field={field}
      value={Number(value)}
      status={status}
      onSave={onSave}
    />
  );
}

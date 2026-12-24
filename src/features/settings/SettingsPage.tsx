import { useEffect, useRef, useState } from "react";
import * as AlertDialog from "@radix-ui/react-alert-dialog";
import { clearPlaybackHistory, listRecent } from "../../lib/tauri";
import { useAppStatusStore } from "../../stores/appStatusStore";
import { useSettingsStore } from "../../stores/settingsStore";
import { AboutDiagnostics } from "./AboutDiagnostics";
import { PlaylistsSection } from "./PlaylistsSection";
import { ScanControls } from "./ScanControls";
import { SettingField } from "./SettingField";
import { SourcesSection } from "./sources/SourcesSection";
import { GuidesSection } from "./guides/GuidesSection";
import { SETTING_FIELDS } from "./settingsRules";
import { useFocusSection } from "../../lib/useFocusSection";

const buttonBase =
  "rounded-md px-4 py-2 text-sm font-semibold motion-safe:transition-colors disabled:opacity-50";

function RestoreDefaults({ onConfirm }: { onConfirm: () => void }) {
  return (
    <AlertDialog.Root>
      <AlertDialog.Trigger
        className={`${buttonBase} border border-border bg-surface-2 text-text hover:bg-border`}
      >
        Restore defaults
      </AlertDialog.Trigger>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 bg-black/70" />
        <AlertDialog.Content className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto w-[28rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 shadow-2xl">
          <AlertDialog.Title className="text-lg font-semibold">
            Restore default settings?
          </AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-muted">
            All settings on this page will return to their default values.
          </AlertDialog.Description>
          <div className="mt-6 flex justify-end gap-3">
            <AlertDialog.Cancel
              className={`${buttonBase} border border-border bg-surface-2 text-text hover:bg-border`}
            >
              Cancel
            </AlertDialog.Cancel>
            <AlertDialog.Action
              onClick={onConfirm}
              className={`${buttonBase} bg-accent-button text-on-accent hover:bg-accent-button-hover`}
            >
              Restore
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

/**
 * Asked after Keep playback history is turned off while there is history (contracts/ui.md
 * "Settings → Keep playback history"). The setting is already saved as off either way.
 */
function DeleteHistoryDialog({ count, onDone }: { count: number | null; onDone: () => void }) {
  return (
    <AlertDialog.Root open={count !== null} onOpenChange={(open) => !open && onDone()}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 bg-black/70" />
        <AlertDialog.Content
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            onDone();
          }}
          className="fixed left-1/2 top-1/2 max-h-[90vh] overflow-y-auto w-[28rem] max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-surface p-6 shadow-2xl"
        >
          <AlertDialog.Title className="text-lg font-semibold">
            Delete playback history too?
          </AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-muted">
            {`Recently Played has ${count ?? 0} channel${count === 1 ? "" : "s"}.`}
          </AlertDialog.Description>
          <div className="mt-6 flex justify-end gap-3">
            <AlertDialog.Cancel
              className={`${buttonBase} border border-border bg-surface-2 text-text hover:bg-border`}
            >
              Keep history
            </AlertDialog.Cancel>
            <AlertDialog.Action
              onClick={() => void clearPlaybackHistory().catch(() => {})}
              className={`${buttonBase} border border-danger/60 bg-surface-2 text-danger hover:bg-danger/10`}
            >
              Delete
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

/** Settings screen with auto-save, validation, restore defaults (spec US2) and diagnostics (US3). */
export function SettingsPage() {
  const { settings, loadError, fieldStatus, announcement, load, update, reset } =
    useSettingsStore();
  // Home's "Add a source" and "Manage sources" open Settings at Sources (008).
  useFocusSection();
  const status = useAppStatusStore((s) => s.status);
  const [historyCount, setHistoryCount] = useState<number | null>(null);
  /** The switch that opened the delete question, to return focus to. */
  const historySwitch = useRef<HTMLElement | null>(null);

  function save(key: (typeof SETTING_FIELDS)[number]["key"], value: boolean | number) {
    void update(key, value);
    if (key === "keepPlaybackHistory" && value === false) {
      historySwitch.current = document.activeElement as HTMLElement | null;
      void listRecent(0, 1).then(
        (page) => {
          if (page && page.total > 0) setHistoryCount(page.total);
        },
        () => {},
      );
    }
  }

  function closeHistoryDialog() {
    setHistoryCount(null);
    historySwitch.current?.focus();
  }

  useEffect(() => {
    if (!settings) void load();
  }, [settings, load]);

  return (
    <div className="max-w-3xl px-10 py-8">
      <h1 className="font-display text-3xl font-bold tracking-tight">Settings</h1>

      {/* Polite announcements for screen readers ("Saved", errors). */}
      <p role="status" aria-live="polite" className="sr-only">
        {announcement}
      </p>

      <section aria-labelledby="settings-scan" className="mt-8">
        <div className="flex items-center justify-between">
          <h2 id="settings-scan" className="text-xl font-semibold">
            Scanning, playback &amp; privacy
          </h2>
          {settings && <RestoreDefaults onConfirm={() => void reset()} />}
        </div>

        <ScanControls />

        {loadError && (
          <p
            role="alert"
            className="mt-4 rounded-md border border-danger/50 bg-danger/10 px-4 py-3 text-danger"
          >
            {loadError}
          </p>
        )}

        {settings && (
          <div className="mt-2 divide-y divide-border">
            {SETTING_FIELDS.map((field) => (
              <SettingField
                key={field.key}
                field={field}
                settings={settings}
                status={fieldStatus[field.key]}
                onSave={(value) => save(field.key, value)}
              />
            ))}
          </div>
        )}
      </section>

      <DeleteHistoryDialog count={historyCount} onDone={closeHistoryDialog} />

      <SourcesSection />
      <GuidesSection />

      <PlaylistsSection />

      {status && <AboutDiagnostics status={status} />}
    </div>
  );
}

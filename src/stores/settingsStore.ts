import { create } from "zustand";
import {
  getSettings,
  isAppError,
  resetSettings,
  updateSettings,
  type SettingKey,
  type Settings,
  type SettingsPatch,
} from "../lib/tauri";

export type FieldStatus =
  { state: "saving" } | { state: "saved" } | { state: "error"; message: string };

type SettingsState = {
  settings: Settings | null;
  loadError: string | null;
  fieldStatus: Partial<Record<SettingKey, FieldStatus>>;
  /** Text for the polite live region ("Saved" or an error message). */
  announcement: string;
  /** A load was started by `ensureLoaded`, so it is not started again. */
  requested: boolean;
  load: () => Promise<void>;
  /** Load the settings once, for pages that only read them (such as channel logos). */
  ensureLoaded: () => void;
  update: (key: SettingKey, value: boolean | number) => Promise<void>;
  reset: () => Promise<void>;
};

export const initialSettingsState = {
  settings: null,
  loadError: null,
  fieldStatus: {},
  announcement: "",
  requested: false,
} as const;

const messageOf = (error: unknown) =>
  isAppError(error) ? error.message : "Something went wrong. Please try again.";

export const useSettingsStore = create<SettingsState>()((set, get) => ({
  ...initialSettingsState,

  load: async () => {
    try {
      set({ settings: await getSettings(), loadError: null });
    } catch (error: unknown) {
      set({ loadError: messageOf(error) });
    }
  },

  ensureLoaded: () => {
    if (get().settings || get().requested) return;
    set({ requested: true });
    void get().load();
  },

  update: async (key, value) => {
    set((s) => ({ fieldStatus: { ...s.fieldStatus, [key]: { state: "saving" } } }));
    try {
      // The backend validates the type and range of every field (FR-019).
      const patch: SettingsPatch = { [key]: value };
      const settings = await updateSettings(patch);
      set((s) => ({
        settings,
        fieldStatus: { ...s.fieldStatus, [key]: { state: "saved" } },
        announcement: "Saved",
      }));
    } catch (error: unknown) {
      const message = messageOf(error);
      set((s) => ({
        fieldStatus: { ...s.fieldStatus, [key]: { state: "error", message } },
        announcement: message,
      }));
    }
  },

  reset: async () => {
    try {
      const settings = await resetSettings();
      set({ settings, fieldStatus: {}, announcement: "Settings restored to defaults" });
    } catch (error: unknown) {
      set({ announcement: messageOf(error) });
    }
  },
}));

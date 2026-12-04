import { create } from "zustand";
import { getAppStatus, type AppStatus } from "../lib/tauri";

type AppStatusState = {
  status: AppStatus | null;
  loadError: string | null;
  load: () => Promise<void>;
};

export const initialAppStatusState = { status: null, loadError: null } as const;

export const useAppStatusStore = create<AppStatusState>()((set) => ({
  ...initialAppStatusState,
  load: async () => {
    try {
      set({ status: await getAppStatus(), loadError: null });
    } catch (error: unknown) {
      const message =
        error instanceof Error ? error.message : (error as { message?: string }).message;
      set({ loadError: message ?? "StreamShelf could not start." });
    }
  },
}));

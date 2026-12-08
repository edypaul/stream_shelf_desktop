// Home's data (specs/008-home-screen data-model.md "Frontend state"): the view from
// `get_home`, loaded when Home is shown and again after a check ends or history, sources or
// playlists change (research.md R8). Rows change only on `load()`.
import { create } from "zustand";
import { errorMessage, getHome, type HomeView } from "../../lib/tauri";

type HomeState = {
  view: HomeView | null;
  loading: boolean;
  error: string | null;
  load: () => Promise<void>;
};

export const initialHomeState = { view: null, loading: false, error: null } as const;

export const useHomeStore = create<HomeState>()((set) => ({
  ...initialHomeState,
  load: async () => {
    set({ loading: true });
    try {
      set({ view: await getHome(), loading: false, error: null });
    } catch (e: unknown) {
      set({ loading: false, error: errorMessage(e) });
    }
  },
}));

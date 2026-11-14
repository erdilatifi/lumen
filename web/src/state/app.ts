import { create } from "zustand";
import { persist } from "zustand/middleware";

interface AppState {
  collection: string;
  theme: "dark" | "light";
  traceId: string | null;
  paletteOpen: boolean;
  setCollection: (collection: string) => void;
  toggleTheme: () => void;
  openTrace: (id: string | null) => void;
  setPaletteOpen: (open: boolean) => void;
}

export const useApp = create<AppState>()(
  persist(
    (set) => ({
      collection: "rust",
      theme: "dark",
      traceId: null,
      paletteOpen: false,
      setCollection: (collection) => set({ collection }),
      toggleTheme: () => set((s) => ({ theme: s.theme === "dark" ? "light" : "dark" })),
      openTrace: (traceId) => set({ traceId }),
      setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
    }),
    { name: "lumen.app", partialize: (s) => ({ collection: s.collection, theme: s.theme }) },
  ),
);

const applyTheme = (theme: AppState["theme"]) => document.documentElement.classList.toggle("dark", theme === "dark");
applyTheme(useApp.getState().theme);
useApp.subscribe((s) => applyTheme(s.theme));

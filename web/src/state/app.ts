import { create } from "zustand";
import { persist } from "zustand/middleware";

export type Theme = "dark" | "light";

interface AppState {
  collection: string;
  theme: Theme;
  traceId: string | null;
  paletteOpen: boolean;
  needsKey: boolean;
  setCollection: (collection: string) => void;
  toggleTheme: () => void;
  openTrace: (id: string | null) => void;
  setPaletteOpen: (open: boolean) => void;
  setNeedsKey: (needsKey: boolean) => void;
}

interface Persisted {
  collection: string;
  theme: Theme;
}

export const DEFAULT_THEME: Theme = "light";

export function applyTheme(theme: Theme, root: HTMLElement = document.documentElement) {
  root.classList.toggle("dark", theme === "dark");
  root.style.colorScheme = theme;
}

export function migrateApp(persisted: unknown, version: number): Persisted {
  const state = (persisted ?? {}) as Partial<Persisted>;
  return {
    collection: state.collection ?? "rust",
    theme: version < 1 ? DEFAULT_THEME : (state.theme ?? DEFAULT_THEME),
  };
}

export const useApp = create<AppState>()(
  persist(
    (set) => ({
      collection: "rust",
      theme: DEFAULT_THEME,
      traceId: null,
      paletteOpen: false,
      needsKey: false,
      setCollection: (collection) => set({ collection }),
      toggleTheme: () => set((s) => ({ theme: s.theme === "dark" ? "light" : "dark" })),
      openTrace: (traceId) => set({ traceId }),
      setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
      setNeedsKey: (needsKey) => set({ needsKey }),
    }),
    {
      name: "lumen.app",
      version: 1,
      migrate: migrateApp,
      partialize: (s): Persisted => ({ collection: s.collection, theme: s.theme }),
    },
  ),
);

import { create } from "zustand";
import { persist } from "zustand/middleware";

type Theme = "dark" | "light";

interface Question {
  collection: string;
  query: string;
}

interface AppState {
  collection: string;
  theme: Theme;
  developerTools: boolean;
  traceId: string | null;
  paletteOpen: boolean;
  needsKey: boolean;
  question: Question | null;
  askAgain: (question: Question) => void;
  takeQuestion: () => Question | null;
  setCollection: (collection: string) => void;
  toggleTheme: () => void;
  setDeveloperTools: (developerTools: boolean) => void;
  openTrace: (id: string | null) => void;
  setPaletteOpen: (open: boolean) => void;
  setNeedsKey: (needsKey: boolean) => void;
}

interface Persisted {
  collection: string;
  theme: Theme;
  developerTools: boolean;
}

export const DEFAULT_THEME: Theme = "light";

const inDesktopApp = () => window.lumenStartSecret !== undefined;

export function applyTheme(theme: Theme, root: HTMLElement = document.documentElement) {
  root.classList.toggle("dark", theme === "dark");
  root.style.colorScheme = theme;
}

export function migrateApp(persisted: unknown, version: number): Persisted {
  const state = (persisted ?? {}) as Partial<Persisted>;
  return {
    collection: state.collection ?? "rust",
    theme: version < 1 ? DEFAULT_THEME : (state.theme ?? DEFAULT_THEME),
    developerTools: (version < 2 && inDesktopApp()) || (state.developerTools ?? inDesktopApp()),
  };
}

export const useApp = create<AppState>()(
  persist(
    (set, get) => ({
      collection: "rust",
      theme: DEFAULT_THEME,
      developerTools: inDesktopApp(),
      traceId: null,
      paletteOpen: false,
      needsKey: false,
      question: null,
      askAgain: (question) => set({ question, collection: question.collection }),
      takeQuestion: () => {
        const { question } = get();
        if (question) set({ question: null });
        return question;
      },
      setCollection: (collection) => set({ collection }),
      toggleTheme: () => set((s) => ({ theme: s.theme === "dark" ? "light" : "dark" })),
      setDeveloperTools: (developerTools) => set({ developerTools }),
      openTrace: (traceId) => set({ traceId }),
      setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
      setNeedsKey: (needsKey) => set({ needsKey }),
    }),
    {
      name: "lumen.app",
      version: 2,
      migrate: migrateApp,
      partialize: (s): Persisted => ({ collection: s.collection, theme: s.theme, developerTools: s.developerTools }),
    },
  ),
);

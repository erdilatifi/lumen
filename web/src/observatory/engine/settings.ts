import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { ColourBy } from "./colour";

interface FieldSettings {
  colourBy: ColourBy;
  density: number;
  paused: boolean;
  setColourBy: (c: ColourBy) => void;
  setDensity: (d: number) => void;
  togglePaused: () => void;
}

export const useFieldSettings = create<FieldSettings>()(
  persist(
    (set) => ({
      colourBy: "topic",
      density: 1,
      paused: false,
      setColourBy: (colourBy) => set({ colourBy }),
      setDensity: (density) => set({ density: Math.max(0.1, Math.min(1, density)) }),
      togglePaused: () => set((s) => ({ paused: !s.paused })),
    }),
    { name: "lumen.field" },
  ),
);

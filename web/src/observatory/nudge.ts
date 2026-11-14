export interface Nudge {
  theta: number;
  phi: number;
  zoom: number;
  interrupted: boolean;
}

export const KEYS: Record<string, Partial<Nudge>> = {
  ArrowLeft: { theta: -1 },
  ArrowRight: { theta: 1 },
  ArrowUp: { phi: -1 },
  ArrowDown: { phi: 1 },
  "+": { zoom: -1 },
  "=": { zoom: -1 },
  "-": { zoom: 1 },
  _: { zoom: 1 },
};

export const still = (): Nudge => ({ theta: 0, phi: 0, zoom: 0, interrupted: false });

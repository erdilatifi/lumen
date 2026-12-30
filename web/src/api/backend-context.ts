import { LiveBackend, ReplayBackend, type Backend } from "./backend";

declare const __REPLAY__: boolean;

export interface EarlierVersion {
  version: string;
  saved: number;
  goBack: string;
}

declare global {
  interface Window {
    lumenStartSecret?: Promise<string>;
    lumenChooseFolder?: () => Promise<string | null>;
    lumenEarlierVersion?: EarlierVersion;
  }
}

const API_KEY = "lumen.apiKey";

const replayRequested = (): boolean =>
  __REPLAY__ || new URLSearchParams(window.location.search).has("replay") || localStorage.getItem("lumen.mode") === "replay";

const live = () => new LiveBackend("", localStorage.getItem(API_KEY) ?? undefined, window.lumenStartSecret);

let current: Backend = replayRequested() ? new ReplayBackend() : live();

export const backend = (): Backend => current;

export function switchMode(mode: "live" | "replay") {
  localStorage.setItem("lumen.mode", mode);
  current = mode === "replay" ? new ReplayBackend() : live();
}

export const signedInByApp = () => window.lumenStartSecret !== undefined;

export const storedApiKey = (): string | null => localStorage.getItem(API_KEY);

export const lacksProof = () => current.mode === "live" && !signedInByApp() && !storedApiKey();

export function setApiKey(key: string) {
  const trimmed = key.trim();
  if (trimmed) localStorage.setItem(API_KEY, trimmed);
  else localStorage.removeItem(API_KEY);
  if (current.mode === "live") current = live();
}

export const replayOnly = () => __REPLAY__;

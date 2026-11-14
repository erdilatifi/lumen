import { LiveBackend, ReplayBackend, type Backend } from "./backend";

declare const __REPLAY__: boolean;

export const replayRequested = (): boolean =>
  __REPLAY__ || new URLSearchParams(window.location.search).has("replay") || localStorage.getItem("lumen.mode") === "replay";

let current: Backend = replayRequested() ? new ReplayBackend() : new LiveBackend("", localStorage.getItem("lumen.apiKey") ?? undefined);

export const backend = (): Backend => current;

export function switchMode(mode: "live" | "replay") {
  localStorage.setItem("lumen.mode", mode);
  current = mode === "replay" ? new ReplayBackend() : new LiveBackend("", localStorage.getItem("lumen.apiKey") ?? undefined);
}

export const replayOnly = () => __REPLAY__;

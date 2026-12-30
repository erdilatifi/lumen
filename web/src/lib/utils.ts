import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";
import { UTILS_WORDS } from "@/text/utils";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export function formatMs(ms: number | null | undefined) {
  if (ms == null || Number.isNaN(ms)) return "–";
  return ms < 10 ? `${ms.toFixed(1)} ms` : ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(2)} s`;
}

export function formatScore(v: number | null | undefined, digits = 3) {
  return v == null || Number.isNaN(v) ? "–" : v.toFixed(digits);
}

export function percent(v: number | null | undefined, digits = 0) {
  return v == null || Number.isNaN(v) ? "–" : `${(v * 100).toFixed(digits)}%`;
}

export function timeAgo(ms: number) {
  const s = Math.round((Date.now() - ms) / 1000);
  if (s < 60) return `${s}s ago`;
  if (s < 3600) return `${Math.round(s / 60)}m ago`;
  if (s < 86400) return `${Math.round(s / 3600)}h ago`;
  return new Date(ms).toLocaleDateString();
}

const POLICY_NAME: Record<string, string> = {
  local_only: "this computer only",
  remote_allowed: "online services allowed",
  ask_each_time: UTILS_WORDS.askBeforeGoingOnline,
  no_llm: "no AI writing",
};

export const docsLabel = (count: number) => (count === 1 ? "doc" : "docs");

export const policyName = (policy: string) => POLICY_NAME[policy] ?? policy;

export function fileSize(bytes: number) {
  const units = ["B", "KB", "MB", "GB"];
  const rounded = units.map((_, step) => (bytes / 1000 ** step).toFixed(step ? 1 : 0));
  const fitting = rounded.findIndex((size) => Number(size) < 1000);
  const step = fitting < 0 ? units.length - 1 : fitting;
  return `${rounded[step]} ${units[step]}`;
}

export function roughTime(seconds: number) {
  if (seconds < 60) return UTILS_WORDS.lessThanAMinute;
  const minutes = Math.round(seconds / 60);
  if (minutes < 90) return `about ${minutes} ${minutes === 1 ? "minute" : "minutes"}`;
  return `about ${Math.round(seconds / 3600)} hours`;
}

export const filesLabel = (count: number) => `${count.toLocaleString()} ${count === 1 ? "file" : "files"}`;

export function day(ms: number) {
  return new Date(ms).toLocaleDateString(undefined, { dateStyle: "medium" });
}

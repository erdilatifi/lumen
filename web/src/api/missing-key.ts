import { useApp } from "@/state/app";
import { ApiError } from "./backend";

export function flagMissingKey(error: unknown) {
  if (error instanceof ApiError && error.status === 401) useApp.getState().setNeedsKey(true);
}

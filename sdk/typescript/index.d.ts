export const TRACE_HEADER: "x-lumen-trace";
export const COLLECTIONS_HEADER: "x-lumen-collections";

export type Claim = number | string;
export type Verdict = "confirm" | "dispute";
export type Verdicts = Record<string, Verdict> | Array<[Claim, Verdict]>;

export interface Source {
  id: string;
  collection: string;
  document_id: string;
  uri: string;
  title: string;
  revision: number;
  start: number;
  end: number;
  score: number;
}

export interface Receipt {
  trace_id: string;
  recorded: Array<{ claim_id: string; verdict: Verdict }>;
}

export interface Options {
  baseUrl?: string;
  token?: string;
  fetch?: typeof fetch;
  signal?: AbortSignal;
}

export class FeedbackError extends Error {
  status: number;
  detail: string;
}

export function traceId(reply: unknown): string | null;
export function sources(reply: unknown): Source[];
export function sendFeedback(trace: string | unknown, verdicts: Verdicts, options?: Options): Promise<Receipt>;
export function confirm(trace: string | unknown, claims: Claim[], options?: Options): Promise<Receipt>;
export function dispute(trace: string | unknown, claims: Claim[], options?: Options): Promise<Receipt>;

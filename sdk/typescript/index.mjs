export const TRACE_HEADER = "x-lumen-trace";
export const COLLECTIONS_HEADER = "x-lumen-collections";

export class FeedbackError extends Error {
  constructor(status, message) {
    super(`HTTP ${status}: ${message}`);
    this.name = "FeedbackError";
    this.status = status;
    this.detail = message;
  }
}

function lumenOf(reply) {
  return reply && typeof reply === "object" ? (reply.lumen ?? reply._lumen ?? null) : null;
}

export function traceId(reply) {
  const headers = reply?.headers;
  const fromHeader =
    typeof headers?.get === "function" ? headers.get(TRACE_HEADER) : headers?.[TRACE_HEADER];
  return fromHeader || lumenOf(reply)?.trace_id || null;
}

export function sources(reply) {
  const found = lumenOf(reply)?.sources;
  return Array.isArray(found) ? found : [];
}

function claimsOf(verdicts) {
  const entries = Array.isArray(verdicts) ? verdicts : Object.entries(verdicts);
  return entries.map(([claim, verdict]) => {
    if (verdict !== "confirm" && verdict !== "dispute") {
      throw new TypeError(`verdict must be confirm or dispute, not ${JSON.stringify(verdict)}`);
    }
    const numeric = typeof claim === "number" || /^\d+$/.test(String(claim));
    return numeric ? { index: Number(claim), verdict } : { claim_id: String(claim), verdict };
  });
}

export async function sendFeedback(trace, verdicts, options = {}) {
  const id = typeof trace === "string" ? trace : traceId(trace);
  if (!id) throw new TypeError("no trace id: pass the id or a reply that carried X-Lumen-Trace");
  const env = typeof process === "undefined" ? {} : process.env;
  const baseUrl = (options.baseUrl ?? env.OPENAI_BASE_URL ?? "").replace(/\/+$/, "");
  const token = options.token ?? env.OPENAI_API_KEY;
  if (!baseUrl || !token) {
    throw new TypeError("baseUrl and token are needed, or OPENAI_BASE_URL and OPENAI_API_KEY");
  }
  const reply = await (options.fetch ?? fetch)(`${baseUrl}/feedback`, {
    method: "POST",
    headers: { "content-type": "application/json", authorization: `Bearer ${token}` },
    body: JSON.stringify({ trace_id: id, claims: claimsOf(verdicts) }),
    signal: options.signal,
  });
  const text = await reply.text();
  let body;
  try {
    body = JSON.parse(text);
  } catch {
    body = null;
  }
  if (!reply.ok) throw new FeedbackError(reply.status, body?.detail ?? body?.title ?? text);
  return body;
}

export const confirm = (trace, claims, options) =>
  sendFeedback(trace, claims.map((c) => [c, "confirm"]), options);

export const dispute = (trace, claims, options) =>
  sendFeedback(trace, claims.map((c) => [c, "dispute"]), options);

import assert from "node:assert/strict";

import { dispute, sources, traceId } from "../../sdk/typescript/index.mjs";

const base = process.env.OPENAI_BASE_URL;
const token = process.env.OPENAI_API_KEY;
const response = await fetch(`${base}/chat/completions`, {
  method: "POST",
  headers: { "content-type": "application/json", authorization: `Bearer ${token}` },
  body: JSON.stringify({ model: "m", messages: [{ role: "user", content: "When do deploys run every weekday from the main branch?" }] }),
});
const reply = await response.json();
assert.equal(response.headers.get("x-lumen-status"), "verified");
assert.equal(traceId(reply), response.headers.get("x-lumen-trace"));
assert.ok(sources(reply)[0].uri.endsWith("deploys.md"));

const receipt = await dispute(reply, [0], { baseUrl: base, token });
assert.equal(receipt.recorded[0].verdict, "dispute");
console.log(`proxy-retrieval node: ok, trace ${traceId(reply)}`);

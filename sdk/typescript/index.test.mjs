import assert from "node:assert/strict";
import http from "node:http";
import { test } from "node:test";

import { FeedbackError, confirm, dispute, sendFeedback, sources, traceId } from "./index.mjs";

function serve() {
  const seen = [];
  const server = http.createServer((req, res) => {
    let raw = "";
    req.on("data", (chunk) => (raw += chunk));
    req.on("end", () => {
      const body = JSON.parse(raw);
      seen.push({ path: req.url, auth: req.headers.authorization, body });
      const missing = body.trace_id === "missing";
      res.writeHead(missing ? 404 : 201, { "content-type": "application/json" });
      res.end(
        JSON.stringify(
          missing
            ? { detail: "trace 'missing' is unknown here" }
            : { trace_id: body.trace_id, recorded: body.claims.map((c) => ({ claim_id: "c", verdict: c.verdict })) },
        ),
      );
    });
  });
  return new Promise((resolve) =>
    server.listen(0, "127.0.0.1", () =>
      resolve({ seen, url: `http://127.0.0.1:${server.address().port}/v1`, close: () => server.close() }),
    ),
  );
}

test("traceId reads the JSON extension and the header of a raw response", () => {
  const lumen = { trace_id: "t1", sources: [{ id: "1", uri: "a.md" }] };
  assert.equal(traceId({ lumen }), "t1");
  assert.equal(traceId({ headers: new Headers({ "x-lumen-trace": "t2" }) }), "t2");
  assert.equal(traceId({ choices: [] }), null);
  assert.deepEqual(sources({ lumen }), lumen.sources);
  assert.deepEqual(sources({}), []);
});

test("feedback posts claims by index or id", async () => {
  const s = await serve();
  const receipt = await sendFeedback("t1", { 0: "confirm", "claim-9": "dispute" }, { baseUrl: s.url, token: "k" });
  assert.equal(receipt.recorded[1].verdict, "dispute");
  assert.equal(s.seen[0].path, "/v1/feedback");
  assert.equal(s.seen[0].auth, "Bearer k");
  assert.deepEqual(s.seen[0].body.claims, [
    { index: 0, verdict: "confirm" },
    { claim_id: "claim-9", verdict: "dispute" },
  ]);
  await confirm({ lumen: { trace_id: "t7" } }, [0, 1], { baseUrl: s.url + "/", token: "k" });
  await dispute("t8", [2], { baseUrl: s.url, token: "k" });
  assert.equal(s.seen[1].body.trace_id, "t7");
  assert.deepEqual(s.seen[2].body.claims, [{ index: 2, verdict: "dispute" }]);
  s.close();
});

test("server errors carry the detail and bad input is refused locally", async () => {
  const s = await serve();
  await assert.rejects(
    confirm("missing", [0], { baseUrl: s.url, token: "k" }),
    (e) => e instanceof FeedbackError && e.status === 404 && e.detail.includes("unknown here"),
  );
  await assert.rejects(sendFeedback("t", { 0: "maybe" }, { baseUrl: s.url, token: "k" }), /confirm or dispute/);
  await assert.rejects(sendFeedback({ choices: [] }, { 0: "confirm" }, { baseUrl: s.url, token: "k" }), /no trace id/);
  assert.equal(s.seen.length, 1);
  s.close();
});

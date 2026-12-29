import http from "k6/http";
import { check, sleep } from "k6";
import { Counter, Trend } from "k6/metrics";

const BASE = __ENV.LUMEN_URL || "http://127.0.0.1:7700";
const COLLECTION = __ENV.LUMEN_COLLECTION || "rust";
const ENDPOINT = __ENV.LUMEN_ENDPOINT || "retrieve";
const KEY = __ENV.LUMEN_API_KEY;

const QUESTIONS = [
  "How does the borrow checker prevent dangling references?",
  "What is the difference between a String and a string slice?",
  "How do closures capture their environment?",
  "When should I use Rc instead of Box?",
  "How are trait objects dispatched at runtime?",
  "What does the question mark operator do with errors?",
  "How do lifetimes appear in function signatures?",
  "What is interior mutability?",
];

const limited = new Counter("rate_limited");
const served = new Trend("served_ms", true);
const shed = new Counter("shed");
const OVER_BUDGET = "the predicted latency exceeds the latency budget";

function refusedOverBudget(res) {
  return res.status === 503 && Number(res.headers["Retry-After"]) > 0 && String(res.body).includes(OVER_BUDGET);
}

const VUS = Number(__ENV.LUMEN_VUS || 0);

const ramp = {
  scenarios: {
    ramp: {
      executor: "ramping-vus",
      startVUs: 0,
      stages: [
        { duration: "30s", target: 10 },
        { duration: "60s", target: 10 },
        { duration: "30s", target: 50 },
        { duration: "60s", target: 50 },
        { duration: "30s", target: 100 },
        { duration: "60s", target: 100 },
        { duration: "15s", target: 0 },
      ],
    },
  },
  thresholds: {
    "http_req_failed{expected_response:true}": ["rate<0.01"],
    served_ms: ENDPOINT === "retrieve" ? ["p(95)<500"] : ["p(95)<15000"],
  },
};

const fixed = {
  summaryTrendStats: ["avg", "med", "p(90)", "p(95)", "p(99)", "max", "count"],
  scenarios: {
    fixed: { executor: "constant-vus", vus: VUS, duration: __ENV.LUMEN_DURATION || "60s" },
  },
};

export const options = VUS ? fixed : ramp;

export default function () {
  const query = QUESTIONS[(__VU + __ITER) % QUESTIONS.length];
  const headers = { "content-type": "application/json" };
  if (KEY) headers.authorization = `Bearer ${KEY}`;
  const body = JSON.stringify({ collection: COLLECTION, query, stream: false });
  const res = http.post(`${BASE}/v1/${ENDPOINT}`, body, {
    headers,
    responseCallback: http.expectedStatuses(200, 429),
  });
  if (res.status === 429) {
    limited.add(1);
    check(res, { "429 carries Retry-After": (r) => !!r.headers["Retry-After"] });
    sleep(Number(res.headers["Retry-After"]) || 1);
    return;
  }
  if (refusedOverBudget(res)) {
    shed.add(1);
    sleep(Number(res.headers["Retry-After"]));
    return;
  }
  served.add(res.timings.duration);
  check(res, { "status 200": (r) => r.status === 200 });
}

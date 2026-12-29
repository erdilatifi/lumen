import json
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "benchmarks" / "next-level" / "e2e"))

import load_rule  # noqa: E402

OVER_BUDGET = "the predicted latency exceeds the latency budget"
SLOW_RUNNER: dict[str, Any] = {
    "vus": 16,
    "requests": 60,
    "answered": 47,
    "failed": 0,
    "refused": 13,
    "rate_limited": 0,
    "server_refused": 13,
    "median_served_ms": 17_000.0,
    "lighter": {"vus": 4, "answered": 51, "median_ms": 4_876.0},
    "serves_after": True,
}


FAST_LIGHTER = {"vus": 4, "answered": 51, "median_ms": 2_626.0}
BUSIER_LIGHTER = {"vus": 4, "answered": 80, "median_ms": 4_876.0}


def test_refusals_near_the_budget_pass() -> None:
    assert load_rule.problems(**SLOW_RUNNER) == []


@pytest.mark.parametrize(
    "broken",
    [
        {"failed": 1, "answered": 46},
        {"answered": 0, "refused": 60, "server_refused": 60},
        {"requests": 61},
        {"rate_limited": 1, "answered": 46},
        {"server_refused": 12},
        {"median_served_ms": 8_500.0},
        {"median_served_ms": None},
        {"lighter": None},
        {"lighter": FAST_LIGHTER},
        {"lighter": BUSIER_LIGHTER},
        {"serves_after": False},
        {"answered": None},
        {"failed": None},
    ],
)
def test_a_real_failure_still_fails(broken: dict[str, Any]) -> None:
    assert load_rule.problems(**{**SLOW_RUNNER, **broken})


def test_lost_throughput_fails_without_any_refusal() -> None:
    quiet = {**SLOW_RUNNER, "refused": 0, "server_refused": 0, "requests": 47}
    assert load_rule.problems(**quiet) == []
    assert load_rule.problems(**{**quiet, "lighter": BUSIER_LIGHTER})


def test_the_budget_judged_against_is_the_shipped_one() -> None:
    profile = (ROOT / "crates" / "lumen-models" / "src" / "profile.rs").read_text(encoding="utf-8")
    assert f"latency_budget_ms: {load_rule.BUDGET_MS:_}," in profile


HARNESS = """
const counted = {};
let slept = null;
let reply = null;
class Counter { constructor(name) { this.name = name; } add(n) { counted[this.name] = (counted[this.name] || 0) + n; } }
class Trend { add() { counted.served = (counted.served || 0) + 1; } }
const http = { post: () => reply, expectedStatuses: () => null };
const sleep = (s) => { slept = s; };
const check = (res, tests) => {
  for (const [name, test] of Object.entries(tests)) if (!test(res)) counted[`failed ${name}`] = 1;
};
const __ENV = {};
const __VU = 0;
const __ITER = 0;
"""


def classify(status: int, headers: dict[str, str], body: str) -> dict[str, Any]:
    node = shutil.which("node")
    if node is None:
        pytest.skip("node is not installed")
    script = (ROOT / "benchmarks" / "load" / "lumen.js").read_text(encoding="utf-8")
    script = re.sub(r"^import .*$", "", script, flags=re.MULTILINE)
    script = script.replace("export default function ()", "function iteration()")
    script = script.replace("export const", "const")
    response = {"status": status, "headers": headers, "body": body, "timings": {"duration": 1}}
    run = f"reply = {json.dumps(response)}; iteration(); console.log(JSON.stringify({{counted, slept}}));"
    done = subprocess.run(
        [node, "--input-type=module"],
        input=HARNESS + script + run,
        capture_output=True,
        text=True,
        check=True,
    )
    return dict(json.loads(done.stdout))


def test_a_budget_refusal_is_counted_and_waited_out() -> None:
    out = classify(503, {"Retry-After": "7"}, json.dumps({"detail": OVER_BUDGET}))
    assert out == {"counted": {"shed": 1}, "slept": 7}


@pytest.mark.parametrize(
    ("status", "headers", "detail"),
    [
        (503, {}, OVER_BUDGET),
        (503, {"Retry-After": "7"}, "no model is connected"),
        (500, {"Retry-After": "7"}, OVER_BUDGET),
        (0, {}, ""),
    ],
)
def test_any_other_answer_is_a_failure(status: int, headers: dict[str, str], detail: str) -> None:
    out = classify(status, headers, json.dumps({"detail": detail}))
    assert out["counted"] == {"served": 1, "failed status 200": 1}


def test_the_refusal_text_is_the_servers() -> None:
    guard = ROOT / "crates" / "lumen-server" / "src" / "api" / "guard.rs"
    assert f'"{OVER_BUDGET}"' in guard.read_text(encoding="utf-8")

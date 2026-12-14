import json
import math
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))

import numpy as np
from absence_eval import bacc, split

from lumen_lab.aggrefact import percentile

ROUNDS = 2000
SEED = 0
GAIN = 0.005
SWAPS_TOTAL, SWAPS_REQUIRED = 106, 101
HUMAN_TOTAL, HUMAN_REQUIRED = 100, 94
RISK_CAP = 0.05
TIERS = {"fast": (200.0, 1700.0), "accurate": (730.0, 6780.0)}

Decide = Callable[[dict[str, Any]], int]


def table(subsets: dict[str, dict[int, dict[str, Any]]], systems: list[str]) -> list[dict[str, Any]]:
    out = []
    for subset, by_index in sorted(subsets.items()):
        for index, record in sorted(by_index.items()):
            if all(name in record["systems"] for name in systems):
                out.append({**record, "subset": subset, "i": index})
    if not out:
        raise SystemExit(f"no claim was scored by all of {systems}")
    return out


def dev_b(rows: list[dict[str, Any]]) -> np.ndarray:
    return ~split(np.array([r["subset"] for r in rows]))


def require_dev(directories: list[Path]) -> None:
    splits = {json.loads(p.read_text(encoding="utf-8"))["split"] for d in directories for p in d.glob("*.json")}
    if splits != {"dev"}:
        raise SystemExit(f"the rule is fitted and measured on dev only, got {sorted(splits)}")


def interval(
    labels: np.ndarray,
    groups: np.ndarray,
    new: np.ndarray,
    old: np.ndarray,
    rounds: int = ROUNDS,
    seed: int = SEED,
) -> tuple[float, float]:
    rng = np.random.default_rng(seed)
    members = [np.flatnonzero(groups == g) for g in np.unique(groups)]
    draws = []
    for _ in range(rounds):
        d = np.concatenate([m[rng.integers(0, len(m), len(m))] for m in members])
        draws.append(bacc(labels[d], new[d], groups[d]) - bacc(labels[d], old[d], groups[d]))
    low, high = np.quantile(draws, [0.025, 0.975])
    return float(low), float(high)


def gain(labels: np.ndarray, groups: np.ndarray, new: np.ndarray, old: np.ndarray) -> dict[str, Any]:
    difference = bacc(labels, new, groups) - bacc(labels, old, groups)
    low, high = interval(labels, groups, new, old)
    return {
        "bacc_new": bacc(labels, new, groups),
        "bacc_old": bacc(labels, old, groups),
        "gain": difference,
        "ci95": [low, high],
        "passes": bool(difference >= GAIN - 1e-12 and low > 0),
    }


def agreement(rows: list[dict[str, Any]], decide: Decide) -> int:
    return sum((row["label"] == "supported") == bool(decide(row["entry"])) for row in rows)


def risk(path: Path, margin: float | None = None, backend: str | None = None) -> float:
    report = json.loads(path.read_text(encoding="utf-8"))
    if report["split"] != "fit":
        raise SystemExit(f"{path.name}: the RAGTruth risk floor is read on the fit split, not {report['split']}")
    runs = list(report["runs"].values())
    if backend:
        runs = [r for r in runs if r["verifier"]["backend"] == backend]
    if len(runs) != 1:
        raise SystemExit(f"{path.name}: name one run with its backend, found {len(runs)}")
    recorded = runs[0]["verifier"].get("uncertain_margin")
    if margin is not None and (recorded is None or not math.isclose(recorded, margin, abs_tol=1e-6)):
        raise SystemExit(f"{path.name}: built at margin {recorded}, not {margin}")
    return float(runs[0]["verdict_point"]["risk"])


def floors(path: Path | None, decide: Decide, risk_report: Path | None, backend: str | None = None) -> dict[str, Any]:
    out: dict[str, Any] = {"swaps": None, "human": None, "ragtruth_risk": None}
    if path:
        found = json.loads(path.read_text(encoding="utf-8"))
        for name, total in (("swaps", SWAPS_TOTAL), ("human", HUMAN_TOTAL)):
            if len(found.get(name, [])) == total:
                out[name] = agreement(found[name], decide)
    if risk_report:
        out["ragtruth_risk"] = risk(risk_report, backend=backend)
    out["swaps_passes"] = None if out["swaps"] is None else out["swaps"] >= SWAPS_REQUIRED
    out["human_passes"] = None if out["human"] is None else out["human"] >= HUMAN_REQUIRED
    out["ragtruth_passes"] = None if out["ragtruth_risk"] is None else out["ragtruth_risk"] <= RISK_CAP
    out["passes"] = all(out[f"{n}_passes"] is True for n in ("swaps", "human", "ragtruth"))
    return out


def latency(ms: list[float], tier: str) -> dict[str, Any]:
    p50, p95 = percentile(ms, 0.5), percentile(ms, 0.95)
    limit50, limit95 = TIERS[tier]
    return {"p50_ms": p50, "p95_ms": p95, "tier": tier, "passes": bool(p50 <= limit50 and p95 <= limit95)}


def write(out: Path, result: dict[str, Any], lines: list[str]) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    text = "\n".join(lines) + "\n"
    out.with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


def points(value: float) -> str:
    return f"{100 * value:.2f}"


def floor_line(found: dict[str, Any]) -> str:
    def show(name: str, text: str) -> str:
        state = found[f"{name}_passes"]
        return f"{name} {text} ({'not measured' if state is None else 'holds' if state else 'FAILS'})"

    values = [show("swaps", f"{found['swaps']}/{SWAPS_TOTAL}"), show("human", f"{found['human']}/{HUMAN_TOTAL}")]
    values.append(show("ragtruth", f"risk {found['ragtruth_risk']}"))
    return "Floors: " + "; ".join(values) + "."

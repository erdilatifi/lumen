import json
import os
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

import certified
import numpy as np

THRESHOLDS_ENV = "LUMEN_CASCADE_THRESHOLDS"
JUDGE_CONFIGS_ENV = "LUMEN_JUDGE_CONFIGS"
UNDECIDED = -1

Judge = Callable[[str, str], int]


def frozen(path: Path) -> dict[str, Any]:
    model: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))["model"]
    return model


def local_decision(model: dict[str, Any], record: dict[str, Any], entry: dict[str, Any]) -> int:
    rows = certified.rows_of({"claim": {0: {**record, "label": 0, "systems": {"base": entry}}}}, "base")
    if model.get("combiner"):
        certified.add_combiner(rows, model["combiner"])
    return int(certified.decide(rows, np.ones(1, dtype=bool), model)[0])


def sidecar_judge(configs: str, timeout: float) -> Judge:
    from lumen_verify import _sidecar

    saved = os.environ.get("LUMEN_CONFIGS_DIR")
    os.environ["LUMEN_CONFIGS_DIR"] = configs
    try:
        process = _sidecar.Sidecar(_sidecar.command())
    finally:
        if saved is None:
            del os.environ["LUMEN_CONFIGS_DIR"]
        else:
            os.environ["LUMEN_CONFIGS_DIR"] = saved

    def ask(doc: str, claim: str) -> int:
        request = {
            "format": _sidecar.FORMAT,
            "answer": claim,
            "passages": _sidecar._passages([doc]),
            "options": {"assurance": "standard"},
        }
        reply = process.ask(request, timeout)
        if reply is None or reply.get("error"):
            raise RuntimeError("judge gave no verdict")
        sentences = reply["sentences"]
        return int(bool(sentences) and all(s["verdict"] == "supported" for s in sentences))

    return ask


def summarise(records: list[dict[str, Any]], system: str) -> dict[str, Any]:
    entries = [(r["label"], r["systems"][system]) for r in records if not r["systems"][system].get("error")]
    local = [(label, e["local"]) for label, e in entries if e["local"] != UNDECIDED]
    band = [(label, e["judge"]) for label, e in entries if "judge" in e]
    out: dict[str, Any] = {
        "claims": len(entries),
        "judge_calls_per_1000": 1000 * len(band) / max(len(entries), 1),
    }
    for name, pairs in (("local", local), ("judge_on_band", band)):
        n, k = len(pairs), sum(label == verdict for label, verdict in pairs)
        out[name] = {
            "decided": n,
            "coverage": n / max(len(entries), 1),
            "accuracy": k / n if n else None,
            "accuracy_lower": certified.cp_lower(k, n) if n else None,
        }
    certifies = bool(band) and out["judge_on_band"]["accuracy_lower"] >= 1 - certified.ALPHA
    out["certified_coverage"] = out["local"]["coverage"] + (out["judge_on_band"]["coverage"] if certifies else 0.0)
    return out


def main() -> None:
    from ablation import read

    subsets = read([Path(d) for d in sys.argv[2:]])
    records = [record for by_index in subsets.values() for record in by_index.values()]
    print(json.dumps(summarise(records, sys.argv[1]), indent=2))


if __name__ == "__main__":
    main()

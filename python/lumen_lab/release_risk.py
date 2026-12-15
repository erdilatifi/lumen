import hashlib
import json
import re
from pathlib import Path

import yaml

from lumen_lab.paths import ROOT

RECORD = "benchmarks/reference/release-risk.json"
LEDGER = "docs/claims-ledger.md"
PIPELINE = "configs/pipelines/default.yaml"
FIT_RECORDS = "c3517433065c5efb045265b159ff1629842430876df534405b638bbafd3034af"
FIT_ANSWERS = 1590
CAP = 0.05
MARGIN = "crates/lumen-verify/src/margin.rs"
DECIDING = (
    "crates/lumen-core/src/text.rs",
    "crates/lumen-verify/src/check.rs",
    "crates/lumen-verify/src/claims.rs",
    "crates/lumen-verify/src/combine.rs",
    "crates/lumen-verify/src/exact.rs",
    MARGIN,
    "crates/lumen-verify/src/typed.rs",
)
REMEASURE = (
    "measure the fit release risk again (`lumen verify` over the logged fit requests, then "
    "`benchmarks/aggrefact/ragtruth_risk.py measure --product`), commit the result, add its ledger row, "
    "and write `python -m lumen_lab.release_risk` into " + RECORD
)


def fingerprint(root: Path = ROOT) -> str:
    digest = hashlib.sha256()
    for name in DECIDING:
        text = (root / name).read_text(encoding="utf-8").replace("\r\n", "\n")
        digest.update(f"{name}\n".encode())
        digest.update(text.split("\n#[cfg(test)]\nmod tests")[0].encode())
    return digest.hexdigest()


def problems(root: Path = ROOT) -> list[str]:
    record = json.loads((root / RECORD).read_text(encoding="utf-8"))
    path = record["result"]
    result = json.loads((root / path).read_text(encoding="utf-8"))
    run = result["runs"]["product"]
    point, verifier = run["verdict_point"], run["verifier"]
    risk = point["errors"] / point["released"]
    found = []
    if result["split"] != "fit" or result["records_sha256"] != FIT_RECORDS or run["answers"] != FIT_ANSWERS:
        found.append(f"{path} is not a run over the logged fit read")
    if abs(risk - point["risk"]) > 1e-9:
        found.append(f"{path}: risk {point['risk']} is not {point['errors']} of {point['released']}")
    if risk > CAP:
        found.append(f"release risk {risk:.4f} is above the cap {CAP}")
    model = yaml.safe_load((root / PIPELINE).read_text(encoding="utf-8"))["verify"]["model"]
    if verifier["backend"] != model:
        found.append(f"{path} measured {verifier['backend']}, {PIPELINE} ships {model}")
    margin = re.search(r"pub const NLI: f32 = ([0-9.]+);", (root / MARGIN).read_text(encoding="utf-8"))
    if margin is None or abs(float(margin[1]) - verifier["uncertain_margin"]) > 1e-6:
        found.append(f"{path} was not measured at the shipped margin")
    ledger = (root / LEDGER).read_text(encoding="utf-8").splitlines()
    if not any(path in row and f"{risk:.4f}" in row for row in ledger if row.startswith("| <a id=")):
        found.append(f"{LEDGER} has no row with {path} and {risk:.4f}")
    if record["sources_sha256"] != fingerprint(root):
        found.append(f"code that decides `supported` changed since the recorded figure: {REMEASURE}")
    return found


if __name__ == "__main__":
    print(fingerprint())

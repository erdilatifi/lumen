import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any, Protocol

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "aggrefact"))

ATTEMPTS = 2
SUPPORTED = 0.5


class Checker(Protocol):
    def check(self, doc: str, claim: str) -> Any: ...


def score(checker: Checker, row: dict[str, Any]) -> tuple[dict[str, Any] | None, list[str]]:
    errors: list[str] = []
    while len(errors) < ATTEMPTS:
        try:
            verdict = checker.check(row["evidence"], row["claim"])
        except Exception as failure:
            errors.append(type(failure).__name__)
            continue
        if verdict.score is None or not math.isfinite(verdict.score):
            errors.append("no score")
            continue
        kept = {key: row[key] for key in ("claim_sha256", "group_sha256", "label")}
        return kept | {"pred": verdict.pred, "score": verdict.score}, errors
    return None, errors


def score_set(checker: Checker, meta: dict[str, Any], source: Path, out: Path) -> dict[str, Any]:
    name = source.name.removesuffix(".input.jsonl")
    errors: dict[str, int] = {}
    scored = failed = retried = 0
    out.mkdir(parents=True, exist_ok=True)
    with (
        source.open(encoding="utf-8", newline="\n") as rows,
        (out / f"{name}.scores.jsonl").open("x", encoding="utf-8", newline="\n") as file,
    ):
        for line in rows:
            result, found = score(checker, json.loads(line))
            for error in found:
                errors[error] = errors.get(error, 0) + 1
            if result is None:
                failed += 1
                continue
            retried += bool(found)
            scored += 1
            file.write(json.dumps(result) + "\n")
    run = {
        "set": name,
        "scored": scored,
        "retried": retried,
        "failed": failed,
        "errors": dict(sorted(errors.items())),
        "cut": round(SUPPORTED + meta["verifier"]["uncertain_margin"], 4),
        "system": meta,
    }
    (out / f"{name}.run.json").write_text(json.dumps(run, indent=2) + "\n", encoding="utf-8")
    return run


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", required=True, type=Path)
    parser.add_argument("--ref", required=True)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    from run import Lumen

    checker = Lumen(f"lumen@{args.ref}")
    backend = checker.meta["verifier"]["backend"]
    if backend != "nli-deberta-v3-xsmall":
        raise SystemExit(f"the preregistration scores the default checker, not {backend}")
    for source in sorted(args.input.glob("*.input.jsonl")):
        run = score_set(checker, checker.meta, source, args.out)
        print(json.dumps({key: run[key] for key in ("set", "scored", "retried", "failed", "errors", "cut")}))


if __name__ == "__main__":
    main()

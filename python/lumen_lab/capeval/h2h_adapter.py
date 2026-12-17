import importlib
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab.adapter import gate
from lumen_lab.capeval import common, compare, devtext, rivals, stats
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, Collection
from lumen_lab.learnsim.pipeline import Config, simulate
from lumen_lab.paths import ROOT

MODES = ("head", "bitfit", "lora")
GAP = 0.6
FLOOR_ROWS = {"swaps": 106, "human": 100}
STATIC = (
    ("hhem", "checkers"),
    ("minicheck-roberta", "checkers"),
    ("lettucedetect", "lettuce"),
    ("alignscore", "align"),
)
LEARNED = (("plain_lora", "lora"), ("setfit", "setfit"))
ENTAILED = "supported"
NOT_ENTAILED = "unsupported"

Row = dict[str, Any]


def dev_parts(pool: dict[str, list[Claim]]) -> tuple[dict[str, list[Claim]], dict[str, list[Claim]]]:
    import numpy

    sys.path.insert(0, str(ROOT / "benchmarks" / "aggrefact"))
    absence_eval = importlib.import_module("absence_eval")

    flat = [claim for name in sorted(pool) for claim in pool[name]]
    fit = absence_eval.split(numpy.array([c.subset for c in flat]))
    first: dict[str, list[Claim]] = {name: [] for name in pool}
    second: dict[str, list[Claim]] = {name: [] for name in pool}
    for item, in_fit in zip(flat, fit, strict=True):
        (first if in_fit else second)[item.subset].append(item)
    return first, second


def trusted_rows(cli: LumenCli, first: dict[str, list[Claim]], text: devtext.Text, seed: int) -> list[Row]:
    collections = [Collection(name, claims, [], []) for name, claims in first.items() if claims]
    cfg = Config(seed=seed, budget=None, sampler="active+audit", team=True, gap=GAP)
    trace = simulate(collections, cfg, cli)
    labels: list[dict[int, bool]] = [{} for _ in collections]
    for batch in trace.batches:
        for c, rows in batch.trusted.items():
            for claim, label in rows:
                labels[c][claim.index] = bool(label)
    out = []
    for col, found in zip(collections, labels, strict=True):
        for index, label in sorted(found.items()):
            premise, said = text[(col.name, index)]
            out.append({"premise": premise, "claim": said, "label": float(label)})
    return out


def jsonl(path: Path, rows: Sequence[Row]) -> Path:
    path.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8", newline="\n")
    return path


def bench_rows(rows: Sequence[Row]) -> list[Row]:
    return [
        {
            "id": f"e{n}",
            "claim": r["claim"],
            "label": ENTAILED if r["label"] else NOT_ENTAILED,
            "premise": {"document_id": f"e{n}", "start": 0, "text": r["premise"]},
        }
        for n, r in enumerate(rows)
    ]


def bench(binary: str, rows: Sequence[Row], verifier: str, work: Path) -> list[int]:
    source = jsonl(work / "bench.jsonl", bench_rows(rows))
    target = work / "scored.jsonl"
    subprocess.run(
        [binary, "lab", "verify-bench", str(source), "--verifiers", verifier, "--out", str(target)],
        check=True,
        capture_output=True,
        cwd=ROOT,
    )
    held = {r["id"]: r for r in gate.read_jsonl(target) if r["verifier"] == verifier}
    return [int(held[f"e{n}"]["verdict"] == ENTAILED) for n in range(len(rows))]


def floor_rows() -> dict[str, list[Row]]:
    out = {}
    for name, path in gate.SETS.items():
        found = []
        for row in gate.read_jsonl(ROOT / path):
            premise = row["premise"]["text"] if isinstance(row["premise"], dict) else row["premise"]
            found.append({"premise": premise, "claim": row["claim"], "label": float(row["label"] == ENTAILED)})
        out[name] = found
    return out


def whole_floors(floors: dict[str, list[Row]]) -> dict[str, list[Row]]:
    sizes = {name: len(rows) for name, rows in floors.items()}
    if sizes != FLOOR_ROWS:
        raise RuntimeError(f"the floor sets are not whole: {sizes}, wanted {FLOOR_ROWS}")
    return floors


def cli_train(args: list[str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, "-c", "from lumen_lab.cli import main; main()", "learn", *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        cwd=ROOT / "python",
        check=False,
    )


def learned_lumen(
    binary: str, base: Path, work: Path, train_rows: list[Row], smoke: bool
) -> tuple[str | None, str, list[dict[str, Any]]]:
    data = jsonl(work / "trusted.jsonl", train_rows)
    pack, fisher = os.environ.get("CAPEVAL_REHEARSAL_PACK"), os.environ.get("CAPEVAL_FISHER")
    if smoke and not pack:
        pack = str(jsonl(work / "pack.jsonl", train_rows[:16]))
    tried: list[dict[str, Any]] = []
    for mode in MODES[:1] if smoke else MODES:
        folder, report = work / f"capeval-{mode}", work / f"{mode}.json"
        args = ["train", "--base", str(base), "--data", str(data), "--mode", mode, "--pack", str(pack)]
        args += ["--out", str(folder), "--report", str(report)]
        args += ["--fisher", fisher] if fisher else []
        args += ["--allow-ineligible", "--epochs", "1"] if smoke else []
        done = cli_train(args)
        if done.returncode != 0:
            tried.append({"mode": mode, "error": done.stderr.strip().splitlines()[-1][:200]})
            continue
        found = json.loads(report.read_text(encoding="utf-8"))
        backend_record = json.loads((folder / "backend.json").read_text(encoding="utf-8"))
        gated = gate.run(binary, f"onnx:{folder}")
        passed = bool(gated["floor_sets_passed"])
        tried.append(
            {
                "mode": mode,
                "floor_sets_passed": passed,
                "g1": gated["g1"],
                "g2": gated["g2"],
                "parity": found.get("parity"),
                "quantized": backend_record["export"]["quantized"],
                "peak_rss_any_stage_bytes": found.get("peak_rss_any_stage_bytes"),
            }
        )
        if passed:
            return f"onnx:{folder}", mode, tried
    return None, "shipped", tried


def code(subset: int, label: float, pred: int) -> float:
    return float(4 * subset + 2 * int(label) + int(pred == int(label)))


def bacc_of(codes: Sequence[float]) -> float:
    groups: dict[int, dict[int, list[int]]] = {}
    for value in codes:
        number = int(value)
        groups.setdefault(number // 4, {}).setdefault((number // 2) % 2, []).append(number % 2)
    values = [100 * stats.mean([stats.mean(found) for found in by_label.values()]) for by_label in groups.values()]
    return stats.mean(values)


def combine(sample: Sequence[stats.Unit]) -> float:
    return bacc_of([u[0] for u in sample]) - bacc_of([u[1] for u in sample])


def safe_on_floors(
    preds: Sequence[int], floors: dict[str, list[Row]], shipped_human: int
) -> tuple[bool, dict[str, int]]:
    right: dict[str, int] = {}
    start = 0
    for name, rows in floors.items():
        part = preds[start : start + len(rows)]
        right[name] = sum(p == int(r["label"]) for p, r in zip(part, rows, strict=True))
        start += len(rows)
    return right["swaps"] >= gate.FLOORS["swaps"] and right["human"] >= shipped_human, right


def run(binary: str, out: Path, smoke: bool, rival: dict[str, rivals.Rival] | None = None) -> dict[str, Any]:
    provenance = common.Provenance("adapter", (), smoke)
    cli = LumenCli(binary)
    runners = rival or {g: rivals.Rival(g) for g in ("classic", "checkers", "lettuce", "align", "finetune")}
    if importlib.util.find_spec("torch") is None:
        found = [compare.blocked(i, "install", "the learn extra (torch) is not installed") for i in ("H-G", "H-J")]
        return compare.write(out, "adapter", found, provenance)
    if not smoke and not (os.environ.get("CAPEVAL_REHEARSAL_PACK") and os.environ.get("CAPEVAL_FISHER")):
        detail = "no rehearsal pack and Fisher file (set CAPEVAL_REHEARSAL_PACK and CAPEVAL_FISHER)"
        found = [compare.blocked(i, "not built", detail) for i in ("H-G", "H-J")]
        return compare.write(out, "adapter", found, provenance)
    pool = compare.pool(smoke)
    first, second = dev_parts(pool)
    if smoke:
        first = {k: v[:30] for k, v in first.items()}
        second = {k: v[:10] for k, v in second.items()}
    both = {k: [*first[k], *second[k]] for k in pool}
    text = devtext.load(both, out, smoke, "capability-eval H-G adapters", runners["classic"])
    train_rows = trusted_rows(cli, first, text, 0)
    names = sorted(second)
    eval_claims = [c for name in names for c in second[name]]
    eval_rows = [
        {"premise": text[(c.subset, c.index)][0], "claim": text[(c.subset, c.index)][1], "label": float(c.label)}
        for c in eval_claims
    ]
    floors = floor_rows() if smoke else whole_floors(floor_rows())
    exercise: list[Row] = []
    if smoke:
        floors = {k: v[:10] for k, v in floors.items()}
        exercise = [
            {"premise": text[(c.subset, c.index)][0], "claim": text[(c.subset, c.index)][1], "label": float(c.label)}
            for claims in first.values()
            for c in claims[:12]
        ]
    everything = [*eval_rows, *[r for rows in floors.values() for r in rows]]
    size = len(eval_rows)

    def units(preds: Sequence[int]) -> dict[str, list[float]]:
        by_subset: dict[str, list[float]] = {name: [] for name in names}
        for claim, pred in zip(eval_claims, preds[:size], strict=True):
            by_subset[claim.subset].append(code(names.index(claim.subset), claim.label, pred))
        return {k: v for k, v in by_subset.items() if v}

    def value(found: dict[str, list[float]]) -> float:
        return bacc_of([v for values in found.values() for v in values])

    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        work = Path(tmp)
        base = work / "base"
        done = cli_train(["fetch-base", "--base", str(base)])
        if done.returncode != 0:
            raise RuntimeError(done.stderr.strip()[-400:])
        shipped = bench(binary, everything, gate.CHAMPION, work)
        _, shipped_right = safe_on_floors(shipped[size:], floors, 0)
        backend, mode, tried = learned_lumen(binary, base, work, train_rows or exercise, smoke)
        lumen_preds = shipped if backend is None else bench(binary, everything, backend, work)
        arms: list[dict[str, Any]] = []

        def add(name: str, preds: Sequence[int], meta: dict[str, Any]) -> None:
            safe, right = safe_on_floors(preds[size:], floors, shipped_right["human"])
            found = units(preds)
            arms.append(
                {"name": name, "status": "ok", "value": value(found), "safe": safe, "floors": right, "units": found}
                | meta
            )

        add("shipped", shipped, {"static": True})
        for name, group in STATIC:
            try:
                reply = runners[group](
                    "checker",
                    {"system": name, "rows": [{"doc": r["premise"], "claim": r["claim"]} for r in everything]},
                )
            except rivals.NotRun as error:
                arms.append(rivals.not_run(name, error) | {"static": True})
                continue
            add(name, reply["preds"], {"static": True, "meta": reply["meta"]})
        for name, method in LEARNED:
            request = {"method": method, "train": train_rows, "eval": everything, "base": str(base), "seed": 0}
            if smoke:
                request |= {"epochs": 1, "iterations": 1, "train": exercise}
            try:
                reply = runners["finetune"]("finetune", request)
            except rivals.NotRun as error:
                arms.append(rivals.not_run(name, error) | {"static": False})
                continue
            add(name, reply["preds"], {"static": False, "meta": reply["meta"]})
    lumen_found = units(lumen_preds)
    lumen_safe, lumen_right = safe_on_floors(lumen_preds[size:], floors, shipped_right["human"])
    lumen = {"value": value(lumen_found), "safe": lumen_safe, "floors": lumen_right, "mode": mode}

    def strata(best: Any) -> dict[str, list[stats.Unit]]:
        return {k: list(zip(v, best["units"][k], strict=True)) for k, v in lumen_found.items()}

    secondary = {
        "trusted_labels": len(train_rows),
        "modes_tried": tried,
        "ragtruth_fit_risk": "not evaluated",
        "text": "synthetic" if smoke else "AggreFact dev",
    }
    notes = ["The gates have no G4 at this version; the first mode that passes the floor sets is taken."]
    if smoke:
        notes.append("Smoke only: the trained arms are fed a few gold-labelled rows to prove they run.")
    found = []
    for identifier, chosen in (("H-G", arms), ("H-J", [a for a in arms if a["static"]])):
        found.append(
            compare.comparison(
                identifier,
                "mean dev-B BAcc over subsets",
                0.5,
                True,
                lumen,
                chosen,
                strata,
                secondary=secondary,
                notes=notes,
                combine=combine,
            )
        )
    accepted = next((t for t in tried if t.get("mode") == mode), tried[-1] if tried else {})
    common.write_json(
        out / "adapter-export.json",
        {
            "mode": accepted.get("mode"),
            "parity": accepted.get("parity"),
            "quantized": accepted.get("quantized"),
            "peak_rss_any_stage_bytes": accepted.get("peak_rss_any_stage_bytes"),
            "smoke": smoke,
        },
    )
    written = compare.write(out, "adapter", found, provenance)
    devtext.guard(out, text)
    return written

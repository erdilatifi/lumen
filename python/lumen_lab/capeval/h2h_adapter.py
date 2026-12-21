import importlib
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any

from lumen_lab import memcap
from lumen_lab.adapter import gate
from lumen_lab.capeval import common, compare, devtext, rivals, stats
from lumen_lab.capeval import tiers as compare_tiers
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
TextSource = Callable[[dict[str, list[Claim]]], devtext.Text]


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


LUMEN_SHARDS = tuple(f"lumen-{mode}" for mode in MODES)
SHARDS = (*LUMEN_SHARDS, "shipped", *(name for name, _ in STATIC), *(name for name, _ in LEARNED))


def shards_for(smoke: bool) -> tuple[str, ...]:
    return tuple(s for s in SHARDS if not smoke or s not in LUMEN_SHARDS[1:])


def shard_path(out: Path, name: str) -> Path:
    return out / f"adapter-shard-{name}.json"


class Inputs:
    def __init__(self, out: Path, smoke: bool, classic: rivals.Rival | None, source: TextSource | None = None) -> None:
        pool = compare.pool(smoke)
        first, second = dev_parts(pool)
        if smoke:
            first = {k: v[:30] for k, v in first.items()}
            second = {k: v[:10] for k, v in second.items()}
        both = {k: [*first[k], *second[k]] for k in pool}
        self.smoke = smoke
        self.first = first
        self.text: devtext.Text
        if source is not None:
            self.text = source(both)
        elif classic is None:
            self.text = {(name, c.index): ("", "") for name, claims in both.items() for c in claims}
        else:
            self.text = devtext.load(both, out, smoke, "capability-eval H-G adapters", classic)
        self.names = sorted(second)
        self.eval_claims = [c for name in self.names for c in second[name]]
        text = self.text
        self.eval_rows = [
            {"premise": text[(c.subset, c.index)][0], "claim": text[(c.subset, c.index)][1], "label": float(c.label)}
            for c in self.eval_claims
        ]
        floors = floor_rows() if smoke else whole_floors(floor_rows())
        self.exercise: list[Row] = []
        if smoke:
            floors = {k: v[:10] for k, v in floors.items()}
            self.exercise = [
                {
                    "premise": text[(c.subset, c.index)][0],
                    "claim": text[(c.subset, c.index)][1],
                    "label": float(c.label),
                }
                for claims in first.values()
                for c in claims[:12]
            ]
        self.floors = floors
        self.everything = [*self.eval_rows, *[r for rows in floors.values() for r in rows]]
        self.size = len(self.eval_rows)

    def train_rows(self, cli: LumenCli) -> list[Row]:
        return trusted_rows(cli, self.first, self.text, 0)


def blocked_reason(smoke: bool) -> tuple[str, str] | None:
    if importlib.util.find_spec("torch") is None:
        return "install", "the learn extra (torch) is not installed"
    if not smoke and not (os.environ.get("CAPEVAL_REHEARSAL_PACK") and os.environ.get("CAPEVAL_FISHER")):
        return "not built", "no rehearsal pack and Fisher file (set CAPEVAL_REHEARSAL_PACK and CAPEVAL_FISHER)"
    return None


def fetch_base(work: Path) -> Path:
    base = work / "base"
    watch = memcap.Watch()
    done = cli_train(["fetch-base", "--base", str(base)])
    if watch.over(done.returncode):
        raise memcap.OverBudget("the base checker download was killed: it fails the laptop limit")
    memcap.check_exit(done.returncode, done.stderr, "the base checker download")
    if done.returncode != 0:
        raise RuntimeError(done.stderr.strip()[-400:])
    return base


def shard(
    name: str, binary: str, out: Path, smoke: bool, rival: dict[str, rivals.Rival] | None = None, tier: str = "lite"
) -> dict[str, Any]:
    if name not in SHARDS:
        raise ValueError(f"unknown adapter shard {name}; choose from {', '.join(SHARDS)}")
    if name not in shards_for(smoke):
        return {"shard": name, "smoke": smoke, "status": "skipped: smoke runs only the first mode"}
    provenance = common.Provenance(f"adapter-{name}", (), smoke)
    runners = rival or {g: rivals.Rival(g) for g in ("classic", "checkers", "lettuce", "align", "finetune")}
    value: dict[str, Any] = {"shard": name, "smoke": smoke, "status": "ok", **common.tier_fields(tier)}
    reason = blocked_reason(smoke) if name in LUMEN_SHARDS else None
    if reason is not None:
        value |= {"status": f"not run ({reason[0]})", "blocked": list(reason), "detail": reason[1]}
        return finish_shard(out, name, value, provenance, None)
    seen: list[devtext.Text] = []
    try:
        if name in (*LUMEN_SHARDS, "shipped"):
            with memcap.budget(f"a process of the {name} shard"):
                fill_shard(name, binary, out, smoke, runners, value, provenance, seen, tier=tier)
        else:
            fill_shard(name, binary, out, smoke, runners, value, provenance, seen)
    except memcap.OverBudget as error:
        stage = "training" if isinstance(error, memcap.TrainingKilled) else None
        value = over_budget(name, smoke, str(error), stage) | common.tier_fields(tier)
    return finish_shard(out, name, value, provenance, seen[0] if seen else None)


def over_budget(name: str, smoke: bool, detail: str, stage: str | None = None) -> dict[str, Any]:
    value: dict[str, Any] = {"shard": name, "smoke": smoke, "status": "not run (budget)", "detail": detail}
    blocked = ["budget", detail, *([stage] if stage else [])]
    return value | ({"blocked": blocked} if name in (*LUMEN_SHARDS, "shipped") else {})


def fill_shard(
    name: str,
    binary: str,
    out: Path,
    smoke: bool,
    runners: dict[str, rivals.Rival],
    value: dict[str, Any],
    provenance: common.Provenance,
    seen: list[devtext.Text],
    source: TextSource | None = None,
    tier: str = "lite",
) -> None:
    provenance.stage("inputs")
    inputs = Inputs(out, smoke, runners["classic"], source)
    seen.append(inputs.text)
    value["rows"] = len(inputs.everything)
    if tier != "lite":
        value["split_sha256"] = compare_tiers.digest([[c.subset, c.index] for c in inputs.eval_claims])
    cli = LumenCli(binary)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        work = Path(tmp)
        if name == "shipped":
            provenance.stage("bench", len(inputs.everything))
            value["preds"] = bench(binary, inputs.everything, gate.CHAMPION, work)
        elif name in LUMEN_SHARDS:
            mode = name.removeprefix("lumen-")
            train_rows = inputs.train_rows(cli)
            value["trusted_labels"] = len(train_rows)
            provenance.stage("fetch-base")
            base = fetch_base(work)
            provenance.stage("train", 1)
            if tier != "lite":
                value["data_sha256"] = compare_tiers.digest([train_rows, inputs.everything])
            backend, record = learned_mode(binary, base, work, train_rows or inputs.exercise, smoke, mode, tier)
            value["tried"] = record
            provenance.tick()
            if backend is not None:
                provenance.stage("bench", len(inputs.everything))
                value["preds"] = bench(binary, inputs.everything, backend, work)
        elif name in dict(STATIC):
            provenance.stage("rival", len(inputs.everything))
            try:
                reply = runners[dict(STATIC)[name]](
                    "checker",
                    {"system": name, "rows": [{"doc": r["premise"], "claim": r["claim"]} for r in inputs.everything]},
                )
            except rivals.NotRun as error:
                value |= rivals.not_run(name, error)
            else:
                value |= {"preds": reply["preds"], "meta": reply["meta"]}
        else:
            train_rows = inputs.train_rows(cli)
            provenance.stage("fetch-base")
            try:
                base = fetch_base(work)
            except memcap.OverBudget:
                raise
            except RuntimeError as error:
                value |= {"status": "not run (error)", "detail": f"the base checker did not download: {error}"[:200]}
                return
            provenance.stage("rival", len(inputs.everything))
            request: dict[str, Any] = {"method": dict(LEARNED)[name], "train": train_rows, "eval": inputs.everything}
            request |= {"base": str(base), "seed": 0}
            if smoke:
                request |= {"epochs": 1, "iterations": 1, "train": inputs.exercise}
            try:
                reply = runners["finetune"]("finetune", request)
            except rivals.NotRun as error:
                value |= rivals.not_run(name, error)
            else:
                value |= {"preds": reply["preds"], "meta": reply["meta"]}
    value.pop("name", None)


def finish_shard(
    out: Path, name: str, value: dict[str, Any], provenance: common.Provenance, text: devtext.Text | None
) -> dict[str, Any]:
    value["provenance"] = provenance.finish()
    common.write_json(shard_path(out, name), value)
    if text is not None:
        devtext.guard(out, text)
    return value


def learned_mode(
    binary: str, base: Path, work: Path, train_rows: list[Row], smoke: bool, mode: str, tier: str = "lite"
) -> tuple[str | None, dict[str, Any]]:
    data = jsonl(work / "trusted.jsonl", train_rows)
    pack, fisher = os.environ.get("CAPEVAL_REHEARSAL_PACK"), os.environ.get("CAPEVAL_FISHER")
    if smoke and not pack:
        pack = str(jsonl(work / "pack.jsonl", train_rows[:16]))
    folder, report = work / f"capeval-{mode}", work / f"{mode}.json"
    start = ["--base", str(base)] if tier == "lite" else ["--tier", tier]
    args = ["train", *start, "--data", str(data), "--mode", mode, "--pack", str(pack)]
    args += ["--out", str(folder), "--report", str(report)]
    args += ["--fisher", fisher] if fisher else []
    args += ["--allow-ineligible", "--epochs", "1"] if smoke else []
    watch = memcap.Watch()
    done = cli_train(args)
    if watch.over(done.returncode) or (done.returncode != 0 and rivals.classify(done.stderr) == "budget"):
        raise memcap.TrainingKilled(f"{mode} training or export ran out of memory: it fails the laptop limit")
    if done.returncode != 0:
        return None, {"mode": mode, "error": rivals.last_message(done.stderr)}
    found = json.loads(report.read_text(encoding="utf-8"))
    backend_record = json.loads((folder / "backend.json").read_text(encoding="utf-8"))
    gated = gate.run(binary, f"onnx:{folder}")
    passed = bool(gated["floor_sets_passed"])
    record = {
        "mode": mode,
        "floor_sets_passed": passed,
        "g1": gated["g1"],
        "g2": gated["g2"],
        "parity": found.get("parity"),
        "quantized": backend_record["export"]["quantized"],
        "peak_rss_any_stage_bytes": found.get("peak_rss_any_stage_bytes"),
    }
    if tier != "lite":
        record |= {
            "tier": tier,
            "accelerator": backend_record["trained_on"]["accelerator"],
            "fingerprint": backend_record["fingerprint"],
        }
    return (f"onnx:{folder}" if passed else None), record


def lumen_choice(found: dict[str, dict[str, Any]], smoke: bool) -> tuple[list[int] | None, str, list[dict[str, Any]]]:
    tried: list[dict[str, Any]] = []
    for name in LUMEN_SHARDS[:1] if smoke else LUMEN_SHARDS:
        record = found[name]["tried"]
        tried.append(record)
        if record.get("floor_sets_passed"):
            return found[name]["preds"], record["mode"], tried
    return None, "shipped", tried


def missing_shards(found: dict[str, dict[str, Any]], wanted: Sequence[str]) -> list[str]:
    return [name for name in wanted if name not in found]


def combine_shards(out: Path, smoke: bool, tier: str = "lite") -> dict[str, Any]:
    provenance = common.Provenance("adapter", (), smoke)
    wanted = shards_for(smoke)
    found = {name: common.read_json(shard_path(out, name)) for name in wanted if shard_path(out, name).exists()}
    for name, value in found.items():
        if value.get("smoke") != smoke:
            raise RuntimeError(f"adapter shard {name} has smoke={value.get('smoke')}, the combine has smoke={smoke}")
        if common.tier_of(value) != tier:
            raise RuntimeError(f"adapter shard {name} is of tier {common.tier_of(value)}, the combine is of {tier}")
    blocks = [v["blocked"] for v in found.values() if "blocked" in v]
    blocked = next((b for b in blocks if len(b) > 2), blocks[0] if blocks else None)
    if blocked is not None:
        return compare.write(
            out,
            "adapter",
            [
                compare.blocked(i, blocked[0], blocked[1], stage=blocked[2] if len(blocked) > 2 else None)
                for i in ("H-G", "H-J")
            ],
            provenance,
        )
    needed = [name for name in (*(LUMEN_SHARDS[:1] if smoke else LUMEN_SHARDS), "shipped") if name not in found]
    if needed:
        detail = (
            f"the adapter shards {', '.join(needed)} wrote no result: "
            "they hit their job timeout or failed (see their job logs)"
        )
        return compare.write(out, "adapter", [compare.blocked(i, "budget", detail) for i in ("H-G", "H-J")], provenance)
    if "preds" not in found["shipped"]:
        detail = f"the shipped checker shard did not finish: {found['shipped'].get('detail', '')}"
        return compare.write(out, "adapter", [compare.blocked(i, "error", detail) for i in ("H-G", "H-J")], provenance)
    provenance.stage("score")
    inputs = Inputs(out, smoke, None)
    names, size, floors = inputs.names, inputs.size, inputs.floors
    shipped = found["shipped"]["preds"]
    lumen_found_preds, mode, tried = lumen_choice(found, smoke)
    lumen_preds = shipped if lumen_found_preds is None else lumen_found_preds
    _, shipped_right = safe_on_floors(shipped[size:], floors, 0)

    def units(preds: Sequence[int]) -> dict[str, list[float]]:
        by_subset: dict[str, list[float]] = {name: [] for name in names}
        for claim, pred in zip(inputs.eval_claims, preds[:size], strict=True):
            by_subset[claim.subset].append(code(names.index(claim.subset), claim.label, pred))
        return {k: v for k, v in by_subset.items() if v}

    def scored(units_found: dict[str, list[float]]) -> float:
        return bacc_of([v for values in units_found.values() for v in values])

    arms: list[dict[str, Any]] = []

    def add(name: str, preds: Sequence[int], meta: dict[str, Any]) -> None:
        safe, right = safe_on_floors(preds[size:], floors, shipped_right["human"])
        units_found = units(preds)
        arms.append(
            {
                "name": name,
                "status": "ok",
                "value": scored(units_found),
                "safe": safe,
                "floors": right,
                "units": units_found,
            }
            | meta
        )

    add("shipped", shipped, {"static": True})
    for name, static in [*((n, True) for n, _ in STATIC), *((n, False) for n, _ in LEARNED)]:
        part = found.get(name)
        if part is None:
            arms.append(
                {
                    "name": name,
                    "status": "not run (budget)",
                    "detail": "its shard wrote no result: it hit its job timeout or failed (see its job log)",
                }
                | {"static": static}
            )
        elif "preds" not in part:
            arms.append({"name": name, "status": part["status"], "detail": part.get("detail", "")} | {"static": static})
        else:
            add(name, part["preds"], {"static": static, "meta": part["meta"]})
    lumen_found = units(lumen_preds)
    lumen_safe, lumen_right = safe_on_floors(lumen_preds[size:], floors, shipped_right["human"])
    lumen = {"value": scored(lumen_found), "safe": lumen_safe, "floors": lumen_right, "mode": mode}

    def strata(best: Any) -> dict[str, list[stats.Unit]]:
        return {k: list(zip(v, best["units"][k], strict=True)) for k, v in lumen_found.items()}

    first_lumen = found[LUMEN_SHARDS[0]]
    secondary = {
        "trusted_labels": first_lumen.get("trusted_labels", 0),
        "modes_tried": tried,
        "ragtruth_fit_risk": "not evaluated",
        "text": "synthetic" if smoke else "AggreFact dev",
        "shard_seconds": {k: v["provenance"]["wall_seconds"] for k, v in found.items()},
    }
    notes = ["The gates have no G4 at this version; the first mode that passes the floor sets is taken."]
    if smoke:
        notes.append("Smoke only: the trained arms are fed a few gold-labelled rows to prove they run.")
    results = []
    for identifier, chosen in (("H-G", arms), ("H-J", [a for a in arms if a["static"]])):
        results.append(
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
    return compare.write(out, "adapter", results, provenance)


def run(binary: str, out: Path, smoke: bool, rival: dict[str, rivals.Rival] | None = None) -> dict[str, Any]:
    for name in shards_for(smoke):
        shard(name, binary, out, smoke, rival)
    return combine_shards(out, smoke)

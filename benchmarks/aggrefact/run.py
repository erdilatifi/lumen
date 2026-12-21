import argparse
import json
import os
import platform
import random
import re
import sys
import time
from collections.abc import Callable
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any, Protocol

sys.path.insert(0, str(Path(__file__).resolve().parent))

import absence
import atoms
import cascade
import cover

DATASET = {
    "repo": "lytang/LLM-AggreFact",
    "revision": "981dfd0bd8e58e7238a9ab92b2e6ea44bce918e4",
    "license": "cc-by-nd-4.0",
}
SPLIT_FILE = "data/{split}-00000-of-00001.parquet"
SPLITS = ("dev", "test")
SHARD_FORMAT = "lumen-aggrefact-shard/1"
NAMED = re.compile(r"\d|(?<=[^.!?\s] )[A-Z][A-Za-z]")
HHEM = {"repo": "vectara/hallucination_evaluation_model", "revision": "de9a5e6ba9ba49531a022dba17e35ffeb2a6fad8"}
MINICHECK = {
    "minicheck-roberta": ("roberta-large", "lytang/MiniCheck-RoBERTa-Large", "mit"),
    "minicheck-flan-t5": ("flan-t5-large", "lytang/MiniCheck-Flan-T5-Large", "mit"),
}
THRESHOLD = 0.5
LUMEN_TIMEOUT_SECONDS = 900.0
OVERHEAD_CALLS = 21
MEMORY_CAP_BYTES = 13 * 1024**3


@dataclass(frozen=True)
class Verdict:
    pred: int
    score: float | None
    verdicts: list[str] | None = None
    sentences: list[dict[str, Any]] | None = None
    signals: dict[str, float] | None = None
    signal_ms: dict[str, float] | None = None
    atoms: list[dict[str, float]] | None = None
    local: int | None = None
    judge: int | None = None


class System(Protocol):
    meta: dict[str, Any]

    def check(self, doc: str, claim: str) -> Verdict: ...


class Lumen:
    def __init__(self, system: str = "lumen") -> None:
        import lumen_verify

        self.module = lumen_verify
        self.signals_on = True
        spec, _, assurance = system.partition("@")[2].partition(":")
        ref, _, backend = spec.partition("+")
        self.assurance = assurance or "standard"
        built = f"built from {ref} at {os.environ.get('LUMEN_COMMIT', 'unknown')}" if ref else "as shipped"
        if backend:
            built += f" with backend {backend}"
        self.meta = {
            "name": f"Lumen verifier ({built}, assurance {self.assurance})",
            "license": "Apache-2.0",
            "assurance": self.assurance,
        }
        report = lumen_verify.check("The cache is flushed.", ["The cache is flushed."], timeout=LUMEN_TIMEOUT_SECONDS)
        self.meta["verifier"] = report["verifier"]
        self.meta["package"] = importlib_version("lumen-verify")
        overhead = []
        for _ in range(OVERHEAD_CALLS):
            started = time.perf_counter()
            lumen_verify.check("The cache is flushed.", ["The cache is flushed."], timeout=LUMEN_TIMEOUT_SECONDS)
            overhead.append((time.perf_counter() - started) * 1000)
        self.meta["call_overhead_ms_p50"] = round(sorted(overhead)[OVERHEAD_CALLS // 2], 2)
        if backend:
            self.meta["backend"] = backend
        if ref:
            self.meta["ref"] = ref
            self.meta["commit"] = os.environ.get("LUMEN_COMMIT", "unknown")

    def report(self, claim: str, doc: str) -> dict[str, Any]:
        sidecar = getattr(self.module, "_sidecar", None)
        if self.signals_on and sidecar is not None:
            request = {
                "format": sidecar.FORMAT,
                "answer": claim,
                "passages": sidecar._passages([doc]),
                "options": {"assurance": self.assurance, "signals": True},
            }
            try:
                with sidecar._lock:
                    return sidecar._ask(request, LUMEN_TIMEOUT_SECONDS)
            except self.module.VerifyError:
                self.signals_on = False
        return self.module.check(claim, [doc], assurance=self.assurance, timeout=LUMEN_TIMEOUT_SECONDS)

    def check(self, doc: str, claim: str) -> Verdict:
        report = self.report(claim, doc)
        sentences = report["sentences"]
        self.sentences = sentences
        verdicts = [s["verdict"] for s in sentences]
        scores = [s["probability"] if s.get("probability") is not None else s["score"] for s in sentences]
        return Verdict(
            int(bool(sentences) and all(v == "supported" for v in verdicts)),
            min(scores, default=0.0),
            verdicts,
            [
                {
                    "verdict": s["verdict"],
                    "score": s["score"],
                    "reasons": s.get("reasons", []),
                    "evidence_scores": [e["score"] for e in s.get("evidence", [])],
                    "probability": s.get("probability"),
                    "signals": s.get("signals"),
                }
                for s in sentences
            ],
        )


Signal = Callable[["Probe", str, str], float | dict[str, float]]
SIGNALS: dict[str, Signal] = {
    "novel_number": lambda probe, doc, claim: absence.novel_number(doc, claim),
    "novel_name": lambda probe, doc, claim: absence.novel_name(doc, claim),
    "novel_mass": lambda probe, doc, claim: absence.novel_mass(doc, claim, probe.idf),
    "cover_score": lambda probe, doc, claim: probe.cover(doc, claim),
    "gated_score": lambda probe, doc, claim: probe.gated_cover(doc, claim),
    "atom_score": lambda probe, doc, claim: probe.atomise(doc, claim),
}


class Probe(Lumen):
    def __init__(self, system: str = "probe", signals: dict[str, Signal] | None = None) -> None:
        super().__init__(system)
        self.signals = SIGNALS if signals is None else signals
        self.meta["name"] = "Probe of " + self.meta["name"]
        self.meta["signals"] = sorted(self.signals)
        self.idf = absence.document_idf([])

    def prepare(self, docs: list[str]) -> None:
        self.idf = absence.document_idf(docs)

    def nli(self, claim: str, premise: str) -> tuple[float, bool]:
        report = self.module.check(claim, [premise], assurance=self.assurance, timeout=LUMEN_TIMEOUT_SECONDS)
        sentences = report["sentences"]
        scores = [s["probability"] if s.get("probability") is not None else s["score"] for s in sentences]
        supported = bool(sentences) and all(s["verdict"] == "supported" for s in sentences)
        return float(min(scores, default=0.0)), supported

    def cover(self, doc: str, claim: str) -> dict[str, float]:
        premise = cover.premise(doc, claim, self.idf)
        score, supported = self.nli(claim, premise) if premise else (0.0, False)
        return {"cover_score": score, "cover_supported": float(supported)}

    def gated_cover(self, doc: str, claim: str) -> dict[str, float]:
        scores, passed, calls = [], [], 0
        for sentence in self.sentences:
            score = sentence["probability"] if sentence.get("probability") is not None else sentence["score"]
            supported = sentence["verdict"] == "supported"
            if cover.spread(doc, sentence["text"]):
                premise = cover.premise(doc, sentence["text"], self.idf)
                if premise:
                    covered, covered_supported = self.nli(sentence["text"], premise)
                    score, supported, calls = max(score, covered), supported or covered_supported, calls + 1
            scores.append(score)
            passed.append(supported)
        return {
            "gated_score": float(min(scores, default=0.0)),
            "gated_supported": float(bool(passed) and all(passed)),
            "gated_calls": float(calls),
        }

    def atomise(self, doc: str, claim: str) -> dict[str, float]:
        parts = atoms.atoms([s["text"] for s in self.sentences])
        sentence_scores = [s["probability"] if s.get("probability") is not None else s["score"] for s in self.sentences]
        score = float(min(sentence_scores, default=0.0))
        if 1 < len(parts) <= atoms.ATOM_CAP:
            rows = []
            for part in parts:
                started = time.perf_counter()
                p, supported = self.nli(part, doc)
                ms = round((time.perf_counter() - started) * 1000, 2)
                premise = cover.premise(doc, part, self.idf)
                covered = self.nli(part, premise)[0] if premise else 0.0
                rows.append({"p": p, "supported": float(supported), "ms": ms, "cover": covered})
            self.atom_rows = rows
            score = min(row["p"] for row in rows)
        return {"atom_score": score, "atom_m": float(len(parts))}

    def check(self, doc: str, claim: str) -> Verdict:
        self.atom_rows = None
        base = super().check(doc, claim)
        signals: dict[str, float] = {}
        signal_ms: dict[str, float] = {}
        for name, signal in self.signals.items():
            started = time.perf_counter()
            value = signal(self, doc, claim)
            signal_ms[name] = round((time.perf_counter() - started) * 1000, 2)
            signals.update(value if isinstance(value, dict) else {name: float(value)})
        return replace(base, signals=signals, signal_ms=signal_ms, atoms=self.atom_rows)


class Cascade(Probe):
    def __init__(
        self,
        system: str = "probe@+cascade",
        signals: dict[str, Signal] | None = None,
        judge: cascade.Judge | None = None,
        thresholds: Path | None = None,
    ) -> None:
        super().__init__(system, signals)
        path = thresholds or Path(os.environ[cascade.THRESHOLDS_ENV])
        self.frozen = cascade.frozen(path)
        self.judge = judge or cascade.sidecar_judge(os.environ[cascade.JUDGE_CONFIGS_ENV], LUMEN_TIMEOUT_SECONDS)
        self.meta["thresholds"] = path.name

    def check(self, doc: str, claim: str) -> Verdict:
        base = super().check(doc, claim)
        record = {"claim_words": len(claim.split()), "claim_named": names_a_value(claim)}
        entry = {"pred": base.pred, "score": base.score, "sentences": base.sentences, "signals": base.signals}
        local = cascade.local_decision(self.frozen, record, entry)
        if local != cascade.UNDECIDED:
            return replace(base, local=local)
        return replace(base, local=local, judge=self.judge(doc, claim))


class Hhem:
    def __init__(self) -> None:
        import torch
        from transformers import AutoModelForSequenceClassification

        self.torch = torch
        self.model = AutoModelForSequenceClassification.from_pretrained(
            HHEM["repo"], revision=HHEM["revision"], trust_remote_code=True
        ).eval()
        self.meta = {"name": "Vectara HHEM-2.1-Open", "license": "apache-2.0", **HHEM}

    def check(self, doc: str, claim: str) -> Verdict:
        with self.torch.inference_mode():
            score = float(self.model.predict([(doc, claim)])[0])
        return Verdict(int(score >= THRESHOLD), score)


class MiniCheck:
    def __init__(self, system: str) -> None:
        from huggingface_hub import model_info
        from minicheck.minicheck import MiniCheck as Scorer

        name, repo, license_id = MINICHECK[system]
        self.scorer = Scorer(model_name=name, cache_dir=str(Path("ckpts").resolve()))
        self.meta = {
            "name": f"MiniCheck {name}",
            "license": license_id,
            "repo": repo,
            "revision": model_info(repo).sha,
        }

    def check(self, doc: str, claim: str) -> Verdict:
        pred, probability, _, _ = self.scorer.score(docs=[doc], claims=[claim])
        return Verdict(int(pred[0]), float(probability[0]))


def importlib_version(package: str) -> str:
    from importlib.metadata import version

    return version(package)


def build(names: list[str]) -> dict[str, System]:
    makers: dict[str, Any] = {
        "lumen": Lumen,
        "hhem": Hhem,
        "minicheck-roberta": lambda: MiniCheck("minicheck-roberta"),
        "minicheck-flan-t5": lambda: MiniCheck("minicheck-flan-t5"),
    }
    built: dict[str, System] = {}
    for name in names:
        if name.startswith("lumen@"):
            built[name] = Lumen(name)
        elif name.startswith("probe@") and name.partition(":")[0].endswith("+cascade"):
            built[name] = Cascade(name)
        elif name.startswith("probe@"):
            built[name] = Probe(name)
        else:
            built[name] = makers[name]()
    return built


def hardware() -> str:
    cpu = platform.processor() or platform.machine()
    try:
        cpu = next(line.split(":", 1)[1].strip() for line in open("/proc/cpuinfo") if line.startswith("model name"))
        memory = next(int(line.split()[1]) // 1024 for line in open("/proc/meminfo") if line.startswith("MemTotal"))
    except (OSError, StopIteration):
        memory = 0
    image = os.environ.get("ImageVersion", "")
    return f"{platform.platform()}, {cpu}, {os.cpu_count()} logical CPUs, {memory} MB RAM, runner image {image}".strip()


def load_subset(subset: str, split: str, token: str | None) -> list[dict[str, Any]]:
    import pandas
    from huggingface_hub import hf_hub_download

    path = hf_hub_download(
        DATASET["repo"], SPLIT_FILE.format(split=split), repo_type="dataset", revision=DATASET["revision"], token=token
    )
    frame = pandas.read_parquet(path)
    rows: list[dict[str, Any]] = frame[frame["dataset"] == subset][["doc", "claim", "label"]].to_dict("records")
    if not rows:
        print(f"subset {subset!r} is not in the {split} split: {sorted(frame['dataset'].unique())}", flush=True)
    return rows


def sample(rows: list[dict[str, Any]], limit: int, seed: int) -> list[int]:
    order = list(range(len(rows)))
    random.Random(seed).shuffle(order)
    return order[:limit] if limit else order


def listed(rows: list[dict[str, Any]], subset: str, spec: str) -> list[int]:
    path, _, sides = spec.rpartition(":")
    sets = json.loads(Path(path).read_text(encoding="utf-8"))
    pairs = sorted({(int(i), int(y)) for side in sides.split(",") for i, y in sets[side].get(subset, [])})
    wrong = [i for i, y in pairs if int(rows[i]["label"]) != y]
    if wrong:
        raise SystemExit(f"{subset}: {len(wrong)} listed labels differ from the split")
    return [i for i, _ in pairs]


def peak_rss_mb() -> int:
    import resource

    return (resource.getrusage(resource.RUSAGE_SELF).ru_maxrss + children_peak_kb()) // 1024


def children_peak_kb() -> int:
    peak = 0
    for child in Path(f"/proc/{os.getpid()}/task/{os.getpid()}/children").read_text().split():
        status = Path(f"/proc/{child}/status").read_text().splitlines()
        peak += next((int(line.split()[1]) for line in status if line.startswith("VmHWM")), 0)
    return peak


def names_a_value(claim: str) -> bool:
    return NAMED.search(claim) is not None


def score_claim(systems: dict[str, System], row: dict[str, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for name, system in systems.items():
        started = time.perf_counter()
        error = None
        try:
            verdict = system.check(row["doc"], row["claim"])
        except Exception as failure:
            verdict = Verdict(0, None)
            error = type(failure).__name__
        entry: dict[str, Any] = {
            "pred": verdict.pred,
            "score": verdict.score,
            "ms": round((time.perf_counter() - started) * 1000, 2),
            "error": error,
        }
        if verdict.verdicts is not None:
            entry["verdicts"] = verdict.verdicts
        if verdict.sentences is not None:
            entry["sentences"] = verdict.sentences
        if verdict.signals is not None:
            entry["signals"] = verdict.signals
        if verdict.signal_ms is not None:
            entry["signal_ms"] = verdict.signal_ms
        if verdict.atoms is not None:
            entry["atoms"] = verdict.atoms
        if verdict.local is not None:
            entry["local"] = verdict.local
        if verdict.judge is not None:
            entry["judge"] = verdict.judge
        out[name] = entry
    return out


def run(args: argparse.Namespace) -> None:
    import resource

    resource.setrlimit(resource.RLIMIT_DATA, (MEMORY_CAP_BYTES, MEMORY_CAP_BYTES))
    rows = load_subset(args.subset, args.split, os.environ.get("HF_TOKEN"))
    order = listed(rows, args.subset, args.indices) if args.indices else sample(rows, args.max_per_subset, args.seed)
    chosen = order[args.chunk :: args.chunks]
    systems = build(args.systems) if rows else {}
    for system in systems.values():
        if isinstance(system, Probe):
            system.prepare([row["doc"] for row in rows])
    deadline = time.monotonic() + args.time_budget_minutes * 60
    records = []
    for index in chosen:
        if time.monotonic() > deadline:
            break
        row = rows[index]
        records.append(
            {
                "i": index,
                "label": int(row["label"]),
                "doc_chars": len(row["doc"]),
                "claim_chars": len(row["claim"]),
                "claim_words": len(row["claim"].split()),
                "claim_named": names_a_value(row["claim"]),
                "systems": score_claim(systems, row),
            }
        )
        if len(records) % 25 == 0:
            print(f"{args.subset}: {len(records)} of {len(chosen)}, peak RSS {peak_rss_mb()} MB", flush=True)
    shard = {
        "format": SHARD_FORMAT,
        "dataset": DATASET,
        "split": args.split,
        "seed": args.seed,
        "subset": args.subset,
        "n_test": len(rows),
        "run": {
            "id": os.environ.get("GITHUB_RUN_ID", "local"),
            "commit": os.environ.get("GITHUB_SHA", "local"),
            "hardware": hardware(),
            "max_per_subset": args.max_per_subset,
            "indices": args.indices,
            "time_budget_minutes": args.time_budget_minutes,
            "peak_rss_mb": peak_rss_mb(),
            "checker_peak_rss_mb": children_peak_kb() // 1024,
        },
        "systems": {name: system.meta for name, system in systems.items()},
        "records": records,
    }
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / f"{args.subset}.{re.sub(r'[^A-Za-z0-9._-]', '_', '-'.join(args.systems))}.{args.chunk}.json").write_text(
        json.dumps(shard) + "\n", encoding="utf-8"
    )
    print(f"{args.subset}: wrote {len(records)} records, peak RSS {peak_rss_mb()} MB", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Score one LLM-AggreFact subset with every system")
    parser.add_argument("--subset", required=True)
    parser.add_argument("--split", choices=SPLITS, default="test")
    parser.add_argument("--systems", nargs="+", default=["lumen", "hhem", "minicheck-roberta", "minicheck-flan-t5"])
    parser.add_argument("--max-per-subset", type=int, default=0, help="0 scores every claim")
    parser.add_argument("--seed", type=int, default=0)
    parser.add_argument("--chunk", type=int, default=0)
    parser.add_argument("--chunks", type=int, default=1)
    parser.add_argument("--indices", default="", help="score only the claims of a sets file, as path:side[,side]")
    parser.add_argument("--time-budget-minutes", type=float, default=300)
    parser.add_argument("--out", required=True)
    run(parser.parse_args())


if __name__ == "__main__":
    sys.exit(main())

import argparse
import json
import os
import re
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))

import absence
import atoms
import cover
import cover_swaps
import run

PREMISES = 3
WINDOWS = 2
WINDOW_CHARS = 600
WINDOW_BELOW = 0.75
CHUNK_CHARS = 1500
MAX_CHUNKS = 16
CHUNKS_KEPT = 2
CHUNK_TOKENS = 400
SHORTEST_PREMISE = 12
SUPPORTED = 0.5
RECORD_MARGIN = 0.45
VARIANTS = ("closest3", "closest3-gated", "chunks400", "embed3")
BASE = "closest3"
QUERY_PREFIX = "Represent this sentence for searching relevant passages: "
HUMAN = run.Path(__file__).resolve().parents[2] / "benchmarks" / "labels" / "claims-human-adjudicated.jsonl"
STOPWORDS = frozenset(
    (
        "the and for are but not you all any can had her was one our out has have this that with they from what "
        "when which will would there their been were than then them these those into also only such some each "
        "other more most very just about over your does how why who use used using its may must should could "
        "where here able being both same"
    ).split()
)
WORD = re.compile(r"\w+")

Scorer = Callable[[str, list[str]], list[float]]
Embed = Callable[[list[str]], Any]


def content_words(text: str) -> list[str]:
    return [w for w in (m.lower() for m in WORD.findall(text)) if len(w) > 2 and w not in STOPWORDS]


def overlap(claim: str, premise: str) -> float:
    words = content_words(claim)
    if not words:
        return 0.0
    held = set(content_words(premise))
    return sum(w in held for w in words) / len(words)


def sentences(doc: str) -> list[str]:
    return [s for s in cover.sentences(doc) if len(s) >= SHORTEST_PREMISE]


def closest(claim: str, premises: list[str], n: int) -> list[str]:
    return sorted(premises, key=lambda p: -overlap(claim, p))[:n]


def windows(parts: list[str]) -> list[str]:
    out = []
    for i, window in enumerate(parts):
        for following in parts[i + 1 :]:
            if len(window) + len(following) >= WINDOW_CHARS:
                break
            window = f"{window} {following}"
            out.append(window)
    return out


def spans(parts: list[str]) -> list[str]:
    out: list[str] = []
    start = 0
    while start < len(parts):
        chunk, end, stride = parts[start], start + 1, None
        while end < len(parts) and len(chunk) + 1 + len(parts[end]) <= CHUNK_CHARS:
            if stride is None and len(chunk) >= CHUNK_CHARS // 2:
                stride = end
            chunk = f"{chunk} {parts[end]}"
            end += 1
        out.append(chunk)
        if end >= len(parts):
            break
        start = stride or end
    return out


def token_chunks(parts: list[str], count: Callable[[str], int], limit: int = CHUNK_TOKENS) -> list[str]:
    out: list[str] = []
    held: list[str] = []
    used = 0
    for part in parts:
        size = count(part)
        if held and used + size > limit:
            out.append(" ".join(held))
            held, used = [], 0
        held.append(part)
        used += size
    if held:
        out.append(" ".join(held))
    return out


class Selector:
    def __init__(
        self,
        variant: str,
        score: Scorer,
        margin: float,
        count: Callable[[str], int] | None = None,
        embed: Embed | None = None,
    ) -> None:
        if variant not in VARIANTS:
            raise ValueError(f"unknown variant {variant}")
        if variant == "embed3" and embed is None:
            raise ValueError("embed3 needs an embedder")
        if variant == "chunks400" and count is None:
            raise ValueError("chunks400 needs the backend tokenizer")
        self.variant, self.score, self.margin = variant, score, margin
        self.count, self.embed = count, embed
        self.cache: dict[str, Any] = {}

    def parts(self, doc: str) -> dict[str, Any]:
        if self.cache.get("doc") != doc:
            found = sentences(doc) or [" ".join(doc.split())]
            self.cache = {"doc": doc, "parts": found}
            if self.variant == "chunks400":
                self.cache["chunks"] = token_chunks(found, self.count)
            if self.variant == "embed3":
                self.cache["vectors"] = self.embed(found)
        return self.cache

    def scored(self, doc: str, claim: str) -> list[float]:
        cache = self.parts(doc)
        parts = cache["parts"]
        if self.variant == "chunks400":
            return self.score(claim, cache["chunks"])
        if self.variant == "embed3":
            similar = cache["vectors"] @ self.embed([QUERY_PREFIX + claim])[0]
            order = sorted(range(len(parts)), key=lambda i: -float(similar[i]))[:PREMISES]
            return self.score(claim, [parts[i] for i in order])
        candidates = closest(claim, parts, PREMISES)
        scores = list(self.score(claim, candidates))
        if self.variant == BASE:
            return scores
        spread = bool(candidates) and overlap(claim, candidates[0]) < WINDOW_BELOW
        if spread and all(s < SUPPORTED for s in scores):
            joined = closest(claim, windows(parts), WINDOWS)
            scores += self.score(claim, joined)
            candidates = candidates + joined
        if spread and all(s < SUPPORTED + self.margin for s in scores):
            fresh = [c for c in spans(parts) if c not in candidates]
            read = self.score(claim, closest(claim, fresh, MAX_CHUNKS))
            scores += sorted(read, reverse=True)[:CHUNKS_KEPT]
            joined_cover = cover.premise(doc, claim, absence.document_idf(parts))
            if joined_cover and joined_cover not in candidates:
                scores += self.score(claim, [joined_cover])
        return scores

    def best(self, doc: str, claim: str) -> float:
        return float(max(self.scored(doc, claim), default=0.0))


def sentence_record(score: float) -> dict[str, Any]:
    if score >= SUPPORTED + RECORD_MARGIN:
        verdict, reasons = "supported", []
    elif score >= SUPPORTED:
        verdict, reasons = "uncertain", ["low_margin"]
    else:
        verdict, reasons = "unsupported", []
    return {"verdict": verdict, "score": score, "reasons": reasons, "evidence_scores": [score]}


def entry(selector: Selector, doc: str, claim: str) -> dict[str, Any]:
    scores = [selector.best(doc, part) for part in cover.sentences(claim)]
    return {
        "pred": int(bool(scores) and all(s >= SUPPORTED + selector.margin for s in scores)),
        "score": min(scores, default=0.0),
        "sentences": [sentence_record(s) for s in scores],
    }


def signals(selector: Selector, doc: str, claim: str, idf: tuple[dict[str, float], float]) -> dict[str, float]:
    local = absence.document_idf(sentences(doc))
    premise = cover.premise(doc, claim, local)
    pieces = atoms.atoms(cover.sentences(claim))
    atomised = (
        min(selector.best(doc, p) for p in pieces)
        if 1 < len(pieces) <= atoms.ATOM_CAP
        else min((selector.best(doc, p) for p in cover.sentences(claim)), default=0.0)
    )
    return {
        "novel_number": float(absence.novel_number(doc, claim)),
        "novel_name": float(absence.novel_name(doc, claim)),
        "novel_mass": float(absence.novel_mass(doc, claim, idf)),
        "local_novel_mass": float(absence.novel_mass(doc, claim, local)),
        "cover_score": float(selector.score(claim, [premise])[0]) if premise else 0.0,
        "atom_score": float(atomised),
    }


class Backend:
    def __init__(self, directory: Path, threads: int = 2) -> None:
        import onnxruntime
        from tokenizers import Tokenizer

        self.record = json.loads((directory / "backend.json").read_text(encoding="utf-8"))
        if self.record.get("output", "sequence") != "sequence":
            raise SystemExit(f"{self.record['name']}: only sequence-classification backends are scored here")
        self.tokenizer = Tokenizer.from_file(str(directory / "tokenizer.json"))
        self.tokenizer.no_padding()
        self.counter = Tokenizer.from_file(str(directory / "tokenizer.json"))
        self.counter.no_padding()
        self.counter.no_truncation()
        self.tokenizer.enable_truncation(self.record.get("max_tokens", 512), strategy="longest_first")
        options = onnxruntime.SessionOptions()
        options.intra_op_num_threads = threads
        self.session = onnxruntime.InferenceSession(str(directory / "model.onnx"), options)
        self.inputs = [i.name for i in self.session.get_inputs()]

    def count(self, text: str) -> int:
        return len(self.counter.encode(text, add_special_tokens=False).ids)

    def encode(self, claim: str, premise: str) -> Any:
        template = self.record.get("template")

        def framed(text: str) -> tuple[str, ...]:
            return (template.replace("{premise}", text).replace("{claim}", claim),) if template else (text, claim)

        room = max(self.record.get("max_tokens", 512) - len(self.counter.encode(*framed("")).ids), 32)
        offsets = self.counter.encode(premise, add_special_tokens=False).offsets
        if len(offsets) > room:
            premise = premise[: offsets[room - 1][1]]
        return self.tokenizer.encode(*framed(premise))

    def one(self, claim: str, premise: str) -> float:
        import numpy as np

        encoding = self.encode(claim, premise)
        values = {
            "input_ids": encoding.ids,
            "attention_mask": encoding.attention_mask,
            "token_type_ids": encoding.type_ids,
        }
        feed = {name: np.array([values[name]], dtype=np.int64) for name in self.inputs}
        logits = self.session.run(None, feed)[0][0]
        exp = np.exp(logits - logits.max())
        return float(exp[self.record["supported_index"]] / exp.sum())

    def __call__(self, claim: str, premises: list[str]) -> list[float]:
        return [self.one(claim, premise) for premise in premises]


class Embedder:
    def __init__(self, directory: Path, threads: int = 2) -> None:
        import onnxruntime
        from tokenizers import Tokenizer

        self.tokenizer = Tokenizer.from_file(str(directory / "tokenizer.json"))
        self.tokenizer.no_padding()
        self.tokenizer.enable_truncation(512)
        options = onnxruntime.SessionOptions()
        options.intra_op_num_threads = threads
        self.session = onnxruntime.InferenceSession(str(directory / "model.onnx"), options)
        self.inputs = [i.name for i in self.session.get_inputs()]

    def __call__(self, texts: list[str]) -> Any:
        import numpy as np

        out = []
        for text in texts:
            encoding = self.tokenizer.encode(text)
            values = {
                "input_ids": encoding.ids,
                "attention_mask": encoding.attention_mask,
                "token_type_ids": encoding.type_ids,
            }
            feed = {name: np.array([values[name]], dtype=np.int64) for name in self.inputs}
            hidden = self.session.run(None, feed)[0][0]
            vector = hidden[0] if hidden.ndim == 2 else hidden
            out.append(vector / np.linalg.norm(vector))
        return np.array(out)


def selectors(args: argparse.Namespace) -> tuple[dict[str, Selector], Any]:
    backend = Backend(Path(args.backend), args.threads)
    margin = args.margin if args.margin is not None else backend.record["margin"]
    if margin > RECORD_MARGIN:
        raise SystemExit(f"margin {margin} is above the recorded {RECORD_MARGIN}, so it could not be replayed")
    embed = Embedder(Path(args.embedder), args.threads) if args.embedder else None
    built = {v: Selector(v, backend, margin, backend.count, embed) for v in args.variants}
    meta = {
        v: {"name": f"{backend.record['name']} {v}", "backend": backend.record["name"], "margin": margin} for v in built
    }
    return built, meta


def score_rows(
    built: dict[str, Any], doc: str, claim: str, idf: tuple[dict[str, float], float] | None
) -> dict[str, dict[str, Any]]:
    out = {}
    for name, selector in built.items():
        started = time.perf_counter()
        try:
            found = {**entry(selector, doc, claim), "error": None}
        except Exception as failure:
            found = {"pred": 0, "score": None, "sentences": [], "error": type(failure).__name__}
        found["ms"] = round((time.perf_counter() - started) * 1000, 2)
        if idf is not None and not found["error"]:
            found["signals"] = signals(selector, doc, claim, idf)
        out[name] = found
    return out


def shard(args: argparse.Namespace) -> None:
    rows = run.load_subset(args.subset, "dev", os.environ.get("HF_TOKEN"))
    built, meta = selectors(args)
    chosen = run.sample(rows, args.max_per_subset, args.seed)[args.chunk :: args.chunks]
    idf = absence.document_idf([row["doc"] for row in rows]) if args.signals else None
    records = [
        {
            "i": index,
            "label": int(rows[index]["label"]),
            "doc_chars": len(rows[index]["doc"]),
            "claim_chars": len(rows[index]["claim"]),
            "claim_words": len(rows[index]["claim"].split()),
            "claim_named": run.names_a_value(rows[index]["claim"]),
            "systems": score_rows(built, rows[index]["doc"], rows[index]["claim"], idf),
        }
        for index in chosen
    ]
    result = {
        "format": run.SHARD_FORMAT,
        "dataset": run.DATASET,
        "split": "dev",
        "seed": args.seed,
        "subset": args.subset,
        "n_test": len(rows),
        "run": {
            "id": os.environ.get("GITHUB_RUN_ID", "local"),
            "commit": os.environ.get("GITHUB_SHA", "local"),
            "hardware": run.hardware(),
            "max_per_subset": args.max_per_subset,
        },
        "systems": meta,
        "records": records,
    }
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / f"{args.subset}.premises.{args.chunk}.json").write_text(json.dumps(result) + "\n", encoding="utf-8")


def read_labelled(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line]


def floor_entries(
    check: Callable[[str, str], dict[str, Any]], sources: dict[str, Path]
) -> dict[str, list[dict[str, Any]]]:
    return {
        name: [
            {
                "id": row["id"],
                "label": row["label"],
                "claim_words": len(row["claim"].split()),
                "claim_named": run.names_a_value(row["claim"]),
                "entry": check(row["premise"]["text"], row["claim"]),
            }
            for row in read_labelled(path)
        ]
        for name, path in sources.items()
    }


def system_checker(name: str, docs: list[str]) -> Callable[[str, str], dict[str, Any]]:
    system = run.Probe(name) if name.startswith("probe@") else run.Lumen(name)
    if isinstance(system, run.Probe):
        system.prepare(docs)

    def check(doc: str, claim: str) -> dict[str, Any]:
        found = system.check(doc, claim)
        out = {"pred": found.pred, "score": found.score, "sentences": found.sentences}
        if found.signals is not None:
            out["signals"] = found.signals
        return out

    return check


def floor_files(args: argparse.Namespace) -> None:
    sources = {"swaps": cover_swaps.CLAIMS, "human": HUMAN}
    docs = [row["premise"]["text"] for path in sources.values() for row in read_labelled(path)]
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    checkers: dict[str, Callable[[str, str], dict[str, Any]]] = {}
    if args.system:
        checkers[args.system] = system_checker(args.system, docs)
    else:
        built, _ = selectors(args)
        idf = absence.document_idf(docs) if args.signals else None
        for name, selector in built.items():
            checkers[name] = lambda doc, claim, s=selector: score_rows({"x": s}, doc, claim, idf)["x"]
    for name, check in checkers.items():
        safe = re.sub(r"[^A-Za-z0-9._-]", "_", name)
        (out / f"floors-{safe}.json").write_text(
            json.dumps(floor_entries(check, sources), indent=2) + "\n", encoding="utf-8", newline="\n"
        )


def judge(args: argparse.Namespace) -> None:
    import keep
    import numpy as np
    from ablation import predict, read

    directories = [Path(d) for d in args.shards]
    keep.require_dev(directories)
    subsets = read(directories)
    names = [BASE, *[v for v in args.variants if v != BASE]]
    rows = keep.table(subsets, names)
    held = keep.dev_b(rows)
    labels = np.array([r["label"] for r in rows])[held]
    groups = np.array([r["subset"] for r in rows])[held]
    preds = {
        name: np.array([predict(r["systems"][name], args.margin, 1.0) for r in rows], dtype=float)[held]
        for name in names
    }
    risks = dict(item.split("=", 1) for item in args.risk)
    variants = {}
    for name in names:
        entries = [r["systems"][name] for r in rows]
        path = Path(args.floors) / f"floors-{name}.json" if args.floors else None
        found = {
            "gain": keep.gain(labels, groups, preds[name], preds[BASE]),
            "latency": keep.latency([e["ms"] for e in entries], args.tier),
            "floors": keep.floors(
                path if path and path.exists() else None,
                lambda e: predict(e, args.margin, 1.0),
                Path(risks[name]) if name in risks else None,
            ),
            "errors": sum(bool(e["error"]) for e in entries),
        }
        found["passes"] = bool(
            name != BASE
            and found["gain"]["passes"]
            and found["latency"]["passes"]
            and found["floors"]["passes"]
            and not found["errors"]
        )
        variants[name] = found
    passing = [n for n, v in variants.items() if v["passes"]]
    chosen = min(passing, key=lambda n: variants[n]["latency"]["p50_ms"]) if passing else BASE
    result = {"tier": args.tier, "margin": args.margin, "dev_b_claims": int(held.sum()), "chosen": chosen}
    result["variants"] = variants
    lines = [
        f"# P-B5: premise selection, {args.tier} tier, margin {args.margin}",
        "",
        f"{result['dev_b_claims']} dev-B claims. Kept: **{chosen}**.",
        "",
        "| variant | BAcc | gain | 95% interval | p50 ms | p95 ms | errors | passes |",
        "| --- | ---: | ---: | --- | ---: | ---: | ---: | --- |",
    ]
    for name, v in variants.items():
        g, t = v["gain"], v["latency"]
        lines.append(
            f"| {name} | {keep.points(g['bacc_new'])} | {keep.points(g['gain'])} | "
            f"{keep.points(g['ci95'][0])} to {keep.points(g['ci95'][1])} | {t['p50_ms']:.0f} | {t['p95_ms']:.0f} | "
            f"{v['errors']} | {'yes' if v['passes'] else 'no'} |"
        )
    lines += ["", *[f"- {name}: {keep.floor_line(v['floors'])}" for name, v in variants.items()]]
    keep.write(Path(args.out), result, lines)


def main() -> None:
    parser = argparse.ArgumentParser(description="B5: premise-selection variants for a trained backend")
    commands = parser.add_subparsers(dest="command", required=True)
    scoring = argparse.ArgumentParser(add_help=False)
    scoring.add_argument("--backend", help="directory with model.onnx, tokenizer.json and backend.json")
    scoring.add_argument("--variants", nargs="+", choices=VARIANTS, default=list(VARIANTS))
    scoring.add_argument("--margin", type=float, help="default: the backend record's margin")
    scoring.add_argument("--embedder", help="directory of the ONNX embedder, needed for embed3")
    scoring.add_argument("--threads", type=int, default=2)
    scoring.add_argument("--signals", action="store_true", help="also record the combiner's signals")
    scoring.add_argument("--out", required=True)
    scored = commands.add_parser("run", parents=[scoring], help="score one dev subset")
    scored.add_argument("--subset", required=True)
    scored.add_argument("--max-per-subset", type=int, default=1000)
    scored.add_argument("--seed", type=int, default=0)
    scored.add_argument("--chunk", type=int, default=0)
    scored.add_argument("--chunks", type=int, default=1)
    scored.set_defaults(func=shard)
    floor = commands.add_parser("floors", parents=[scoring], help="score the swaps and human-label claims")
    floor.add_argument("--system", help="a lumen@ or probe@ system instead of the Python variants")
    floor.set_defaults(func=floor_files)
    keeping = commands.add_parser("judge", help="apply P-B5 to dev shards")
    keeping.add_argument("--shards", nargs="+", required=True)
    keeping.add_argument("--variants", nargs="+", choices=VARIANTS, default=list(VARIANTS))
    keeping.add_argument("--tier", choices=("fast", "accurate"), required=True)
    keeping.add_argument("--margin", type=float, required=True)
    keeping.add_argument("--floors", help="directory of floors-<variant>.json files")
    keeping.add_argument("--risk", nargs="*", default=[], help="variant=RAGTruth fit report")
    keeping.add_argument("--out", required=True)
    keeping.set_defaults(func=judge)
    args = parser.parse_args()
    if args.command != "judge" and not (args.backend or getattr(args, "system", None)):
        parser.error("--backend is required")
    args.func(args)


if __name__ == "__main__":
    main()

import argparse
import json
import math
import os
import re
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))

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
MAX_TOKENS = 512
WHOLE_TOKENS = 450
PAIR_TOKENS = 4
SHORTEST_CHUNK = 64
SHORTEST_PREMISE = 12
COVER_SENTENCES = 4
COVER_GAIN = 0.1
MIN_VERBATIM_WORDS = 4
ABBREVIATIONS = (
    ("max", "maximum"),
    ("min", "minimum"),
    ("len", "length"),
    ("err", "error"),
    ("msg", "message"),
    ("req", "request"),
    ("cfg", "config"),
)
CLAUSE = re.compile(r";\s+|,\s+(?:and|but|while|whereas|although|so)\s+", re.IGNORECASE)
SAME_SCORE = 0.005
SUPPORTED = 0.5
PARTIAL = 0.2
RECORD_MARGIN = 0.45
VARIANTS = ("closest3", "closest3-gated", "chunks400", "embed3", "whole450")
WHOLE = "whole450"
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


def size(text: str) -> int:
    return len(text.encode("utf-8"))


class RegexSplitter:
    def doc(self, text: str) -> tuple[list[str], str]:
        return [s for s in cover.sentences(text) if len(s) >= SHORTEST_PREMISE], " ".join(text.split())

    def claim(self, text: str) -> list[str]:
        return cover.sentences(text)


class ProductSplitter:
    def __init__(self, *command: str) -> None:
        self.process = subprocess.Popen(list(command), stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8")

    def ask(self, request: dict[str, Any]) -> dict[str, Any]:
        assert self.process.stdin and self.process.stdout
        self.process.stdin.write(json.dumps(request) + "\n")
        self.process.stdin.flush()
        line = self.process.stdout.readline()
        if not line:
            raise SystemExit(f"the splitter stopped with code {self.process.wait()}")
        return json.loads(line)

    def doc(self, text: str) -> tuple[list[str], str]:
        found = self.ask({"doc": text})
        return found["premises"], found["prose"]

    def claim(self, text: str) -> list[str]:
        return self.ask({"claim": text})["sentences"]

    def guard(
        self, claim: str, passages: list[str], evidence: list[str], question: str, quoted: bool
    ) -> dict[str, Any]:
        return self.ask(
            {"check": claim, "passages": passages, "evidence": evidence, "question": question, "quoted": quoted}
        )


Splitter = RegexSplitter | ProductSplitter


def verbatim(claim: str, prose: str) -> bool:
    wanted = " ".join(claim.split())
    if not wanted or wanted[0].islower() or len(wanted.split()) < MIN_VERBATIM_WORDS:
        return False
    at = prose.find(wanted)
    while at >= 0:
        before = prose[:at].rstrip()
        if not before or not before[-1].isalnum():
            return True
        at = prose.find(wanted, at + 1)
    return False


def clauses(claim: str) -> list[str]:
    parts = [p.strip() for p in CLAUSE.split(claim.rstrip(".!?"))]
    parts = [p for p in parts if len(p.split()) >= 4]
    return parts if len(parts) > 1 else []


def stem(word: str) -> str:
    if word.endswith("ies") and size(word[:-3]) >= 3:
        return f"{word[:-3]}y"
    for suffix in ("ing", "ed", "s"):
        if word.endswith(suffix) and size(word[: -len(suffix)]) >= 3:
            return word[: -len(suffix)]
    return word


def cover_words(text: str) -> set[str]:
    out = set()
    for word in (m.lower() for m in WORD.findall(text)):
        if not (len(word) > 2 and word not in STOPWORDS) and not word.isnumeric():
            continue
        root = stem(word)
        if size(root) > 3 and root.endswith("e"):
            root = root[:-1]
        out.add(next((short for short, full in ABBREVIATIONS if full.removesuffix("e") == root), root))
    return out


def set_cover(claim: str, groups: list[list[str]]) -> str:
    held = [[cover_words(p) for p in group] for group in groups]
    total = sum(len(group) for group in groups)
    counts: dict[str, int] = {}
    for words in (w for group in held for w in group):
        for word in words:
            counts[word] = counts.get(word, 0) + 1
    wanted = [(w, math.log((total + 1) / (counts.get(w, 0) + 1)) + 1) for w in sorted(cover_words(claim))]
    best_covered, best_text = 0.0, ""
    for group, sets in zip(groups, held, strict=True):
        left, chosen, covered = wanted, [], 0.0
        while len(chosen) < COVER_SENTENCES:
            remaining = sum(weight for _, weight in left)
            gain, index = 0.0, 0
            for i, words in enumerate(sets):
                found = sum(weight for word, weight in left if word in words)
                if found > gain and i not in chosen:
                    gain, index = found, i
            if gain <= 0 or gain < COVER_GAIN * remaining:
                break
            covered += gain
            chosen.append(index)
            left = [(word, weight) for word, weight in left if word not in sets[index]]
        if chosen and (not best_text or covered > best_covered):
            best_covered, best_text = covered, " ".join(group[i] for i in sorted(chosen))
    return best_text


def closest(claim: str, premises: list[str], n: int) -> list[str]:
    return sorted(premises, key=lambda p: -overlap(claim, p))[:n]


def windows(parts: list[str]) -> list[str]:
    out = []
    for i, window in enumerate(parts):
        for following in parts[i + 1 :]:
            if size(window) + size(following) >= WINDOW_CHARS:
                break
            window = f"{window} {following}"
            out.append(window)
    return out


def spans(parts: list[str]) -> list[str]:
    out: list[str] = []
    start = 0
    while start < len(parts):
        chunk, end, stride = parts[start], start + 1, None
        while end < len(parts) and size(chunk) + 1 + size(parts[end]) <= CHUNK_CHARS:
            if stride is None and size(chunk) >= CHUNK_CHARS // 2:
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


def pieces(part: str, count: Callable[[str], int], limit: int) -> list[str]:
    if count(part) <= limit:
        return [part]
    words = part.split()
    if len(words) == 1:
        return [part]
    middle = len(words) // 2
    return [p for half in (words[:middle], words[middle:]) for p in pieces(" ".join(half), count, limit)]


def overlapping_chunks(parts: list[str], count: Callable[[str], int], limit: int) -> list[str]:
    out: list[str] = []
    held: list[tuple[str, int]] = []
    for part in (piece for whole in parts for piece in pieces(whole, count, limit)):
        size = count(part)
        if held and sum(used for _, used in held) + size > limit:
            out.append(" ".join(text for text, _ in held))
            held = held[-1:] if held[-1][1] + size <= limit else []
        held.append((part, size))
    if held:
        out.append(" ".join(text for text, _ in held))
    return out


class Selector:
    def __init__(
        self,
        variant: str,
        score: Scorer,
        margin: float,
        count: Callable[[str], int] | None = None,
        embed: Embed | None = None,
        splitter: Splitter | None = None,
        guards: bool = True,
    ) -> None:
        if variant not in VARIANTS:
            raise ValueError(f"unknown variant {variant}")
        if variant == "embed3" and embed is None:
            raise ValueError("embed3 needs an embedder")
        if variant in ("chunks400", WHOLE) and count is None:
            raise ValueError(f"{variant} needs the backend tokenizer")
        self.variant, self.score, self.margin = variant, score, margin
        self.count, self.embed = count, embed
        self.splitter = splitter or RegexSplitter()
        self.guard = getattr(self.splitter, "guard", None) if guards else None
        self.evidence: list[str] = []
        self.cache: dict[str, Any] = {}

    def parts(self, doc: str | tuple[str, ...]) -> dict[str, Any]:
        if self.cache.get("doc") != doc:
            split = [self.splitter.doc(d) for d in ((doc,) if isinstance(doc, str) else doc)]
            groups = [premises for premises, _ in split]
            found = [p for group in groups for p in group]
            self.cache = {"doc": doc, "parts": found, "groups": groups, "prose": [prose for _, prose in split]}
            if self.variant == "chunks400":
                self.cache["chunks"] = [c for group in groups for c in token_chunks(group, self.count)]
            if self.variant == "embed3":
                self.cache["vectors"] = self.embed(found)
        return self.cache

    def ranked(self, scores: list[float], texts: list[str]) -> list[float]:
        found = sorted(zip(scores, texts, strict=True), key=lambda pair: -pair[0])
        self.evidence = [text for score, text in found if score >= PARTIAL]
        return scores

    def scored(self, doc: str | tuple[str, ...], claim: str, question: str = "") -> list[float]:
        self.evidence = []
        cache = self.parts(doc)
        parts, groups = cache["parts"], cache["groups"]
        if not parts:
            return []
        if self.variant == "chunks400":
            return self.ranked(self.score(claim, cache["chunks"]), cache["chunks"])
        if self.variant == "embed3":
            similar = cache["vectors"] @ self.embed([QUERY_PREFIX + claim])[0]
            order = sorted(range(len(parts)), key=lambda i: -float(similar[i]))[:PREMISES]
            similar_parts = [parts[i] for i in order]
            return self.ranked(self.score(claim, similar_parts), similar_parts)
        candidates = closest(claim, parts, PREMISES)
        scores = list(self.score(claim, candidates))
        if self.variant == BASE:
            return self.ranked(scores, candidates)
        spread = bool(candidates) and overlap(claim, candidates[0]) < WINDOW_BELOW
        if spread and all(s < SUPPORTED for s in scores):
            joined = closest(claim, [w for group in groups for w in windows(group)], WINDOWS)
            scores += self.score(claim, joined)
            candidates = candidates + joined
        if spread and all(s < SUPPORTED + self.margin for s in scores):
            fresh = [c for group in groups for c in spans(group) if c not in candidates]
            read = closest(claim, fresh, MAX_CHUNKS)
            kept = sorted(zip(self.score(claim, read), read, strict=True), key=lambda pair: -pair[0])[:CHUNKS_KEPT]
            scores += [score for score, _ in kept]
            candidates = candidates + [chunk for _, chunk in kept]
            joined_cover = set_cover(claim, groups)
            if joined_cover and joined_cover not in candidates:
                scores += self.score(claim, [joined_cover])
                candidates = [*candidates, joined_cover]
        if max(scores, default=0.0) < SUPPORTED:
            scores = self.in_context(question, claim, candidates, scores)
        if max(scores, default=0.0) < SUPPORTED:
            held = self.held(claim, candidates)
            if held is not None:
                return [held]
        return self.ranked(scores, candidates)

    def whole(self, doc: str, claim: str) -> float:
        room = MAX_TOKENS - PAIR_TOKENS - self.count(claim)
        limit = max(min(WHOLE_TOKENS, room), SHORTEST_CHUNK)
        chunks = overlapping_chunks(cover.sentences(doc), self.count, limit)
        return float(max(self.score(claim, chunks), default=0.0))

    def in_context(self, question: str, claim: str, candidates: list[str], scores: list[float]) -> list[float]:
        asked = " ".join(question.split())
        if not asked or not candidates or self.score(claim, [asked])[0] >= PARTIAL:
            return scores
        lifted = self.score(claim, [f"{asked} {premise}" for premise in candidates])
        return [max(pair) for pair in zip(scores, lifted, strict=True)]

    def held(self, claim: str, candidates: list[str]) -> float | None:
        read = [list(self.score(part, candidates)) for part in clauses(claim)]
        found = [max(scores, default=0.0) for scores in read]
        holding = [(best, scores.index(best)) for best, scores in zip(found, read, strict=True) if best >= SUPPORTED]
        if not holding:
            return None
        self.evidence = [candidates[i] for _, i in sorted(holding, key=lambda pair: (-pair[0], pair[1]))]
        return min(found)

    def sentence(self, doc: str | tuple[str, ...], claim: str, question: str = "") -> dict[str, Any]:
        score = self.best(doc, claim, question)
        record = sentence_record(score)
        if self.guard is None or score < SUPPORTED:
            return record
        passages = [doc] if isinstance(doc, str) else list(doc)
        quoted = any(verbatim(claim, prose) for prose in self.parts(doc)["prose"])
        found = self.guard(claim, passages, [] if quoted else self.evidence, question, quoted)
        if found["blocked"] is None:
            return record
        return {**record, "verdict": found["blocked"], "reasons": found["reasons"]}

    def best(self, doc: str | tuple[str, ...], claim: str, question: str = "") -> float:
        if any(verbatim(claim, prose) for prose in self.parts(doc)["prose"]):
            return 1.0
        return float(max(self.scored(doc, claim, question), default=0.0))


def sentence_record(score: float) -> dict[str, Any]:
    if score >= SUPPORTED + RECORD_MARGIN:
        verdict, reasons = "supported", []
    elif score >= SUPPORTED:
        verdict, reasons = "uncertain", ["low_margin"]
    else:
        verdict, reasons = "unsupported", []
    return {"verdict": verdict, "score": score, "reasons": reasons, "evidence_scores": [score]}


def entry(selector: Selector, doc: str, claim: str) -> dict[str, Any]:
    from ablation import sentence_ok

    if selector.variant == WHOLE:
        found = [sentence_record(selector.whole(doc, claim))]
    else:
        found = [selector.sentence(doc, part) for part in selector.splitter.claim(claim)]
    return {
        "pred": int(bool(found) and all(sentence_ok(s, selector.margin) for s in found)),
        "score": min((s["score"] for s in found), default=0.0),
        "sentences": found,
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
    binary = getattr(args, "splits", None)
    splitter = ProductSplitter(binary) if binary else RegexSplitter()
    guards = not getattr(args, "no_guards", False)
    built = {v: Selector(v, backend, margin, backend.count, embed, splitter, guards) for v in args.variants}
    meta = {
        v: {
            "name": f"{backend.record['name']} {v}",
            "backend": backend.record["name"],
            "margin": margin,
            "guards": selector.guard is not None,
        }
        for v, selector in built.items()
    }
    return built, meta


def score_rows(built: dict[str, Any], doc: str, claim: str) -> dict[str, dict[str, Any]]:
    out = {}
    for name, selector in built.items():
        started = time.perf_counter()
        try:
            found = {**entry(selector, doc, claim), "error": None}
        except Exception as failure:
            found = {"pred": 0, "score": None, "sentences": [], "error": type(failure).__name__}
        found["ms"] = round((time.perf_counter() - started) * 1000, 2)
        out[name] = found
    return out


def shard(args: argparse.Namespace) -> None:
    rows = run.load_subset(args.subset, "dev", os.environ.get("HF_TOKEN"))
    built, meta = selectors(args)
    chosen = run.sample(rows, args.max_per_subset, args.seed)[args.chunk :: args.chunks]
    records = [
        {
            "i": index,
            "label": int(rows[index]["label"]),
            "doc_chars": len(rows[index]["doc"]),
            "claim_chars": len(rows[index]["claim"]),
            "claim_words": len(rows[index]["claim"].split()),
            "claim_named": run.names_a_value(rows[index]["claim"]),
            "systems": score_rows(built, rows[index]["doc"], rows[index]["claim"]),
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
        for name, selector in built.items():
            checkers[name] = lambda doc, claim, s=selector: score_rows({"x": s}, doc, claim)["x"]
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


def compare(rows: list[dict[str, Any]], variant: str, system: str, margin: float) -> dict[str, Any]:
    from ablation import predict, sentence_ok

    counts = dict.fromkeys(("claims", "errors", "other_split", "sentences", "same_score", "higher", "lower"), 0)
    counts |= dict.fromkeys(("decisions_differ", "from_split", "from_score", "from_verdict"), 0)
    reasons: dict[str, int] = {}
    for row in rows:
        mine, product = row["systems"][variant], row["systems"][system]
        if mine.get("error") or product.get("error"):
            counts["errors"] += 1
            continue
        counts["claims"] += 1
        aligned = len(mine["sentences"]) == len(product["sentences"])
        pairs = list(zip(mine["sentences"], product["sentences"], strict=True)) if aligned else []
        counts["other_split"] += not aligned
        counts["sentences"] += len(pairs)
        for a, b in pairs:
            gap = a["score"] - b["score"]
            counts["same_score" if abs(gap) <= SAME_SCORE else "higher" if gap > 0 else "lower"] += 1
        if predict(mine, margin, 1.0) == predict(product, margin, 1.0):
            continue
        counts["decisions_differ"] += 1
        turned = [(a, b) for a, b in pairs if sentence_ok(a, margin) != sentence_ok(b, margin)]
        if not aligned:
            counts["from_split"] += 1
        elif any(abs(a["score"] - b["score"]) > SAME_SCORE for a, b in turned):
            counts["from_score"] += 1
        else:
            counts["from_verdict"] += 1
            for reason in sorted({r for _, b in turned for r in b.get("reasons", [])}):
                reasons[reason] = reasons.get(reason, 0) + 1
    return {**counts, "verdict_reasons": reasons}


def parity(args: argparse.Namespace) -> None:
    import keep
    import numpy as np
    from ablation import predict, read

    directories = [Path(d) for d in [*args.shards, *args.product]]
    keep.require_dev(directories)
    rows = keep.table(read(directories), [args.variant, args.system])
    scored = [r for r in rows if not any(r["systems"][n].get("error") for n in (args.variant, args.system))]
    labels = np.array([r["label"] for r in scored])
    groups = np.array([r["subset"] for r in scored])
    preds = {
        name: np.array([predict(r["systems"][name], args.margin, 1.0) for r in scored], dtype=float)
        for name in (args.variant, args.system)
    }
    found = compare(rows, args.variant, args.system, args.margin)
    paired = keep.gain(labels, groups, preds[args.variant], preds[args.system])
    held = keep.dev_b(scored)
    on_dev_b = keep.gain(labels[held], groups[held], preds[args.variant][held], preds[args.system][held])
    per_subset = {}
    for subset in sorted(set(groups.tolist())):
        part = compare([r for r in scored if r["subset"] == subset], args.variant, args.system, args.margin)
        here = groups == subset
        per_subset[subset] = {
            **part,
            "bacc_python": keep.bacc(labels[here], preds[args.variant][here], groups[here]),
            "bacc_product": keep.bacc(labels[here], preds[args.system][here], groups[here]),
        }
    result = {
        "variant": args.variant,
        "system": args.system,
        "margin": args.margin,
        "same_score_within": SAME_SCORE,
        "total": found,
        "dev": paired,
        "dev_b": on_dev_b,
        "subsets": per_subset,
    }
    lines = [
        f"# Premise parity: `{args.variant}` in Python against the product, margin {args.margin}",
        "",
        f"{found['claims']} dev claims scored by both ({found['errors']} with an error on one side are left out).",
        "",
        f"- Claims the two split into a different number of sentences: {found['other_split']}.",
        f"- Sentence scores within {SAME_SCORE}: {found['same_score']} of {found['sentences']}; Python higher on "
        f"{found['higher']}, lower on {found['lower']}.",
        f"- Claim decisions that differ: {found['decisions_differ']} ({found['from_split']} from the sentence "
        f"split, {found['from_score']} from a score, {found['from_verdict']} from the verdict alone).",
        f"- Product reasons behind the verdict-only differences: {found['verdict_reasons']}.",
    ]
    for name, g in (("all dev", paired), ("dev-B", on_dev_b)):
        lines.append(
            f"- BAcc on {name}: Python {keep.points(g['bacc_new'])}, product {keep.points(g['bacc_old'])}, "
            f"difference {keep.points(g['gain'])} (95% {keep.points(g['ci95'][0])} to {keep.points(g['ci95'][1])})."
        )
    lines += [
        "",
        "| subset | claims | scores within / sentences | decisions differ | BAcc Python | BAcc product |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for subset, v in per_subset.items():
        lines.append(
            f"| {subset} | {v['claims']} | {v['same_score']} / {v['sentences']} | {v['decisions_differ']} | "
            f"{keep.points(v['bacc_python'])} | {keep.points(v['bacc_product'])} |"
        )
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
    scoring.add_argument("--splits", help="the built lumen-verify `splits` example, for the product's sentence splits")
    scoring.add_argument("--no-guards", action="store_true", help="score premises only, without the product's blocks")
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
    matched = commands.add_parser("parity", help="compare a Python variant with a lumen@ system on the same claims")
    matched.add_argument("--shards", nargs="+", required=True, help="shards written by run")
    matched.add_argument("--product", nargs="+", required=True, help="dev shards of the lumen@ system")
    matched.add_argument("--system", required=True, help="the lumen@ system's name in those shards")
    matched.add_argument("--variant", choices=VARIANTS, default="closest3-gated")
    matched.add_argument("--margin", type=float, required=True)
    matched.add_argument("--out", required=True)
    matched.set_defaults(func=parity)
    args = parser.parse_args()
    if args.command not in ("judge", "parity") and not (args.backend or getattr(args, "system", None)):
        parser.error("--backend is required")
    if args.command not in ("judge", "parity") and not getattr(args, "system", None) and not args.splits:
        parser.error("--splits is required: build it with `cargo build --release -p lumen-verify --example splits`")
    args.func(args)


if __name__ == "__main__":
    main()

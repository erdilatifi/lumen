import itertools
import json
import sqlite3
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab import spans, stats
from lumen_lab.client import Lumen
from lumen_lab.runner import Arm, request_options

Range = tuple[str, int, int]
METRICS = ("recall_at_budget", "recall_at_5", "mrr")
MATCHINGS = ("overlap", "strict")
RULES = ("chroma_recall", "chroma_precision", "chroma_iou", "raglign_hit_at_5", "chunk_id_hit_at_5")
COVERAGE = 0.5
TOP = 5


@dataclass(frozen=True)
class Retrieved:
    ranked: list[Range]
    context: list[Range]


@dataclass(frozen=True)
class Agreement:
    tau: float
    low: float
    high: float
    flips: list[tuple[str, str]]
    significant_flips: list[tuple[str, str]]
    significant_pairs: int


def corpus_of(uri: str) -> str:
    return uri.replace("\\", "/").split("/", 1)[0]


def gold_chunks(gold: Sequence[spans.Span], chunks: Mapping[str, Sequence[tuple[int, int]]]) -> list[Range]:
    return [
        (doc, start, end)
        for doc in sorted({g.document_id for g in gold})
        for start, end in chunks.get(doc, ())
        if any(g.document_id == doc and g.start < end and start < g.end for g in gold)
    ]


def matched(gold: Sequence[Range], retrieved: Range, matching: str) -> set[int]:
    if matching == "strict":
        return {i for i, g in enumerate(gold) if g == retrieved}
    doc, start, end = retrieved
    return {i for i, (d, s, e) in enumerate(gold) if d == doc and s < end and start < e}


def chunk_scores(gold: Sequence[Range], found: Retrieved, matching: str) -> dict[str, float]:
    def recall(items: Sequence[Range]) -> float:
        hit: set[int] = set()
        for item in items:
            hit |= matched(gold, item, matching)
        return len(hit) / len(gold)

    first = next((rank for rank, item in enumerate(found.ranked, 1) if matched(gold, item, matching)), None)
    return {
        "recall_at_budget": recall(found.context),
        "recall_at_5": recall(found.ranked[:TOP]),
        "mrr": 1.0 / first if first else 0.0,
    }


def span_scores(gold: Sequence[spans.Span], found: Retrieved) -> dict[str, float]:
    ranked = [spans.Span(*r) for r in found.ranked]
    return {
        "recall_at_budget": spans.recall(gold, [spans.Span(*r) for r in found.context]),
        "recall_at_5": spans.recall(gold, ranked[:TOP]),
        "mrr": spans.reciprocal_rank(gold, ranked),
    }


def kendall_tau_b(a: np.ndarray, b: np.ndarray) -> np.ndarray:
    a, b = np.atleast_2d(a), np.atleast_2d(b)
    pairs = list(itertools.combinations(range(a.shape[1]), 2))
    i, j = (np.array(side) for side in zip(*pairs, strict=True))
    da, db = np.sign(a[:, i] - a[:, j]), np.sign(b[:, i] - b[:, j])
    both = (da != 0) & (db != 0)
    concordant = ((da == db) & both).sum(axis=1)
    discordant = ((da != db) & both).sum(axis=1)
    untied_a = (da != 0).sum(axis=1)
    untied_b = (db != 0).sum(axis=1)
    with np.errstate(invalid="ignore", divide="ignore"):
        return np.asarray((concordant - discordant) / np.sqrt(untied_a * untied_b), dtype=float)


def agreement(
    names: Sequence[str],
    span: np.ndarray,
    chunk: np.ndarray,
    resamples: int = 10_000,
    seed: int = 7,
) -> Agreement:
    tau = float(kendall_tau_b(span.mean(axis=1), chunk.mean(axis=1))[0])
    rng = np.random.default_rng(seed)
    cases = span.shape[1]
    draws = rng.integers(0, cases, size=(resamples, cases))
    span_means = np.stack([span[:, d].mean(axis=1) for d in draws])
    chunk_means = np.stack([chunk[:, d].mean(axis=1) for d in draws])
    taus = kendall_tau_b(span_means, chunk_means)
    low, high = np.nanpercentile(taus, [2.5, 97.5])
    pairs = list(itertools.combinations(range(len(names)), 2))
    p_values = [stats.permutation(span[i] - span[j], resamples, seed) for i, j in pairs]
    significant = stats.benjamini_hochberg(p_values)
    flips, significant_flips = [], []
    for (i, j), sig in zip(pairs, significant, strict=True):
        span_order = np.sign(span[i].mean() - span[j].mean())
        chunk_order = np.sign(chunk[i].mean() - chunk[j].mean())
        if span_order != chunk_order:
            flips.append((names[i], names[j]))
            if sig:
                significant_flips.append((names[i], names[j]))
    return Agreement(tau, float(low), float(high), flips, significant_flips, int(sum(significant)))


def load_chunks(db: sqlite3.Connection, index_id: str) -> dict[str, list[tuple[int, int]]]:
    out: dict[str, list[tuple[int, int]]] = {}
    for doc, start, end in db.execute(
        'SELECT document_id, start, "end" FROM chunks WHERE index_id = ? ORDER BY document_id, start', (index_id,)
    ):
        out.setdefault(doc, []).append((start, end))
    return out


def load_cases(db: sqlite3.Connection, group: Mapping[str, Any], root: Path) -> list[dict[str, Any]]:
    rows = db.execute(
        "SELECT e.id, e.question, e.gold_spans, e.split, e.stale, e.review FROM eval_cases e "
        "JOIN eval_sets s ON s.id = e.eval_set_id WHERE s.name = ? ORDER BY e.id",
        (group["eval_set"],),
    ).fetchall()
    cases = [
        {"id": r[0], "question": r[1], "gold_spans": json.loads(r[2]), "split": r[3], "stale": r[4], "review": r[5]}
        for r in rows
    ]
    if "eval_splits" in group:
        cases = [c for c in cases if c["split"] in group["eval_splits"]]
    if "tier_file" in group:
        tier = set(json.loads((root / group["tier_file"]).read_text(encoding="utf-8"))["cases"][group["tier"]])
        cases = [c for c in cases if c["id"] in tier]
    return [
        c | {"label": group["label"], "group": group["eval_set"]}
        for c in cases
        if not c["stale"] and c["review"] != "rejected" and c["gold_spans"]
    ]


def retrieve_all(
    client: Lumen,
    collection: str,
    index_id: str,
    cases: Sequence[Mapping[str, Any]],
    out: Path,
    progress: Callable[[int, int], None] = lambda done, total: None,
) -> dict[str, Retrieved]:
    done: dict[str, Retrieved] = {}
    if out.exists():
        for line in out.read_text(encoding="utf-8").splitlines():
            row = json.loads(line)
            done[row["case_id"]] = Retrieved([tuple(r) for r in row["ranked"]], [tuple(r) for r in row["context"]])
    out.parent.mkdir(parents=True, exist_ok=True)
    options = request_options(Arm(index_id, index_id, ""))
    with out.open("a", encoding="utf-8") as sink:
        for n, case in enumerate(cases, 1):
            if case["id"] in done:
                continue
            result = client.retrieve(collection, case["question"], **options)
            ranked = [(h["chunk"]["document_id"], h["chunk"]["start"], h["chunk"]["end"]) for h in result["hits"]]
            context = [(s["document_id"], s["start"], s["end"]) for s in result["sources"]]
            done[case["id"]] = Retrieved(ranked, context)
            sink.write(json.dumps({"case_id": case["id"], "ranked": ranked, "context": context}) + "\n")
            progress(n, len(cases))
    return done


def score_matrix(
    cases: Sequence[Mapping[str, Any]],
    configs: Sequence[str],
    found: Mapping[str, Mapping[str, Retrieved]],
    score: Callable[[Mapping[str, Any], Retrieved], dict[str, float]],
) -> dict[str, np.ndarray]:
    rows = [[score(case, found[config][case["id"]]) for case in cases] for config in configs]
    return {m: np.array([[r[m] for r in row] for row in rows]) for m in METRICS}


def gold_of(case: Mapping[str, Any]) -> list[spans.Span]:
    return [spans.Span(g["document_id"], int(g["start"]), int(g["end"])) for g in case["gold_spans"]]


def estimate(values: np.ndarray) -> dict[str, float]:
    e = stats.bootstrap(values.tolist())
    return {"mean": e.mean, "low": e.low, "high": e.high, "n": e.n}


def by_span(case: Mapping[str, Any], found: Retrieved) -> dict[str, float]:
    return span_scores(gold_of(case), found)


def verdict(primary: Mapping[str, Any]) -> str:
    if primary["significant_flips"]:
        return "supported"
    return "not supported" if primary["tau_low"] >= 0.6 else "inconclusive"


def compare_corpus(
    cases: Sequence[Mapping[str, Any]],
    configs: Sequence[str],
    default: str,
    found: Mapping[str, Mapping[str, Retrieved]],
    tables: Mapping[str, Mapping[str, Sequence[tuple[int, int]]]],
    resamples: int,
    seed: int,
) -> list[dict[str, Any]]:
    rows = []
    for reference in configs:
        golds = {c["id"]: gold_chunks(gold_of(c), tables[reference]) for c in cases}
        kept = [c for c in cases if golds[c["id"]]]
        span = score_matrix(kept, configs, found, by_span)
        for matching in MATCHINGS:

            def by_chunk(
                case: Mapping[str, Any], f: Retrieved, golds: Mapping[str, list[Range]] = golds, m: str = matching
            ) -> dict[str, float]:
                return chunk_scores(golds[case["id"]], f, m)

            chunk = score_matrix(kept, configs, found, by_chunk)
            for metric in METRICS:
                a = agreement(configs, span[metric], chunk[metric], resamples, seed)
                rows.append(
                    {
                        "reference": reference,
                        "matching": matching,
                        "metric": metric,
                        "primary": reference == default and matching == "overlap" and metric == "recall_at_budget",
                        "n": len(kept),
                        "dropped": len(cases) - len(kept),
                        "tau": a.tau,
                        "tau_low": a.low,
                        "tau_high": a.high,
                        "flips": a.flips,
                        "significant_flips": a.significant_flips,
                        "significant_pairs": a.significant_pairs,
                        "span": {k: estimate(v) for k, v in zip(configs, span[metric], strict=True)},
                        "chunk": {k: estimate(v) for k, v in zip(configs, chunk[metric], strict=True)},
                    }
                )
    return rows


def rule_scores(gold: Sequence[spans.Span], gold_ids: Sequence[Range], found: Retrieved) -> dict[str, float]:
    top = [spans.Span(*r) for r in found.ranked[:TOP]]
    g, t = spans.merge(gold), spans.merge(top)
    shared, size, shown = spans.intersection(g, t), spans.total(g), spans.total(t)
    union = size + shown - shared
    covered = any(
        s.length and spans.intersection(spans.merge([s]), spans.merge([chunk])) >= COVERAGE * s.length
        for s in gold
        for chunk in top
    )
    return {
        "chroma_recall": shared / size if size else 0.0,
        "chroma_precision": shared / shown if shown else 0.0,
        "chroma_iou": shared / union if union else 0.0,
        "raglign_hit_at_5": float(covered),
        "chunk_id_hit_at_5": float(any(r in gold_ids for r in found.ranked[:TOP])),
    }


def compare_rules(
    cases: Sequence[Mapping[str, Any]],
    configs: Sequence[str],
    default: str,
    found: Mapping[str, Mapping[str, Retrieved]],
    table: Mapping[str, Sequence[tuple[int, int]]],
    resamples: int,
    seed: int,
) -> list[dict[str, Any]]:
    golds = {c["id"]: gold_chunks(gold_of(c), table) for c in cases}
    kept = [c for c in cases if golds[c["id"]]]
    span = score_matrix(kept, configs, found, by_span)["recall_at_5"]
    rows = [[rule_scores(gold_of(c), golds[c["id"]], found[k][c["id"]]) for c in kept] for k in configs]
    rows_out = []
    for rule in RULES:
        values = np.array([[r[rule] for r in row] for row in rows])
        a = agreement(configs, span, values, resamples, seed)
        rows_out.append(
            {
                "rule": rule,
                "reference": default,
                "n": len(kept),
                "tau": a.tau,
                "tau_low": a.low,
                "tau_high": a.high,
                "flips": a.flips,
                "significant_flips": a.significant_flips,
                "scores": {k: estimate(v) for k, v in zip(configs, values, strict=True)},
            }
        )
    return rows_out


def read_retrieved(path: Path) -> dict[str, Retrieved]:
    out = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        row = json.loads(line)
        out[row["case_id"]] = Retrieved([tuple(r) for r in row["ranked"]], [tuple(r) for r in row["context"]])
    return out


def run(
    study: Mapping[str, Any],
    root: Path,
    db: sqlite3.Connection,
    client: Lumen | None,
    run_dir: Path,
    resamples: int = 10_000,
    seed: int = 7,
    progress: Callable[[str], None] = lambda message: None,
) -> dict[str, Any]:
    corpora: dict[str, Any] = {}
    collections = []
    for coll in study["collections"]:
        cases = [c for group in coll["questions"] for c in load_cases(db, group, root)]
        (collection_id,) = db.execute("SELECT id FROM collections WHERE name = ?", (coll["name"],)).fetchone()
        uris = dict(db.execute("SELECT id, uri FROM documents WHERE collection_id = ?", (collection_id,)).fetchall())
        for case in cases:
            case["corpus"] = corpus_of(uris[case["gold_spans"][0]["document_id"]])
        ids = {i["name"]: i["id"] for i in coll["indexes"]}
        configs = list(ids)
        default = next(i["name"] for i in coll["indexes"] if i.get("default"))
        found = {}
        for name in configs:
            out = run_dir / coll["name"] / f"{ids[name]}.jsonl"
            if client is None:
                found[name] = read_retrieved(out)
            else:
                progress(f"{coll['name']}/{name}: retrieving {len(cases)} questions")
                found[name] = retrieve_all(client, coll["name"], ids[name], cases, out)
        tables = {name: load_chunks(db, ids[name]) for name in configs}
        for corpus in coll["corpora"]:
            subset = [c for c in cases if c["corpus"] == corpus]
            progress(f"{corpus}: comparing {len(subset)} questions")
            rows = compare_corpus(subset, configs, default, found, tables, resamples, seed)
            primary = next(r for r in rows if r["primary"])
            groups: dict[str, int] = {}
            for c in subset:
                key = f"{c['group']} ({c['label']})"
                groups[key] = groups.get(key, 0) + 1
            corpora[corpus] = {
                "collection": coll["name"],
                "questions": len(subset),
                "groups": groups,
                "verdict": verdict(primary),
                "primary": primary,
                "comparisons": rows,
                "rules": compare_rules(subset, configs, default, found, tables[default], resamples, seed),
            }
        described = db.execute(
            f"SELECT id, chunker, embedder FROM indexes WHERE id IN ({','.join('?' * len(ids))})", list(ids.values())
        ).fetchall()
        about = {r[0]: {"chunker": r[1], "embedder": r[2]} for r in described}
        collections.append(
            {
                "name": coll["name"],
                "questions": coll["questions"],
                "indexes": [{"name": n, "id": ids[n]} | about[ids[n]] for n in configs],
                "default": default,
                "case_ids": sorted(c["id"] for c in cases),
                "dataset": coll.get("dataset"),
            }
        )
    return {"collections": collections, "corpora": corpora, "resamples": resamples, "seed": seed}


def interval(e: Mapping[str, float]) -> str:
    return f"{e['mean']:.3f} [{e['low']:.3f}, {e['high']:.3f}]"


def tau_text(row: Mapping[str, Any]) -> str:
    return f"{row['tau']:.2f} [{row['tau_low']:.2f}, {row['tau_high']:.2f}]"


def markdown(result: Mapping[str, Any], provenance: Mapping[str, Any]) -> str:
    lines = ["# Chunk-ID gold against span gold", ""]
    lines += [f"- {k}: {v}" for k, v in provenance.items()]
    lines += ["- Pre-registration: `docs/prereg/2026-11-20-chunk-gold.md`", "", "## Primary comparison", ""]
    lines += [
        "Configurations ranked by mean `recall_at_budget` under span gold and under chunk gold "
        "(`overlap` matching, reference = the default index). τ is Kendall τ-b with a 95% bootstrap interval "
        "over questions. A significant flip is a pair that span gold separates (paired permutation test, "
        "Benjamini-Hochberg q = 0.05 over the 15 pairs) and chunk gold orders the other way.",
        "",
        "| Corpus | Questions | τ | Flips of 15 | Significant flips | Pairs span gold separates | Verdict |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for corpus, c in result["corpora"].items():
        p = c["primary"]
        lines.append(
            f"| {corpus} | {p['n']} | {tau_text(p)} | {len(p['flips'])} | {len(p['significant_flips'])} "
            f"| {p['significant_pairs']} | {c['verdict']} |"
        )
    for corpus, c in result["corpora"].items():
        p = c["primary"]
        lines += ["", f"## {corpus}", ""]
        lines += [f"Questions: {c['questions']} ({', '.join(f'{k}: {v}' for k, v in c['groups'].items())})."]
        if p["dropped"]:
            lines += [f"{p['dropped']} question(s) have no gold chunk in the reference index and are left out."]
        lines += ["", "| Configuration | Span gold recall@budget | Chunk gold recall@budget |", "| --- | --- | --- |"]
        lines += [f"| {k} | {interval(p['span'][k])} | {interval(p['chunk'][k])} |" for k in p["span"]]
        if p["flips"]:
            lines += ["", "Flips: " + "; ".join(f"{a} vs {b}" for a, b in p["flips"]) + "."]
        if p["significant_flips"]:
            lines += ["", "Significant flips: " + "; ".join(f"{a} vs {b}" for a, b in p["significant_flips"]) + "."]
        lines += [
            "",
            "Secondary comparisons (descriptive):",
            "",
            "| Reference | Matching | Metric | n | τ | Flips | Significant flips |",
            "| --- | --- | --- | --- | --- | --- | --- |",
        ]
        lines += [
            f"| {r['reference']} | {r['matching']} | {r['metric']} | {r['n']} | {tau_text(r)} | {len(r['flips'])} "
            f"| {len(r['significant_flips'])} |"
            for r in c["comparisons"]
            if not r["primary"]
        ]
    lines += ["", "## Other scoring rules on the same retrievals (Task 4b)", ""]
    lines += [
        "Top 5 ranked chunks, characters for tokens; τ and flips are against span recall@5. "
        "Pre-registration: `docs/prereg/2026-11-20-chunk-eval-methods.md`.",
        "",
        "| Corpus | Rule | n | τ | Flips of 15 | Significant flips |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for corpus, c in result["corpora"].items():
        lines += [
            f"| {corpus} | {r['rule']} | {r['n']} | {tau_text(r)} | {len(r['flips'])} | {len(r['significant_flips'])} |"
            for r in c["rules"]
        ]
    for corpus, c in result["corpora"].items():
        names = list(c["rules"][0]["scores"])
        lines += ["", f"Rule means, {corpus}:", ""]
        lines += ["| Configuration | " + " | ".join(r["rule"] for r in c["rules"]) + " |"]
        lines += ["| --- " * (len(c["rules"]) + 1) + "|"]
        lines += [f"| {k} | " + " | ".join(interval(r["scores"][k]) for r in c["rules"]) + " |" for k in names]
    sourced = [c for c in result["collections"] if c.get("dataset")]
    if sourced:
        lines += ["", "## Public datasets", ""]
    for c in sourced:
        d = c["dataset"]
        lines += [f"**{c['name']}**: {d['citation']} Licence {d['license']}; {d['url']} (sha256 `{d['sha256']}`)."]
        lines += [f"- {note}" for note in d.get("caveats", [])]
        lines += [""]
    return "\n".join(lines) + "\n"

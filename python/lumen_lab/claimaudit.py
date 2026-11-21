import json
import re
import sqlite3
from collections import Counter, defaultdict
from collections.abc import Iterable, Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab import audit, claims, stats

SIZE = 400
SEED = audit.SEEDS[0]
RESAMPLES = 2_000
BOOT_SEED = 7
REFUSALS = ("no_evidence", "off_topic")
LABELS = claims.LABELS
FIELDS = {"label": ("skip", *LABELS)}
LABELLER = "human-blind"
RUBRIC = "\n".join(
    [
        "Label each sentence against the cited passages only, as shown. Do not use outside knowledge.",
        "",
        "- `supported`: the passages state everything the sentence says.",
        "- `partial`: they state some of it and not the rest.",
        "- `unsupported`: they state none of it, or contradict it.",
        "- `skip`: the sentence is not a statement (a fragment, a heading); say why in the note.",
        "",
        "A sentence that says the sources do not answer is labelled on what it claims about the sources.",
    ]
)
README = "\n".join(
    [
        "# Blind claim audit",
        "",
        "Each item is one answer sentence from a saved stage-2 run on dev-tier cases,",
        "shown with the passages it cites.",
        "The verifier's stored verdict, the run and the case are in `key.json`; do not open it before labelling.",
        "",
        "1. Reviewer 1 labels `sheet-r1.md` into `labels-r1.csv`;",
        "   reviewer 2 labels `sheet-r2.md` (same items, other order) into `labels-r2.csv`.",
        "   Fill the `label` column; `note` is optional except for `skip`.",
        "2. `uv run lumen-lab claim-labels --dir <this folder>` prints agreement and writes `adjudication.csv`.",
        "3. Decide each disagreement in `adjudication.csv`, then run again with `--adjudication adjudication.csv`.",
        "",
        "## Rubric",
        "",
        RUBRIC,
        "",
    ]
)


def clean(sentence: str) -> str:
    return re.sub(r"\s+([.,;:!?])", r"\1", audit.TAG.sub("", sentence)).strip()


def candidates(rows: Iterable[Mapping[str, Any]], dev: set[str]) -> Iterable[Mapping[str, Any]]:
    return (
        r
        for r in rows
        if r["case_id"] in dev
        and not r.get("error")
        and (r.get("answer") or "").strip()
        and r.get("abstain_reason") not in REFUSALS
    )


def trace(hits: Sequence[Sequence[Any]], row: Mapping[str, Any]) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    found: dict[str, tuple[list[dict[str, Any]], list[dict[str, Any]]]] = {}
    for sources, confidence, generator, checked in hits:
        if generator != row["generator"] or abs((confidence or 0.0) - (row["confidence"] or 0.0)) > audit.TOLERANCE:
            continue
        parsed = json.loads(checked or "[]")
        if [c["verdict"] for c in parsed] != row["verdicts"]:
            continue
        found[json.dumps([sources, checked])] = (json.loads(sources or "[]"), parsed)
    if len(found) != 1:
        raise audit.Invalid(f"{len(found)} stored traces match this answer")
    return next(iter(found.values()))


def sentences(
    row: Mapping[str, Any],
    sources: Sequence[Mapping[str, Any]],
    checked: Sequence[Mapping[str, Any]],
    paths: Mapping[str, str],
) -> list[dict[str, Any]]:
    by_tag = {s["tag"]: s for s in sources}
    out = []
    for c in checked:
        cited = [by_tag[t] for t in c.get("cited") or [] if t in by_tag]
        if not cited:
            continue
        out.append(
            {
                "case_id": row["case_id"],
                "sentence_index": c["sentence_index"],
                "sentence": clean(c["sentence"]),
                "verdict": c["verdict"],
                "passages": [
                    {
                        "tag": s["tag"],
                        "document_id": s["document_id"],
                        "path": paths.get(s["document_id"], s["document_id"]),
                        "start": s["start"],
                        "end": s["end"],
                        "text": s["text"],
                    }
                    for s in cited
                ],
            }
        )
    return out


def collect(
    db: sqlite3.Connection, runs: Sequence[Path], questions: Mapping[str, str], dev: set[str]
) -> tuple[list[dict[str, Any]], Counter[str]]:
    seen: set[tuple[str, str]] = set()
    picked: list[tuple[str, Mapping[str, Any]]] = []
    for run in sorted(runs):
        rows = [json.loads(line) for line in run.read_text(encoding="utf-8").splitlines() if line.strip()]
        for row in candidates(rows, dev):
            if (row["case_id"], row["answer"]) not in seen:
                seen.add((row["case_id"], row["answer"]))
                picked.append((run.stem, row))
    wanted = sorted({questions[r["case_id"]] for _, r in picked})
    hits: dict[tuple[str, str], list[tuple[Any, ...]]] = defaultdict(list)
    for chunk in range(0, len(wanted), 500):
        part = wanted[chunk : chunk + 500]
        marks = ",".join("?" * len(part))
        for q, a, *rest in db.execute(
            f"select query, answer, sources, confidence, generator, claims from traces where query in ({marks})", part
        ):
            hits[q, a].append(tuple(rest))
    paths = dict(db.execute("select id, uri from documents"))
    records: list[dict[str, Any]] = []
    skipped: Counter[str] = Counter()
    for name, row in picked:
        try:
            sources, checked = trace(hits[questions[row["case_id"]], row["answer"]], row)
        except audit.Invalid:
            skipped["no single matching trace"] += 1
            continue
        found = sentences(row, sources, checked, paths)
        skipped["sentences without a resolving citation"] += len(checked) - len(found)
        records += [{**s, "run": name} for s in found]
    return records, skipped


def sample(records: Sequence[Mapping[str, Any]], size: int = SIZE) -> list[dict[str, Any]]:
    flagged = [r for r in records if r["verdict"] != "supported"]
    supported = [r for r in records if r["verdict"] == "supported"]
    room = max(0, size - len(flagged))
    taken = [supported[i] for i in audit.order(len(supported), SEED)[:room]]
    weight = len(supported) / len(taken) if taken else 0.0
    return [{**r, "weight": 1.0} for r in flagged] + [{**r, "weight": weight} for r in taken]


def card(item: Mapping[str, Any]) -> list[str]:
    lines = [f"## {item['item']}", "", "**Sentence**", "", audit.fence(item["sentence"]), "", "**Cited passages**", ""]
    return lines + [audit.passage(p["path"], p["text"], p["tag"]) for p in item["passages"]]


def sheet(title: str, items: Sequence[Mapping[str, Any]]) -> str:
    lines = [f"# {title}", "", "## Rubric", "", RUBRIC, ""]
    for item in items:
        lines += card(item)
    return "\n".join(lines).rstrip() + "\n"


def weighted_kappa(a: Sequence[str], b: Sequence[str], w: Sequence[float], labels: Sequence[str]) -> float:
    weights = np.asarray(w, dtype=float)
    total = weights.sum()
    if total == 0:
        return float("nan")
    x, y = np.asarray(a), np.asarray(b)
    observed = weights[x == y].sum() / total
    expected = sum((weights[x == k].sum() / total) * (weights[y == k].sum() / total) for k in labels)
    return float((observed - expected) / (1 - expected)) if expected < 1 else float("nan")


def binary(values: Sequence[str]) -> list[str]:
    return ["supported" if v == "supported" else "not" for v in values]


def recall(verifier: Sequence[str], human: Sequence[str], w: Sequence[float]) -> float:
    missed = sum(wi for v, h, wi in zip(verifier, human, w, strict=True) if h != "supported")
    caught = sum(wi for v, h, wi in zip(verifier, human, w, strict=True) if h != "supported" and v != "supported")
    return caught / missed if missed else float("nan")


def stratified(items: Sequence[Mapping[str, Any]], human: Mapping[str, str], measure: Any) -> stats.Estimate:
    strata: dict[str, list[int]] = defaultdict(list)
    for i, it in enumerate(items):
        strata[it["verdict"]].append(i)

    def score(idx: Sequence[int]) -> float:
        chosen = [items[i] for i in idx]
        return float(
            measure([c["verdict"] for c in chosen], [human[c["item"]] for c in chosen], [c["weight"] for c in chosen])
        )

    point = score(range(len(items)))
    rng = np.random.default_rng(BOOT_SEED)
    draws = [
        score([j for members in strata.values() for j in rng.choice(members, len(members))]) for _ in range(RESAMPLES)
    ]
    low, high = np.nanpercentile(draws, [2.5, 97.5])
    return stats.Estimate(point, float(low), float(high), len(items))


def analysis(items: Sequence[Mapping[str, Any]], human: Mapping[str, str]) -> list[str]:
    kept = [it for it in items if human[it["item"]] != "skip"]
    verifier = [it["verdict"] for it in kept]
    truth = [human[it["item"]] for it in kept]
    three = audit.kappa_interval(verifier, truth, LABELS)
    two = audit.kappa_interval(binary(verifier), binary(truth), ("supported", "not"))
    w3 = stratified(kept, human, lambda a, b, w: weighted_kappa(a, b, w, LABELS))
    w2 = stratified(kept, human, lambda a, b, w: weighted_kappa(binary(a), binary(b), w, ("supported", "not")))
    flagged = [t for v, t in zip(verifier, truth, strict=True) if v != "supported"]
    real = [v for v, t in zip(verifier, truth, strict=True) if t != "supported"]
    rec = stratified(kept, human, recall)
    lines = [
        f"Labelled {len(kept)} of {len(items)} items ({len(items) - len(kept)} skipped). Label type: human-labelled.",
        "",
        "| Measure | Sample | Weighted to the population |",
        "| --- | --- | --- |",
        f"| κ, three classes | {audit.interval(three)} | {audit.interval(w3)} |",
        f"| κ, supported vs not | {audit.interval(two)} | {audit.interval(w2)} |",
        f'| Precision of "not supported" | {audit.share(sum(t != "supported" for t in flagged), len(flagged))} '
        "| same (every flagged sentence is in the sample) |",
        f'| Recall of "not supported" | {audit.share(sum(v != "supported" for v in real), len(real))} '
        f"| {audit.interval(rec)} |",
        "",
        "Per stratum (stored verifier verdict), human labels:",
        "",
        "| Verifier said | Items | Weight | Human supported | Human partial | Human unsupported |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for verdict in LABELS:
        mine = [it for it in kept if it["verdict"] == verdict]
        count = Counter(human[it["item"]] for it in mine)
        weight = mine[0]["weight"] if mine else 0.0
        lines.append(
            f"| {verdict} | {len(mine)} | {weight:.2f} | "
            + " | ".join(audit.share(count[h], len(mine)) for h in LABELS)
            + " |"
        )
    return [*lines, ""]


def claim_rows(items: Sequence[Mapping[str, Any]], human: Mapping[str, str]) -> list[dict[str, Any]]:
    return [
        {
            "id": it["item"],
            "claim": it["sentence"],
            "label": human[it["item"]],
            "construction": f"answer-sentence:{it['verdict']}",
            "premise": {
                "document_id": it["passages"][0]["document_id"],
                "start": it["passages"][0]["start"],
                "text": "\n\n".join(p["text"] for p in it["passages"]),
            },
            "labeller": LABELLER,
        }
        for it in items
        if human[it["item"]] != "skip"
    ]

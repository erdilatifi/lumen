import argparse
import json
import random
from pathlib import Path
from typing import Any

import torch
from transformers import AutoModel, AutoModelForSequenceClassification, AutoTokenizer

NLI = "cross-encoder/nli-deberta-v3-xsmall"
EMBED = "sentence-transformers/all-MiniLM-L6-v2"
SEED = 2
STRATA = {"positive": 100, "deletion": 50, "swap": 50}
Item = dict[str, Any]


def read(path: Path) -> list[Item]:
    return [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]


def batches(rows: list[Any], size: int = 64) -> list[list[Any]]:
    return [rows[i : i + size] for i in range(0, len(rows), size)]


@torch.no_grad()
def entailment(rows: list[Item]) -> list[float]:
    tok = AutoTokenizer.from_pretrained(NLI)
    model = AutoModelForSequenceClassification.from_pretrained(NLI).eval()
    index = {v.lower(): k for k, v in model.config.id2label.items()}["entailment"]
    pairs = [(n, premise, r["removed"]) for n, r in enumerate(rows) for premise in [r["premise"], *r["kept"]]]
    out = [0.0] * len(rows)
    for batch in batches(pairs):
        enc = tok(
            [p for _, p, _ in batch],
            [h for _, _, h in batch],
            padding=True,
            truncation="only_first",
            max_length=512,
            return_tensors="pt",
        )
        probs = model(**enc).logits.softmax(-1)[:, index].tolist()
        for (n, _, _), value in zip(batch, probs, strict=True):
            out[n] = max(out[n], value)
    return out


@torch.no_grad()
def similarity(rows: list[Item]) -> list[float]:
    tok = AutoTokenizer.from_pretrained(EMBED)
    model = AutoModel.from_pretrained(EMBED).eval()
    texts = sorted({t for r in rows for t in [r["removed"], *r["kept"]]})
    vectors: dict[str, Any] = {}
    for batch in batches(texts):
        enc = tok(batch, padding=True, truncation=True, max_length=256, return_tensors="pt")
        hidden = model(**enc).last_hidden_state
        mask = enc["attention_mask"].unsqueeze(-1)
        pooled = torch.nn.functional.normalize((hidden * mask).sum(1) / mask.sum(1), dim=-1)
        vectors.update(zip(batch, pooled, strict=True))
    return [max(float(vectors[r["removed"]] @ vectors[s]) for s in r["kept"]) for r in rows]


def fit(scores: list[tuple[float, float]], supported: list[bool]) -> tuple[float, float]:
    wanted = [s for s, y in zip(scores, supported, strict=True) if y]
    others = [s for s, y in zip(scores, supported, strict=True) if not y]
    best: tuple[int, float, float] | None = None
    for t_nli in sorted({a for a, _ in wanted} | {float("inf")}):
        for t_sim in sorted({b for _, b in wanted} | {float("inf")}):
            if not all(a >= t_nli or b >= t_sim for a, b in wanted):
                continue
            cost = sum(a >= t_nli or b >= t_sim for a, b in others)
            if best is None or cost < best[0]:
                best = (cost, t_nli, t_sim)
    assert best is not None
    return best[1], best[2]


def main() -> None:
    parser = argparse.ArgumentParser(description="Filter deletion negatives and draw the blind label sample")
    parser.add_argument("--items", required=True)
    parser.add_argument("--pilot", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    items = read(Path(args.items))
    pilot = read(Path(args.pilot))
    read_before = {r["claim"] for r in pilot}
    by_key = {(i["claim"], i["kind"]): i for i in items}
    deletions_read = [r for r in pilot if r["kind"] == "deletion"]
    fitted = [{**by_key[(r["claim"], "deletion")], "supported": r["supported"]} for r in deletions_read]
    deletions = [i for i in items if i["kind"] == "deletion"]
    rows = fitted + deletions
    scores = list(zip(entailment(rows), similarity(rows), strict=True))
    t_nli, t_sim = fit(scores[: len(fitted)], [r["supported"] for r in fitted])
    drop = {
        (i["claim"], i["premise"])
        for i, (a, b) in zip(deletions, scores[len(fitted) :], strict=True)
        if a >= t_nli or b >= t_sim
    }
    kept = [i for i in items if i["kind"] != "deletion" or (i["claim"], i["premise"]) not in drop]
    for item in kept:
        item.pop("removed", None)
        item.pop("kept", None)
    (out / "items.jsonl").write_text("".join(json.dumps(i) + "\n" for i in kept), encoding="utf-8")
    rng = random.Random(SEED)
    sample: list[Item] = []
    for kind, count in STRATA.items():
        sample += rng.sample([i for i in kept if i["kind"] == kind and i["claim"] not in read_before], count)
    rng.shuffle(sample)
    (out / "sample.jsonl").write_text("".join(json.dumps(i) + "\n" for i in sample), encoding="utf-8")
    counts: dict[str, int] = {}
    for item in kept:
        counts[item["kind"]] = counts.get(item["kind"], 0) + 1
    report = {
        "t_nli": t_nli,
        "t_sim": t_sim,
        "pilot": len(fitted),
        "pilot_supported": sum(r["supported"] for r in fitted),
        "pilot_dropped": sum(a >= t_nli or b >= t_sim for a, b in scores[: len(fitted)]),
        "deletion_candidates": len(deletions),
        "deletion_dropped": len(drop),
        "kept": counts,
    }
    (out / "filter.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report), flush=True)


if __name__ == "__main__":
    main()

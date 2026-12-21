from __future__ import annotations

import json
import random
import re
import statistics
from collections.abc import Callable, Iterable, Sequence
from itertools import islice, product
from pathlib import Path
from typing import Any, NamedTuple, cast

from lumen_lab.aggrefact import balanced_accuracy
from lumen_lab.learnsim import metrics, s7
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, split
from lumen_lab.learnsim.pipeline import simulate

MAX_TOKENS = 512
MIN_PREMISE_TOKENS = 32
FILL_BATCH = 8
MEMORY_LIMIT = 2_000_000_000
ALPHA = 0.025
ARMS = ("none", "l1-recorded", "l1-base", "l3", "l1+l3")
HYPOTHESES: dict[str, dict[str, Any]] = {"h2": {}, "h5": {"adversary": "t3", "adversary_share": 0.25}}

Count = Callable[[str], int]


class Text(NamedTuple):
    windows: tuple[str, ...]
    claim: str


class Row(NamedTuple):
    windows: tuple[str, ...]
    claim: str
    label: float
    weight: float = 1.0


def cut_word(word: str, room: int, count: Count) -> list[str]:
    out = []
    while count(word) > room:
        low, high = 1, len(word) - 1
        while low < high:
            middle = (low + high + 1) // 2
            if count(word[:middle]) <= room:
                low = middle
            else:
                high = middle - 1
        out.append(word[:low])
        word = word[low:]
    return [*out, word]


def units(doc: str, room: int, count: Count) -> Iterable[str]:
    for sentence in re.split(r"(?<=[.!?])\s+", doc.strip()):
        if count(sentence) <= room:
            yield sentence
            continue
        for word in sentence.split():
            yield from cut_word(word, room, count)


def full_windows(doc: str, room: int, count: Count) -> list[str]:
    out: list[str] = []
    current = ""
    for unit in units(doc, room, count):
        joined = f"{current} {unit}" if current else unit
        if count(joined) <= room:
            current = joined
        else:
            out.append(current)
            current = unit
    if current:
        out.append(current)
    return out or [""]


def texts_for(
    pool: dict[str, list[Claim]],
    rows: dict[str, list[dict[str, Any]]],
    expected: dict[s7.Key, tuple[int, int]],
    tokenizer: Any,
) -> dict[s7.Key, Text]:
    import tokenizers

    plain = tokenizers.Tokenizer.from_str(tokenizer.to_str())
    plain.no_truncation()
    plain.no_padding()
    special = plain.num_special_tokens_to_add(True)

    def count(text: str) -> int:
        return len(plain.encode(text, add_special_tokens=False).ids)

    out: dict[s7.Key, Text] = {}
    for subset, claims in pool.items():
        for claim in claims:
            row = rows[subset][claim.index]
            if (int(row["label"]), len(row["doc"])) != expected[(subset, claim.index)]:
                raise ValueError(f"{subset} #{claim.index}: the dataset row does not match the shard")
            room = MAX_TOKENS - special - count(row["claim"])
            windows: tuple[str, ...] = ()
            if room >= MIN_PREMISE_TOKENS:
                windows = tuple(full_windows(row["doc"], room, count))
                longest = max(len(e.ids) for e in plain.encode_batch([(w, row["claim"]) for w in windows]))
                if longest > MAX_TOKENS:
                    raise ValueError(f"{subset} #{claim.index}: a window makes a pair of {longest} tokens")
            out[(subset, claim.index)] = Text(windows, row["claim"])
    return out


class FullLearner(s7.Learner):
    def __init__(self, base_folder: Path, threads: int = 4) -> None:
        super().__init__(base_folder, "head", threads)

    def load(self) -> Any:
        from lumen_lab.adapter.model import load_base

        return load_base(self.folder, MAX_TOKENS)

    def scores(self, claims: Sequence[Claim], texts: dict[s7.Key, Text]) -> dict[s7.Key, float]:
        keys = [(c.subset, c.index) for c in claims]
        pairs = [(window, texts[k].claim) for k in keys for window in texts[k].windows]
        values = iter(self.probabilities(pairs, FILL_BATCH))
        return {k: max(islice(values, len(texts[k].windows)), default=0.0) for k in keys}

    def best(self, row: Row) -> Any:
        from lumen_lab.adapter.fisher import log_odds

        model = self.base.model
        hidden = self.torch.stack([self.cache[(window, row.claim)] for window in row.windows])
        logits = model.classifier(model.pooler(hidden))
        supported, _ = log_odds(logits.detach(), self.base.supported_index)
        top = int(supported.argmax())
        return logits[top : top + 1]

    def train(self, rows: Sequence[Any], seed: int) -> None:
        from lumen_lab.adapter import train
        from lumen_lab.adapter.model import prepare

        if not rows:
            raise ValueError("training needs trusted labels")
        settings = train.Settings(mode="head", seed=seed)
        self.reset()
        rng = random.Random(settings.seed)
        self.base.model.eval()
        adapter = prepare(self.base.model, settings.mode, settings.seed, settings.rank, settings.alpha)
        self.fill([(window, row.claim) for row in rows for window in row.windows], FILL_BATCH)
        optimiser = self.torch.optim.AdamW(adapter.params, lr=settings.learning_rate, weight_decay=0.0)
        for _ in range(settings.epochs):
            for own, _replay in train.batches(rows, [], settings.batch, rng):
                optimiser.zero_grad(set_to_none=True)
                logits = self.torch.cat([self.best(row) for row in cast(list[Row], own)])
                loss = train.cross_entropy(logits, self.base.supported_index, own)
                (loss + train.penalty(adapter, None, settings.mu, settings.nu)).backward()
                optimiser.step()
        adapter.merge()
        self.dirty = True


def training_rows(labels: Sequence[tuple[int, Claim, bool]], texts: dict[s7.Key, Text]) -> list[Row]:
    found = ((texts[(claim.subset, claim.index)], said) for _, claim, said in labels)
    return [Row(text.windows, text.claim, float(said)) for text, said in found if text.windows]


def run(
    pool: dict[str, list[Claim]], cli: LumenCli, learner: Any, texts: dict[s7.Key, Text], seeds: Sequence[int]
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    items: list[dict[str, Any]] = []
    evaluated: dict[str, list[dict[str, list[dict[str, Any]]]]] = {}
    counts: dict[str, list[int]] = {}
    for hypothesis, changes in HYPOTHESES.items():
        for seed in seeds:
            collections = split(pool, seed)
            trace = simulate(collections, s7.config(seed, **changes), cli)
            labels = s7.released(trace)
            claims = s7.every(collections)
            learner.reset()
            base = learner.scores(claims, texts)
            learner.train(training_rows(labels, texts), seed)
            head = learner.scores(claims, texts)
            verdicts = {
                "none": [[c.pred for c in col.eval] for col in collections],
                "l1-recorded": s7.l1_verdicts(cli, trace, collections, None),
                "l1-base": s7.l1_verdicts(cli, trace, collections, base),
                "l3": [[int(head[(c.subset, c.index)] >= 0.5) for c in col.eval] for col in collections],
                "l1+l3": s7.l1_verdicts(cli, trace, collections, head),
            }
            evaluated.setdefault(hypothesis, []).append({a: s7.evaluate(collections, verdicts[a]) for a in ARMS})
            counts.setdefault(hypothesis, []).append(len(labels))
            for position, col in enumerate(collections):
                for row, claim in enumerate(col.eval):
                    key = (claim.subset, claim.index)
                    items.append(
                        {
                            "hypothesis": hypothesis,
                            "seed": seed,
                            "collection": col.name,
                            "index": claim.index,
                            "label": claim.label,
                            "windows": len(texts[key].windows),
                            "scores": {"recorded": claim.score, "base": base[key], "head": head[key]},
                            "preds": {a: int(verdicts[a][position][row]) for a in ARMS},
                        }
                    )
    reported = {h: {arm: s7.mean_bacc(s7.pooled(runs, arm)) for arm in ARMS} for h, runs in evaluated.items()}
    return items, {"mean_bacc": reported, "trusted_labels": counts}


def sign_flip(differences: Sequence[float]) -> dict[str, float]:
    observed = sum(differences)
    totals = [
        sum(sign * value for sign, value in zip(signs, differences, strict=True))
        for signs in product((1, -1), repeat=len(differences))
    ]
    return {
        "gain_p": sum(t >= observed - 1e-9 for t in totals) / len(totals),
        "loss_p": sum(t <= observed + 1e-9 for t in totals) / len(totals),
    }


Cells = dict[tuple[str, int], dict[str, dict[str, Any]]]


def cells(items: Sequence[dict[str, Any]], hypothesis: str) -> Cells:
    grouped: dict[tuple[str, int], list[dict[str, Any]]] = {}
    for item in items:
        if item["hypothesis"] == hypothesis:
            grouped.setdefault((item["collection"], item["seed"]), []).append(item)
    out: Cells = {}
    for key, rows in sorted(grouped.items()):
        labels = [r["label"] for r in rows]
        out[key] = {}
        for arm in ARMS:
            preds = [r["preds"][arm] for r in rows]
            bacc = balanced_accuracy(labels, preds)
            out[key][arm] = {
                "bacc": None if bacc is None else 100 * bacc,
                "risk": metrics.false_support_risk(labels, preds),
            }
    return out


def mean_of(found: Cells, arm: str) -> float:
    return statistics.fmean(c[arm]["bacc"] for c in found.values() if c[arm]["bacc"] is not None)


def complete(found: Cells, seeds: Sequence[int], collections: Sequence[str]) -> bool:
    wanted = {(name, seed) for name in collections for seed in seeds}
    return set(found) == wanted and all(c[a]["bacc"] is not None for c in found.values() for a in ARMS)


def h2_verdict(gain: float, p: dict[str, float]) -> str:
    if gain >= s7.H2_GAIN and p["gain_p"] < ALPHA:
        return "win"
    if gain <= -s7.H2_GAIN and p["loss_p"] < ALPHA:
        return "loss"
    return "tie"


def recompute(
    items: Sequence[dict[str, Any]], seeds: Sequence[int], collections: Sequence[str], peak_rss_bytes: int
) -> dict[str, Any]:
    over_memory = peak_rss_bytes > MEMORY_LIMIT
    out: dict[str, Any] = {"over_memory": over_memory}

    found = cells(items, "h2")
    means = {arm: mean_of(found, arm) for arm in ARMS}
    gain = means["l1+l3"] - means["l1-base"]
    per_collection: dict[str, list[float]] = {}
    for (name, _), cell in found.items():
        if cell["l1+l3"]["bacc"] is not None and cell["l1-base"]["bacc"] is not None:
            per_collection.setdefault(name, []).append(cell["l1+l3"]["bacc"] - cell["l1-base"]["bacc"])
    differences = {name: statistics.fmean(values) for name, values in per_collection.items()}
    p = sign_flip(list(differences.values()))
    verdict = h2_verdict(gain, p) if complete(found, seeds, collections) else "inconclusive"
    if verdict == "win" and over_memory:
        verdict = "tie"
    out["h2"] = {
        "mean_bacc": means,
        "gain_over_l1_base": gain,
        "gain_over_l1_recorded": means["l1+l3"] - means["l1-recorded"],
        "per_collection": differences,
        **p,
        "verdict": verdict,
        "passes": verdict == "win",
    }

    found = cells(items, "h5")
    means = {arm: mean_of(found, arm) for arm in ARMS}
    risks = {arm: [c[arm]["risk"] or 0.0 for c in found.values()] for arm in ARMS}
    over = {arm: sum(r > s7.RISK_CAP for r in values) for arm, values in risks.items()}
    if not complete(found, seeds, collections):
        verdict = "inconclusive"
    elif over["l1+l3"]:
        verdict = "loss"
    else:
        verdict = "win" if means["l1+l3"] >= means["none"] and not over_memory else "tie"
    out["h5"] = {
        "mean_bacc": means,
        "max_risk": {arm: max(values) for arm, values in risks.items()},
        "collection_seeds": len(found),
        "collection_seeds_over_cap": over,
        "verdict": verdict,
        "passes": verdict == "win",
    }
    return out


def save(items: Sequence[dict[str, Any]], path: Path) -> None:
    path.write_text("".join(json.dumps(i, sort_keys=True) + "\n" for i in items), encoding="utf-8", newline="\n")


def load(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]

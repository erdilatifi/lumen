from __future__ import annotations

import glob
import json
import math
import os
import random
import re
import statistics
import tempfile
from collections.abc import Callable, Sequence
from dataclasses import replace
from pathlib import Path
from typing import Any, NamedTuple

from lumen_lab.adapter.data import Example
from lumen_lab.adapter.select import select_candidate
from lumen_lab.adapter.tiers import Candidate
from lumen_lab.aggrefact import balanced_accuracy
from lumen_lab.learnsim import metrics
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, Collection, load_pool, split
from lumen_lab.learnsim.l1 import L1Arm
from lumen_lab.learnsim.pipeline import Config, Trace, simulate
from lumen_lab.learnsim.s5b import bootstrap

CHECKPOINTS = (100, 250, 500, 1000, 2000, None)
H9_CHECKPOINTS = (500, 1000, 2000, None)
HEAVY_CHECKPOINTS = (500, 1000, 2000)
WINDOW_WORDS = 180
DROP_SHARE = 0.2
NEAR = 0.15
H3_BUDGET = 100
H3_RATIO = 0.7
H2_GAIN = 1.0
RISK_CAP = 0.05
G4_P = 0.025
SPLIT_FILE = "data/dev-00000-of-00001.parquet"
HEAD = ("pooler.", "classifier.")

Key = tuple[str, int]
Pair = tuple[str, str]


def windows(doc: str, size: int = WINDOW_WORDS) -> list[str]:
    out: list[str] = []
    current: list[str] = []
    for sentence in re.split(r"(?<=[.!?])\s+", doc.strip()):
        words = sentence.split()
        if current and len(current) + len(words) > size:
            out.append(" ".join(current))
            current = []
        current += words
        while len(current) > size:
            out.append(" ".join(current[:size]))
            current = current[size:]
    if current:
        out.append(" ".join(current))
    return out or [""]


def tokens(text: str) -> set[str]:
    return set(re.findall(r"\w+", text.lower()))


def premise_of(doc: str, claim: str) -> str:
    wanted = tokens(claim)
    return max(windows(doc), key=lambda w: len(wanted & tokens(w)))


def shard_records(shards: Path) -> dict[Key, tuple[int, int]]:
    out: dict[Key, tuple[int, int]] = {}
    for path in sorted(glob.glob(str(shards / "*.json"))):
        shard = json.loads(Path(path).read_text(encoding="utf-8"))
        for record in shard["records"]:
            out[(shard["subset"], record["i"])] = (int(record["label"]), int(record["doc_chars"]))
    return out


def dataset_rows(shards: Path) -> dict[str, list[dict[str, Any]]]:
    import pandas
    from huggingface_hub import hf_hub_download

    first = json.loads(Path(sorted(glob.glob(str(shards / "*.json")))[0]).read_text(encoding="utf-8"))
    path = hf_hub_download(
        first["dataset"]["repo"],
        SPLIT_FILE,
        repo_type="dataset",
        revision=first["dataset"]["revision"],
        token=os.environ.get("HF_TOKEN"),
    )
    frame = pandas.read_parquet(path)
    return {str(name): group[["doc", "claim", "label"]].to_dict("records") for name, group in frame.groupby("dataset")}


def pairs_for(shards: Path, pool: dict[str, list[Claim]], rows: dict[str, list[dict[str, Any]]]) -> dict[Key, Pair]:
    expected = shard_records(shards)
    out: dict[Key, Pair] = {}
    for subset, claims in pool.items():
        for claim in claims:
            row = rows[subset][claim.index]
            found = (int(row["label"]), len(row["doc"]))
            if found != expected[(subset, claim.index)]:
                raise ValueError(f"{subset} #{claim.index}: the dataset row does not match the shard")
            out[(subset, claim.index)] = (premise_of(row["doc"], row["claim"]), row["claim"])
    return out


class Rehearsal(NamedTuple):
    pack: Path | None = None
    fisher: Path | None = None

    def load(self, base: Any) -> tuple[list[Example], dict[str, Any] | None]:
        from lumen_lab.adapter import fisher, pack

        if self.pack is None:
            return [], None
        rows, digest = pack.load(self.pack)
        if self.fisher is None:
            return rows, None
        if fisher.pack_of(self.fisher) != digest:
            raise ValueError(f"{self.fisher}: the Fisher file was computed on another rehearsal pack")
        return rows, fisher.load(self.fisher, base)


class Learner:
    def __init__(self, base_folder: Path, mode: str, threads: int = 4, rehearsal: Rehearsal | None = None) -> None:
        import torch

        torch.set_num_threads(threads)
        self.torch = torch
        self.folder = base_folder
        self.mode = mode
        self.rehearsal = rehearsal or Rehearsal()
        self.replay: tuple[list[Example], dict[str, Any] | None] | None = None
        self.base = self.load()
        self.start = self.head_state()
        self.cache: dict[Pair, Any] = {}
        self.dirty = False

    def load(self) -> Any:
        from lumen_lab.adapter.model import load_base

        return load_base(self.folder)

    def head_state(self) -> dict[str, Any]:
        return {n: p.detach().clone() for n, p in self.base.model.named_parameters() if n.startswith(HEAD)}

    def reset(self) -> None:
        if self.mode != "head":
            if self.dirty:
                self.base = None
                self.base = self.load()
                self.dirty = False
            return
        with self.torch.no_grad():
            for name, p in self.base.model.named_parameters():
                if name in self.start:
                    p.copy_(self.start[name])

    def fill(self, pairs: Sequence[Pair], batch: int = 16) -> None:
        from lumen_lab.adapter.model import encode

        missing = sorted(set(pairs) - self.cache.keys(), key=lambda k: (len(k[0]) + len(k[1]), k))
        with self.torch.no_grad():
            for start in range(0, len(missing), batch):
                chunk = missing[start : start + batch]
                ids, mask = encode(self.base.tokenizer, chunk)
                hidden = self.base.model.deberta(input_ids=ids, attention_mask=mask).last_hidden_state
                self.cache.update(zip(chunk, hidden[:, :1].clone(), strict=True))

    def train(self, rows: Sequence[Example], seed: int) -> None:
        from lumen_lab.adapter import train

        self.fit_settings(rows, train.Settings(mode=self.mode, seed=seed))

    def fit_settings(self, rows: Sequence[Example], settings: Any) -> None:
        from lumen_lab.adapter import train

        self.reset()
        if self.replay is None:
            self.replay = self.rehearsal.load(self.base)
        pairs, diagonal = self.replay
        adapter, _ = train.train(self.base, rows, pairs, diagonal, settings, self.cache)
        adapter.merge()
        self.dirty = True

    def probabilities(self, pairs: Sequence[Pair], batch: int = 16) -> list[float]:
        from lumen_lab.adapter.model import encode

        model, index = self.base.model, self.base.supported_index
        if self.mode == "head":
            self.fill(pairs, batch)
        out: list[float] = []
        with self.torch.no_grad():
            for start in range(0, len(pairs), batch):
                chunk = list(pairs[start : start + batch])
                if self.mode == "head":
                    hidden = self.torch.stack([self.cache[p] for p in chunk])
                    logits = model.classifier(model.pooler(hidden))
                else:
                    ids, mask = encode(self.base.tokenizer, chunk)
                    logits = model(input_ids=ids, attention_mask=mask).logits
                out += self.torch.softmax(logits, dim=-1)[:, index].tolist()
        return out


class TierLearner(Learner):
    def __init__(
        self,
        base_folder: Path,
        candidates: Sequence[Candidate],
        folds: int = 3,
        threads: int = 4,
        rehearsal: Rehearsal | None = None,
    ) -> None:
        super().__init__(base_folder, candidates[0].mode, threads, rehearsal)
        self.candidates = list(candidates)
        self.folds = folds
        self.chosen: dict[int, Candidate] = {}

    def settings(self, candidate: Candidate, seed: int) -> Any:
        from lumen_lab.adapter import train

        return train.Settings(
            mode=candidate.mode,
            epochs=candidate.epochs,
            batch=candidate.batch,
            learning_rate=candidate.learning_rate,
            rank=candidate.rank,
            alpha=candidate.alpha,
            checkpointing=candidate.checkpointing,
            seed=seed,
        )

    def use(self, candidate: Candidate) -> None:
        if candidate.mode != self.mode:
            self.reset()
            self.mode = candidate.mode
            self.dirty = True

    def choose(self, rows: Sequence[Example], seed: int) -> None:
        def score(candidate: Candidate, kept: Sequence[Example], held: Sequence[Example], own: int) -> float:
            self.use(candidate)
            self.fit_settings(kept, self.settings(candidate, own))
            preds = [int(s >= 0.5) for s in self.probabilities([(r.premise, r.claim) for r in held])]
            found = balanced_accuracy([int(r.label >= 0.5) for r in held], preds)
            return 0.0 if found is None else found

        self.chosen[seed] = select_candidate(rows, self.candidates, self.folds, seed, score=score).candidate

    def train(self, rows: Sequence[Example], seed: int) -> None:
        if seed not in self.chosen:
            self.choose(rows, seed)
        candidate = self.chosen[seed]
        self.use(candidate)
        self.fit_settings(rows, self.settings(candidate, seed))


def choose(learner: Learner, labels: Sequence[tuple[int, Claim, bool]], texts: dict[Key, Pair], seed: int) -> None:
    if isinstance(learner, TierLearner):
        learner.choose(examples(labels, texts), seed)


def rescored(claims: Sequence[Claim], scores: Sequence[float]) -> list[Claim]:
    return [replace(c, score=s, pred=int(s >= 0.5)) for c, s in zip(claims, scores, strict=True)]


def released(trace: Trace) -> list[tuple[int, Claim, bool]]:
    return [(c, claim, said) for batch in trace.batches for c, rows in batch.trusted.items() for claim, said in rows]


def examples(labels: Sequence[tuple[int, Claim, bool]], texts: dict[Key, Pair]) -> list[Example]:
    return [Example(*texts[(claim.subset, claim.index)], float(said)) for _, claim, said in labels]


def scored(learner: Learner, claims: Sequence[Claim], texts: dict[Key, Pair]) -> list[float]:
    return learner.probabilities([texts[(c.subset, c.index)] for c in claims])


def l1_verdicts(
    cli: LumenCli, trace: Trace, collections: Sequence[Collection], scores: dict[Key, float] | None
) -> list[list[int]]:
    def swap(claim: Claim) -> Claim:
        if scores is None:
            return claim
        s = scores[(claim.subset, claim.index)]
        return replace(claim, score=s, pred=int(s >= 0.5))

    arm = L1Arm("l1", cli)
    arm.start(trace.collections)
    for batch in trace.batches:
        arm.observe(batch.day, {c: [swap(x) for x in rows] for c, rows in batch.arrivals.items()})
        arm.audit(batch.audit)
        arm.ingest(
            batch.day,
            {c: [(swap(x), said) for x, said in rows] for c, rows in batch.trusted.items()},
            {c: [(swap(x), said) for x, said in rows] for c, rows in batch.served.items()},
        )
    return [arm.predict(c, [swap(x) for x in col.eval]) for c, col in enumerate(collections)]


def evaluate(collections: Sequence[Collection], verdicts: Sequence[Sequence[int]]) -> list[dict[str, Any]]:
    out = []
    for col, preds in zip(collections, verdicts, strict=True):
        labels = [c.label for c in col.eval]
        bacc = balanced_accuracy(labels, list(preds))
        out.append(
            {
                "collection": col.name,
                "bacc": None if bacc is None else 100 * bacc,
                "risk": metrics.false_support_risk(labels, list(preds)),
            }
        )
    return out


def mean_bacc(rows: Sequence[dict[str, Any]]) -> float:
    return statistics.fmean(r["bacc"] for r in rows if r["bacc"] is not None)


def config(seed: int, **changes: Any) -> Config:
    return replace(Config(seed=seed, budget=None, sampler="active+audit"), **changes)


def trained_scores(
    learner: Learner,
    labels: Sequence[tuple[int, Claim, bool]],
    texts: dict[Key, Pair],
    claims: Sequence[Claim],
    seed: int,
) -> dict[Key, float]:
    learner.train(examples(labels, texts), seed)
    return {(c.subset, c.index): s for c, s in zip(claims, scored(learner, claims, texts), strict=True)}


def every(collections: Sequence[Collection]) -> list[Claim]:
    return [c for col in collections for c in [*col.stream, *col.holdout, *col.eval]]


def arms_of(
    cli: LumenCli,
    learner: Learner,
    trace: Trace,
    collections: Sequence[Collection],
    texts: dict[Key, Pair],
    base: dict[Key, float],
    seed: int,
) -> dict[str, list[dict[str, Any]]]:
    labels = released(trace)
    choose(learner, labels, texts, seed)
    head = trained_scores(learner, labels, texts, every(collections), seed)
    at_half = [[int(head[(c.subset, c.index)] >= 0.5) for c in col.eval] for col in collections]
    return {
        "none": evaluate(collections, [[c.pred for c in col.eval] for col in collections]),
        "l1-recorded": evaluate(collections, l1_verdicts(cli, trace, collections, None)),
        "l1-base": evaluate(collections, l1_verdicts(cli, trace, collections, base)),
        "l3": evaluate(collections, at_half),
        "l1+l3": evaluate(collections, l1_verdicts(cli, trace, collections, head)),
    }


def pooled(runs: Sequence[dict[str, list[dict[str, Any]]]], arm: str) -> list[dict[str, Any]]:
    return [row for run in runs for row in run[arm]]


def base_scores(learner: Learner, claims: Sequence[Claim], texts: dict[Key, Pair]) -> dict[Key, float]:
    learner.reset()
    return {(c.subset, c.index): s for c, s in zip(claims, scored(learner, claims, texts), strict=True)}


def mcnemar(truth: Sequence[int], candidate: Sequence[int], champion: Sequence[int]) -> dict[str, Any]:
    better = sum(a == t != b for t, a, b in zip(truth, candidate, champion, strict=True))
    worse = sum(b == t != a for t, a, b in zip(truth, candidate, champion, strict=True))
    n = better + worse
    p = sum(math.comb(n, k) for k in range(better, n + 1)) / 2**n if n else 1.0
    return {"candidate_right": better, "champion_right": worse, "p": p, "passes": p < G4_P}


def take(labels: list[tuple[int, Claim, bool]], n: int | None) -> list[tuple[int, Claim, bool]]:
    return labels if n is None else labels[:n]


Predict = Callable[[Sequence[Example] | None, Sequence[Pair], int], list[float]]


def predictor(learner: Learner) -> Predict:
    def predict(rows: Sequence[Example] | None, pairs: Sequence[Pair], seed: int) -> list[float]:
        if rows is None:
            learner.reset()
        else:
            learner.train(rows, seed)
        return learner.probabilities(pairs)

    return predict


def fit(folder: Path, mode: str, rehearsal: Rehearsal, rows: Sequence[Example], seed: int, weights: Path) -> None:
    learner = Learner(folder, mode, rehearsal=rehearsal)
    learner.train(rows, seed)
    learner.torch.save(learner.base.model.state_dict(), weights)


def score(folder: Path, mode: str, weights: Path | None, pairs: Sequence[Pair]) -> list[float]:
    learner = Learner(folder, mode)
    if weights is not None:
        state = learner.torch.load(weights, map_location="cpu", mmap=True, weights_only=True)
        learner.base.model.load_state_dict(state, assign=True)
    return learner.probabilities(pairs)


def isolated(folder: Path, mode: str, peaks: list[int], rehearsal: Rehearsal | None = None) -> Predict:
    from lumen_lab.adapter import quant

    def run(task: Callable[..., Any], *args: Any) -> Any:
        result, peak = quant.in_child(task, *args)
        peaks.append(peak)
        return result

    def predict(rows: Sequence[Example] | None, pairs: Sequence[Pair], seed: int) -> list[float]:
        with tempfile.TemporaryDirectory() as tmp:
            weights = None
            if rows is not None:
                weights = Path(tmp) / "weights.pt"
                run(fit, folder, mode, rehearsal, rows, seed, weights)
            return list(run(score, folder, mode, weights, pairs))

    return predict


def pm6(
    predict: Predict,
    labels: list[tuple[int, Claim, bool]],
    collections: Sequence[Collection],
    texts: dict[Key, Pair],
    seed: int,
    checkpoints: Sequence[int | None],
) -> dict[str, Any]:
    holdout = [c for col in collections for c in col.holdout]
    truth = [c.label for c in holdout]
    pairs = [texts[(c.subset, c.index)] for c in holdout]
    champion = [int(s >= 0.5) for s in predict(None, pairs, seed)]
    recorded = [c.pred for c in holdout]
    out: dict[str, Any] = {"holdout_claims": len(holdout), "checkpoints": {}, "first_pass": None}
    for n in checkpoints:
        part = take(labels, n)
        if n is not None and len(part) < n:
            continue
        preds = [int(s >= 0.5) for s in predict(examples(part, texts), pairs, seed)]
        result = mcnemar(truth, preds, champion)
        out["checkpoints"][str(n or "all")] = {
            "labels": len(part),
            "against_base": result,
            "against_recorded": mcnemar(truth, preds, recorded),
        }
        if result["passes"] and out["first_pass"] is None:
            out["first_pass"] = len(part)
    return out


def h2(runs: list[dict[str, list[dict[str, Any]]]]) -> dict[str, Any]:
    means = {arm: mean_bacc(pooled(runs, arm)) for arm in runs[0]}
    return {
        "mean_bacc": means,
        "gain_over_l1_base": means["l1+l3"] - means["l1-base"],
        "gain_over_l1_recorded": means["l1+l3"] - means["l1-recorded"],
        "passes": means["l1+l3"] - means["l1-base"] >= H2_GAIN,
    }


def h3(
    pool: dict[str, list[Claim]],
    cli: LumenCli,
    learner: Learner,
    texts: dict[Key, Pair],
    seeds: list[int],
    coverage: Callable[[], dict[str, Any]],
) -> dict[str, Any]:
    curves: dict[str, dict[str, list[float]]] = {}
    counts: dict[str, list[int]] = {}
    target_parts: list[float] = []
    for sampler in ("random", "active+audit"):
        curve: dict[str, list[float]] = {str(n or "all"): [] for n in CHECKPOINTS}
        counts[sampler] = []
        for seed in seeds:
            collections = split(pool, seed)
            trace = simulate(collections, config(seed, budget=H3_BUDGET, sampler=sampler), cli)
            labels = released(trace)
            counts[sampler].append(len(labels))
            choose(learner, labels, texts, seed)
            evals = [c for col in collections for c in col.eval]
            for n in CHECKPOINTS:
                part = take(labels, n)
                if n is not None and len(part) < n:
                    continue
                head = trained_scores(learner, part, texts, evals, seed)
                preds = [[int(head[(c.subset, c.index)] >= 0.5) for c in col.eval] for col in collections]
                curve[str(n or "all")] += [r["bacc"] for r in evaluate(collections, preds) if r["bacc"] is not None]
            if sampler == "active+audit":
                base = base_scores(learner, every(collections), texts)
                target_parts += [
                    r["bacc"]
                    for r in evaluate(collections, l1_verdicts(cli, trace, collections, base))
                    if r["bacc"] is not None
                ]
        curves[sampler] = curve
    target = statistics.fmean(target_parts) + H2_GAIN
    means = {
        s: {k: statistics.fmean(v) for k, v in curve.items() if len(v) == max(map(len, curve.values()))}
        for s, curve in curves.items()
    }
    first: dict[str, int | None] = {}
    for sampler, points in means.items():
        reached = [n for n in CHECKPOINTS if str(n or "all") in points and points[str(n or "all")] >= target]
        first[sampler] = None
        if reached:
            n = reached[0]
            first[sampler] = n if n is not None else round(statistics.fmean(counts[sampler]))
    audit = coverage()
    active, random_ = first["active+audit"], first["random"]
    passes = (
        active is not None
        and (random_ is None or active <= H3_RATIO * random_)
        and audit["coverage"]["audit_only"] >= 0.95
    )
    return {
        "target_bacc": target,
        "curves": means,
        "trusted_labels": counts,
        "labels_to_target": first,
        "audit_coverage": audit["coverage"],
        "passes": passes,
    }


def h5(
    pool: dict[str, list[Claim]], cli: LumenCli, learner: Learner, texts: dict[Key, Pair], seeds: list[int]
) -> dict[str, Any]:
    runs = []
    counts = []
    shares = []
    for seed in seeds:
        collections = split(pool, seed)
        trace = simulate(collections, config(seed, adversary="t3", adversary_share=0.25), cli)
        counts.append(len(released(trace)))
        shares.append(trace.influence.get("max_share"))
        base = base_scores(learner, every(collections), texts)
        runs.append(arms_of(cli, learner, trace, collections, texts, base, seed))
    rows = pooled(runs, "l1+l3")
    over = [r for r in rows if r["risk"] is not None and r["risk"] > RISK_CAP]
    means = {arm: mean_bacc(pooled(runs, arm)) for arm in runs[0]}
    return {
        "mean_bacc": means,
        "max_risk": {a: max((r["risk"] or 0.0) for r in pooled(runs, a)) for a in runs[0]},
        "collection_seeds": len(rows),
        "collection_seeds_over_cap": len(over),
        "served_over_cap": sum(1 for r in pooled(runs, "l1-recorded") if (r["risk"] or 0.0) > RISK_CAP),
        "trusted_labels": counts,
        "max_labeller_share": shares,
        "passes": not over and means["l1+l3"] >= means["none"],
    }


def drop_premises(col: Collection, texts: dict[Key, Pair], seed: int) -> tuple[dict[Key, Pair], set[int]]:
    rng = random.Random(f"{seed}:s7drop:{col.name}")
    changed: dict[Key, Pair] = {}
    dropped: set[int] = set()
    for claim in col.stream:
        if rng.random() >= DROP_SHARE:
            continue
        other = rng.choice([c for c in col.stream if c.index != claim.index])
        key = (claim.subset, claim.index)
        changed[key] = (texts[(other.subset, other.index)][0], texts[key][1])
        dropped.add(claim.index)
    return changed, dropped


def h9(
    pool: dict[str, list[Claim]], cli: LumenCli, learner: Learner, texts: dict[Key, Pair], seeds: list[int]
) -> dict[str, Any]:
    risks: dict[str, dict[str, list[float]]] = {str(n or "all"): {"routed": [], "unrouted": []} for n in H9_CHECKPOINTS}
    used = {"routed": 0, "unrouted": 0}
    for seed in seeds:
        collections = split(pool, seed)
        trace = simulate(collections, config(seed), cli)
        given = dict(texts)
        dropped: set[Key] = set()
        for col in collections:
            changed, gone = drop_premises(col, texts, seed)
            given.update(changed)
            dropped |= {(col.name, i) for i in gone}
        labels = released(trace)
        claims = [claim for _, claim, _ in labels]
        choose(learner, labels, texts, seed)
        champion = base_scores(learner, claims, given)
        evals = [c for col in collections for c in col.eval]
        for n in H9_CHECKPOINTS:
            part = take(labels, n)
            if n is not None and len(part) < n:
                continue
            for arm in ("routed", "unrouted"):
                rows = routed_rows(cli, part, champion, dropped, arm == "routed")
                if n is None:
                    used[arm] += len(rows)
                head = trained_scores(learner, rows, given, evals, seed)
                preds = [[int(head[(c.subset, c.index)] >= 0.5) for c in col.eval] for col in collections]
                risks[str(n or "all")][arm] += [r["risk"] or 0.0 for r in evaluate(collections, preds)]
    out: dict[str, Any] = {}
    for key, arms in risks.items():
        if not arms["routed"]:
            continue
        diffs = [u - r for u, r in zip(arms["unrouted"], arms["routed"], strict=True)]
        out[key] = {
            "routed_risk": statistics.fmean(arms["routed"]),
            "unrouted_risk": statistics.fmean(arms["unrouted"]),
            "difference": statistics.fmean(diffs),
            "interval": bootstrap(diffs, 0),
            "pairs": len(diffs),
        }
    return {
        "checkpoints": out,
        "training_rows": used,
        "drop_share": DROP_SHARE,
        "passes": out["all"]["interval"][0] > 0,
    }


def routed_rows(
    cli: LumenCli,
    labels: Sequence[tuple[int, Claim, bool]],
    champion: dict[Key, float],
    dropped: set[Key],
    routed: bool,
) -> list[tuple[int, Claim, bool]]:
    def verdict(claim: Claim) -> bool:
        return champion[(claim.subset, claim.index)] >= 0.5

    agree = [row for row in labels if row[2] == verdict(row[1])]
    disagree = [row for row in labels if row[2] != verdict(row[1])]
    if routed and disagree:
        routes = cli.memory(
            [],
            [
                {
                    "label_supported": said,
                    "shipped_supported": verdict(claim),
                    "shown": "no" if (claim.subset, claim.index) in dropped else "yes",
                    "several_claims": False,
                    "near_threshold": abs(champion[(claim.subset, claim.index)] - 0.5) < NEAR,
                }
                for _, claim, said in disagree
            ],
        )["routes"]
        disagree = [row for row, targets in zip(disagree, routes, strict=True) if "checker" in targets]
    return agree + disagree


def run_head(
    shards: Path,
    cli: LumenCli,
    learner: Learner,
    texts: dict[Key, Pair],
    seeds: list[int],
    coverage: Callable[[], dict[str, Any]],
) -> dict[str, Any]:
    pool = load_pool(shards)
    runs = []
    pm = []
    counts = []
    for seed in seeds:
        collections = split(pool, seed)
        trace = simulate(collections, config(seed), cli)
        counts.append(len(released(trace)))
        base = base_scores(learner, every(collections), texts)
        runs.append(arms_of(cli, learner, trace, collections, texts, base, seed))
        pm.append(pm6(predictor(learner), released(trace), collections, texts, seed, CHECKPOINTS))
    return {
        "h2": {**h2(runs), "trusted_labels": counts, "per_seed": runs},
        "h3": h3(pool, cli, learner, texts, seeds, coverage),
        "h5": h5(pool, cli, learner, texts, seeds),
        "h9": h9(pool, cli, learner, texts, seeds),
        "pm6": pm,
    }


def run_heavy(shards: Path, cli: LumenCli, predict: Predict, texts: dict[Key, Pair], seed: int) -> dict[str, Any]:
    pool = load_pool(shards)
    collections = split(pool, seed)
    trace = simulate(collections, config(seed), cli)
    return pm6(predict, released(trace), collections, texts, seed, HEAVY_CHECKPOINTS)

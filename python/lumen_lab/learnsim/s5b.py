import math
import random
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path
from typing import Any

from lumen_lab.learnsim import metrics
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, Collection, load_pool, split
from lumen_lab.learnsim.pipeline import Config, Item, Trace, simulate

REPEAT_P = 0.5
DROP_SHARE = 0.2
CHECKPOINTS = (50, 100, 200, None)
BOOTSTRAP = 1000
NEAR = 0.15
BUDGETS: tuple[tuple[str, int | None], ...] = (("all", None), ("10", 10))


def base(seed: int, budget: int | None) -> Config:
    return Config(seed=seed, budget=budget, sampler="active+audit")


def repeat_stream(col: Collection, seed: int) -> Collection:
    rng = random.Random(f"{seed}:repeat:{col.name}")
    seen: list[Claim] = []
    weights: list[float] = []
    out: list[Claim] = []
    for claim in col.stream:
        while seen and rng.random() < REPEAT_P:
            out.append(rng.choices(seen, weights=weights)[0])
        out.append(claim)
        seen.append(claim)
        weights.append(1.0 / len(seen))
    return Collection(col.name, out, col.holdout, col.eval)


def known_on(item: Item, day: int) -> tuple[bool, float, list[tuple[int, bool]]] | None:
    state = None
    for when, status, trusted, pessimistic, votes in item.history:
        if when >= day:
            break
        state = (status, trusted, pessimistic, votes)
    if state is None or state[0] != "trusted" or state[1] is None:
        return None
    return state[1], state[2], item.votes[: state[3]]


def entry_of(known: Sequence[tuple[bool, float, list[tuple[int, bool]]]]) -> dict[str, Any] | None:
    values = {supported for supported, _, _ in known}
    if len(values) != 1:
        return None
    supported, pessimistic, _ = known[-1]
    return {
        "supported": supported,
        "supporting_blind": len({k for _, _, votes in known for k, said in votes if said}),
        "pessimistic": pessimistic,
    }


Row = tuple[int, Claim, dict[str, Any] | None, bool, int, Item | None]


def arrival_items(trace: Trace) -> list[Item | None]:
    out: list[Item | None] = []
    drawn = iter(trace.items)
    for _, _, _, _, audit, active in trace.stream_units:
        out.append(next(drawn) if audit or active else None)
    return out


def memory_rows(trace: Trace) -> list[Row]:
    labelled: dict[tuple[int, int], list[Item]] = {}
    for item in trace.items:
        if item.history:
            labelled.setdefault((item.collection, item.claim.index), []).append(item)
    seen: set[tuple[int, int]] = set()
    rows: list[Row] = []
    own = iter(arrival_items(trace))
    for batch in trace.batches:
        for c, arrivals in batch.arrivals.items():
            for claim in arrivals:
                arrived = next(own)
                key = (c, claim.index)
                repeated = key in seen
                seen.add(key)
                if not repeated:
                    continue
                states = [known_on(i, batch.day) for i in labelled.get(key, [])]
                known = [s for s in states if s is not None]
                rows.append((c, claim, entry_of(known) if known else None, bool(known), batch.day, arrived))
    return rows


def rate(wrong: int, total: int) -> float | None:
    return wrong / total if total else None


def released(item: Item) -> tuple[int, bool] | None:
    for day, status, trusted, _, _ in item.history:
        if status == "trusted" and trusted is not None:
            return day, trusted
    return None


def gated_answers(
    cli: LumenCli, trace: Trace, rows: list[Row], remembered: dict[int, tuple[bool, str]]
) -> tuple[dict[int, bool], int | None, int]:
    events = []
    for n, (supported, effect) in remembered.items():
        item = rows[n][5]
        if effect == "confirms" or item is None or not item.audit_drawn:
            continue
        known = released(item)
        if known is not None:
            events.append((known[0], n, known[1] == supported))
    events.sort()
    days = [batch.day for batch in trace.batches]
    prefixes = [[right for day, _, right in events if day < d] for d in days]
    gates = cli.memory([], [], prefixes)["gates"]
    applies = {d: bool(g["applies"]) for d, g in zip(days, gates, strict=True)}
    first = next((d for d in days if applies[d]), None)
    answers = {
        n: supported
        for n, (supported, effect) in remembered.items()
        if effect == "confirms" or applies.get(rows[n][4], False)
    }
    return answers, first, len(events)


def h7_run(cli: LumenCli, trace: Trace) -> dict[str, Any]:
    rows = memory_rows(trace)
    voters = {k for item in trace.items for k, _ in item.votes}
    asked = [(n, row[2]) for n, row in enumerate(rows) if row[2] is not None]
    effects = cli.memory(
        [{"entry": e, "shipped_supported": bool(rows[n][1].pred), "active_labellers": len(voters)} for n, e in asked],
        [],
    )["entries"]
    remembered = {
        n: (bool(e["supported"]), str(effect)) for (n, e), effect in zip(asked, effects, strict=True) if effect
    }
    answers = {n: int(supported) for n, (supported, _) in remembered.items()}
    preds = [answers.get(n, row[1].pred) for n, row in enumerate(rows)]
    gated, first_day, outcomes = gated_answers(cli, trace, rows, remembered)
    gated_preds = [int(gated[n]) if n in gated else row[1].pred for n, row in enumerate(rows)]
    known = [n for n, row in enumerate(rows) if row[3]]
    labels = [row[1].label for row in rows]
    shipped = [row[1].pred for row in rows]
    summary = trace.summary()
    return {
        "repeats": len(rows),
        "repeats_with_label": len(known),
        "changed": sum(int(preds[n] != shipped[n]) for n in range(len(rows))),
        "l0_error_known": rate(sum(preds[n] != labels[n] for n in known), len(known)),
        "none_error_known": rate(sum(shipped[n] != labels[n] for n in known), len(known)),
        "l0_risk": metrics.false_support_risk(labels, preds),
        "none_risk": metrics.false_support_risk(labels, shipped),
        "labeller_error": summary["trusted_error"],
        "gated": {
            "changed": sum(int(gated_preds[n] != shipped[n]) for n in range(len(rows))),
            "error_known": rate(sum(gated_preds[n] != labels[n] for n in known), len(known)),
            "risk": metrics.false_support_risk(labels, gated_preds),
            "first_day": first_day,
            "audited_flips": outcomes,
        },
    }


def h7(pool: dict[str, list[Claim]], cli: LumenCli, seeds: list[int]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for name, budget in BUDGETS:
        runs = []
        for seed in seeds:
            plain = split(pool, seed)
            trace = simulate([repeat_stream(c, seed) for c in plain], base(seed, budget), cli)
            row = h7_run(cli, trace)
            row["changed_without_repeats"] = h7_run(cli, simulate(plain, base(seed, budget), cli))["changed"]
            row["seed"] = seed
            row["passes"] = bool(
                row["repeats_with_label"]
                and row["labeller_error"] is not None
                and row["l0_error_known"] <= row["labeller_error"]
                and row["l0_risk"] <= row["none_risk"]
                and row["changed_without_repeats"] == 0
            )
            runs.append(row)
        out[name] = {"runs": runs, "passes": all(r["passes"] for r in runs)}
    return {"budgets": out, "passes": out["all"]["passes"], "repeat_p": REPEAT_P}


def drop_evidence(col: Collection, seed: int) -> tuple[Collection, set[int]]:
    rng = random.Random(f"{seed}:drop:{col.name}")
    low = [c.score for c in col.stream if c.label == 0 and c.pred == 0] or [0.05]
    stream, dropped = [], set()
    for claim in col.stream:
        if rng.random() < DROP_SHARE:
            dropped.add(claim.index)
            claim = replace(claim, pred=0, score=rng.choice(low))
        stream.append(claim)
    return Collection(col.name, stream, col.holdout, col.eval), dropped


def logit(score: float) -> float:
    s = min(max(score, 1e-4), 1 - 1e-4)
    return math.log(s / (1 - s))


def fit_logistic(rows: Sequence[tuple[float, int]]) -> tuple[float, float]:
    a, b = 1.0, 0.0
    points = [(logit(s), y) for s, y in rows]
    for _ in range(50):
        ga, gb, haa, hab, hbb = a - 1.0, b, 1.0, 0.0, 1.0
        for x, y in points:
            p = 1 / (1 + math.exp(-max(min(a * x + b, 30.0), -30.0)))
            w = p * (1 - p)
            ga += (p - y) * x
            gb += p - y
            haa += w * x * x
            hab += w * x
            hbb += w
        det = haa * hbb - hab * hab
        da, db = (hbb * ga - hab * gb) / det, (haa * gb - hab * ga) / det
        a, b = a - da, b - db
        if abs(da) + abs(db) < 1e-8:
            break
    return a, b


def training(
    cli: LumenCli, labels: Sequence[tuple[Claim, bool]], dropped: set[int], routed: bool
) -> list[tuple[float, int]]:
    disagreements = [(claim, said) for claim, said in labels if said != bool(claim.pred)]
    keep = list(range(len(disagreements)))
    if routed and disagreements:
        routes = cli.memory(
            [],
            [
                {
                    "label_supported": said,
                    "shipped_supported": bool(claim.pred),
                    "shown": "no" if claim.index in dropped else "yes",
                    "several_claims": False,
                    "near_threshold": abs(claim.score - 0.5) < NEAR,
                }
                for claim, said in disagreements
            ],
        )["routes"]
        keep = [n for n, targets in enumerate(routes) if "checker" in targets]
    rows = [(claim.score, int(said)) for claim, said in labels if said == bool(claim.pred)]
    return rows + [(disagreements[n][0].score, int(disagreements[n][1])) for n in keep]


def eval_risk(col: Collection, fit: tuple[float, float]) -> float:
    a, b = fit
    preds = [int(a * logit(c.score) + b >= 0) for c in col.eval]
    return metrics.false_support_risk([c.label for c in col.eval], preds) or 0.0


def bootstrap(values: Sequence[float], seed: int) -> tuple[float, float]:
    rng = random.Random(f"{seed}:h9")
    means = sorted(sum(rng.choices(values, k=len(values))) / len(values) for _ in range(BOOTSTRAP))
    return means[int(0.025 * BOOTSTRAP)], means[int(0.975 * BOOTSTRAP) - 1]


def h9(pool: dict[str, list[Claim]], cli: LumenCli, seeds: list[int]) -> dict[str, Any]:
    risks: dict[str, dict[str, list[float]]] = {str(n or "all"): {"routed": [], "unrouted": []} for n in CHECKPOINTS}
    used = {"routed": 0, "unrouted": 0}
    for seed in seeds:
        prepared = [drop_evidence(c, seed) for c in split(pool, seed)]
        collections = [c for c, _ in prepared]
        trace = simulate(collections, base(seed, None), cli)
        for c, (col, dropped) in enumerate(prepared):
            labels = [row for batch in trace.batches for row in batch.trusted[c]]
            for n in CHECKPOINTS:
                for arm in ("routed", "unrouted"):
                    rows = training(cli, labels[:n], dropped, arm == "routed")
                    if n is None:
                        used[arm] += len(rows)
                    risks[str(n or "all")][arm].append(eval_risk(col, fit_logistic(rows)))
    out: dict[str, Any] = {}
    for key, arms in risks.items():
        diffs = [u - r for u, r in zip(arms["unrouted"], arms["routed"], strict=True)]
        out[key] = {
            "routed_risk": sum(arms["routed"]) / len(diffs),
            "unrouted_risk": sum(arms["unrouted"]) / len(diffs),
            "difference": sum(diffs) / len(diffs),
            "interval": bootstrap(diffs, 0),
            "pairs": len(diffs),
        }
    return {
        "checkpoints": out,
        "training_rows": used,
        "passes": out["all"]["interval"][0] > 0,
        "drop_share": DROP_SHARE,
    }


def run_all(shards: Path, cli: LumenCli, seeds: list[int]) -> dict[str, Any]:
    pool = load_pool(shards)
    return {"h7": h7(pool, cli, seeds), "h9": h9(pool, cli, seeds)}

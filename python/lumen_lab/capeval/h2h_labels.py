import math
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path
from typing import Any

from lumen_lab.capeval import common, compare, rivals, stats
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import DEFAULT_SHARDS, Collection, split
from lumen_lab.learnsim.labellers import T2, T3
from lumen_lab.learnsim.pipeline import Config, Trace, simulate
from lumen_lab.learnsim.run import check_reproduction
from lumen_lab.paths import ROOT

GAPS = (0.6, 1.2)
ADVERSARIES: tuple[tuple[str | None, float], ...] = ((None, 0.0), (T2, 0.1), (T3, 0.25))
METHODS = ("majority", "wawa", "dawid_skene", "glad", "mace")
PROBABILISTIC = ("dawid_skene", "glad", "mace")
VARIANTS = ("natural", "controls")
WORKERS = 4
CHUNK = 16


def config(seed: int, gap: float, adversary: str | None, share: float) -> Config:
    return Config(
        seed=seed,
        budget=None,
        sampler="active+audit",
        team=True,
        gap=gap,
        spammer_share=0.1,
        adversary=adversary,
        adversary_share=share,
        control_gap=gap,
        control_spread=0.5,
        banded=True,
    )


def votes_of(trace: Trace, controls: bool) -> list[list[Any]]:
    out = [[n, f"w{worker}", int(said)] for n, item in enumerate(trace.items) for worker, said in item.votes]
    if controls:
        for worker, tally in enumerate(trace.controls):
            answers = [1] * tally["tp"] + [0] * tally["fn"] + [0] * tally["tn"] + [1] * tally["fp"]
            out.extend([f"c{worker}-{k}", f"w{worker}", said] for k, said in enumerate(answers))
    return out


def wrong_flags(trace: Trace, posterior: dict[str, float], k: int) -> list[float]:
    voted = [n for n, item in enumerate(trace.items) if item.votes]
    confidence = {n: abs(posterior.get(str(n), 0.5) - 0.5) for n in voted}
    chosen = set(sorted(voted, key=lambda n: (-confidence[n], n))[:k])
    flags = []
    for n in voted:
        if n not in chosen:
            flags.append(-1.0)
        else:
            flags.append(float((posterior.get(str(n), 0.5) > 0.5) != bool(trace.items[n].claim.label)))
    return flags


def lumen_flags(trace: Trace) -> list[float]:
    return [
        float(item.trusted != bool(item.claim.label)) if item.status == "trusted" else -1.0
        for item in trace.items
        if item.votes
    ]


def flag_clusters(trace: Trace) -> list[str]:
    """The collection of each flag, in the order of `lumen_flags` and `wrong_flags`."""
    return [item.claim.subset for item in trace.items if item.votes]


def trusted_count(flags: Sequence[float]) -> int:
    return sum(1 for f in flags if f >= 0)


def at_posterior(trace: Trace, posterior: dict[str, float], level: float = 0.95) -> float | None:
    wrong = total = 0
    for n, item in enumerate(trace.items):
        p = posterior.get(str(n))
        if item.votes and p is not None and max(p, 1 - p) >= level:
            total += 1
            wrong += int((p > 0.5) != bool(item.claim.label))
    return wrong / total if total else None


def holdout_stream(collections: list[Collection]) -> list[Collection]:
    return [replace(c, stream=c.holdout) for c in collections]


def cell_requests(traces: dict[str, Trace], methods: Sequence[str]) -> dict[str, list[dict[str, Any]]]:
    return {
        variant: [
            {"votes": votes_of(trace, variant == "controls"), "methods": list(methods)} for trace in traces.values()
        ]
        for variant in VARIANTS
    }


def fit_rivals(
    rival: rivals.Runner, parts: dict[str, dict[str, Trace]], methods: Sequence[str], provenance: common.Provenance
) -> dict[str, dict[str, list[dict[str, dict[str, float]]]]]:
    cells = [
        (name, variant, request)
        for name, traces in parts.items()
        for variant, requests in cell_requests(traces, methods).items()
        for request in requests
    ]
    fitted: dict[str, dict[str, list[dict[str, dict[str, float]]]]] = {
        name: {variant: [] for variant in VARIANTS} for name in parts
    }
    provenance.stage("rivals", len(cells))
    for start in range(0, len(cells), CHUNK):
        part = cells[start : start + CHUNK]
        replies = rival("labels_batch", {"requests": [r for _, _, r in part], "workers": WORKERS})["replies"]
        for (name, variant, _), reply in zip(part, replies, strict=True):
            fitted[name][variant].append(reply["posteriors"])
        provenance.tick(len(part))
    return fitted


def run(binary: str, out: Path, smoke: bool, rival: rivals.Rival | None = None) -> dict[str, Any]:
    provenance = common.Provenance("labels", (), smoke)
    cli = LumenCli(binary)
    rival = rival or rivals.Rival("classic")
    methods = METHODS
    gaps = GAPS[:1] if smoke else GAPS
    pool = compare.pool(smoke)
    selection: dict[str, Trace] = {}
    report: dict[str, Trace] = {}
    seeds = compare.seeds_for(smoke)
    provenance.stage("simulate", len(seeds) * len(gaps) * len(ADVERSARIES))
    for seed in seeds:
        collections = split(pool, seed)
        for gap in gaps:
            for adversary, share in ADVERSARIES:
                key = f"seed={seed}|gap={gap}|{adversary or 'none'}={share}"
                cfg = config(seed, gap, adversary, share)
                report[key] = simulate(collections, cfg, cli)
                selection[key] = simulate(holdout_stream(collections), cfg, cli)
                provenance.tick()
    lumen = {key: lumen_flags(t) for key, t in report.items()}
    lumen_value = compare.errors([f for flags in lumen.values() for f in flags])
    secondary: dict[str, Any] = {
        "lumen_yield": sum(trusted_count(f) for f in lumen.values()),
        "self_check_majority_equals_count": None,
        "self_check_none_arm_reproduces_v1": check_reproduction(ROOT / DEFAULT_SHARDS)["passes"],
    }
    entries: list[dict[str, Any]] = []
    try:
        fitted = fit_rivals(rival, {"selection": selection, "report": report}, methods, provenance)
    except rivals.NotRun as error:
        entries = [rivals.not_run(m, error) for m in methods]
        fitted = None
    provenance.stage("score")
    if fitted is not None:
        secondary["self_check_majority_equals_count"] = majority_matches(
            next(iter(report.values())), fitted["report"]["natural"][0]["majority"]
        )
        for method in methods:
            chosen, picked = "natural", math.nan
            for variant in VARIANTS:
                flags = []
                for trace, posterior in zip(selection.values(), fitted["selection"][variant], strict=True):
                    flags.extend(wrong_flags(trace, posterior[method], trusted_count(lumen_flags(trace))))
                error_rate = compare.errors(flags)
                if not math.isnan(error_rate) and (math.isnan(picked) or error_rate < picked):
                    chosen, picked = variant, error_rate
            per_key = {
                key: wrong_flags(trace, posterior[method], trusted_count(lumen[key]))
                for (key, trace), posterior in zip(report.items(), fitted["report"][chosen], strict=True)
            }
            entry = {
                "name": method,
                "status": "ok",
                "variant": chosen,
                "selection": picked,
                "value": compare.errors([f for flags in per_key.values() for f in flags]),
                "units": per_key,
            }
            if method in PROBABILISTIC:
                entry["error_at_0.95"] = [
                    at_posterior(trace, posterior[method])
                    for trace, posterior in zip(report.values(), fitted["report"][chosen], strict=True)
                ]
            entries.append(entry)

    def strata(best: Any) -> dict[str, list[stats.Unit]]:
        return {"all": [unit for key, flags in lumen.items() for unit in zip(flags, best["units"][key], strict=True)]}

    result = compare.comparison(
        "H-B",
        "trusted-label error at matched yield",
        0.005,
        False,
        {"value": lumen_value, "safe": True},
        entries,
        strata,
        compare.errors,
        secondary,
        ["Rival controls variant: each control answer enters as its own one-vote item with truth hidden."],
        clusters={"all": [name for key in lumen for name in flag_clusters(report[key])]},
    )
    return compare.write(out, "labels", [result], provenance)


def majority_matches(trace: Trace, posterior: dict[str, float]) -> bool:
    for n, item in enumerate(trace.items):
        if not item.votes:
            continue
        share = sum(said for _, said in item.votes) / len(item.votes)
        if abs(posterior.get(str(n), -1.0) - share) > 1e-9:
            return False
    return True

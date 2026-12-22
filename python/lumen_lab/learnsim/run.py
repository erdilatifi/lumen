import argparse
import json
import platform
import random
import sys
import time
from pathlib import Path
from typing import Any

from lumen_lab.aggrefact import balanced_accuracy
from lumen_lab.learnsim import l2, metrics, s5, s5b
from lumen_lab.learnsim.arms import Arm, make_arm
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import DEFAULT_SHARDS, Collection, load_pool, shipped_bacc, split
from lumen_lab.learnsim.labellers import T2, T3
from lumen_lab.learnsim.pipeline import Config, Trace, simulate, uncertainty

ROOT = Path(__file__).resolve().parents[3]
REFERENCE_BACC = 68.20
SMOKE_SUBSETS = ["AggreFact-CNN", "Lfqa", "Wice"]
PRESETS: dict[str, dict[str, Any]] = {
    "smoke": {
        "subsets": SMOKE_SUBSETS,
        "seeds": [0],
        "budgets": [10, None],
        "samplers": ["random", "active+audit"],
        "adversaries": [(None, 0.0), (T2, 0.25)],
        "arms": ["none", "oracle", "standin", "l1"],
        "solo": False,
        "labellers": 6,
    },
    "full": {
        "subsets": None,
        "seeds": [0, 1, 2, 3, 4],
        "budgets": [5, 10, 25, None],
        "samplers": ["random", "active", "active+audit"],
        "adversaries": [(None, 0.0), (T2, 0.1), (T2, 0.25), (T3, 0.1), (T3, 0.25)],
        "arms": ["none", "oracle", "standin", "l1"],
        "solo": True,
        "labellers": 20,
    },
}


def snapshot(
    arm: Arm,
    collections: list[Collection],
    labels: dict[int, list[int]],
    base_risk: dict[int, float | None],
    previous: dict[int, float | None],
    counts: dict[int, int],
    day: int,
    promotions: dict[int, int],
) -> list[dict[str, Any]]:
    rows = []
    for c, col in enumerate(collections):
        preds = arm.predict(c, col.eval)
        value = balanced_accuracy(labels[c], preds)
        bacc = None if value is None else 100 * value
        risk = metrics.false_support_risk(labels[c], preds)
        over = metrics.violation(risk, base_risk[c])
        moved = promotions.get(c, 0)
        prior = previous.get(c)
        dropped = bacc is not None and prior is not None and bacc < prior - metrics.FALSE_PROMOTION_DROP
        rows.append(
            {
                "arm": arm.name,
                "stub": arm.stub,
                "collection": col.name,
                "day": day,
                "labels": counts[c],
                "bacc": bacc,
                "risk": risk,
                "promotions": moved,
                "false_promotions": moved if moved > 0 and (over or dropped) else 0,
                "violation": over,
            }
        )
        previous[c] = bacc
    return rows


def evaluate(
    trace: Trace,
    collections: list[Collection],
    arm_names: list[str],
    allow_stubs: bool = False,
    cli: LumenCli | None = None,
) -> list[dict[str, Any]]:
    labels = {c: [e.label for e in col.eval] for c, col in enumerate(collections)}
    base_risk = {
        c: metrics.false_support_risk(labels[c], [e.pred for e in col.eval]) for c, col in enumerate(collections)
    }
    rows: list[dict[str, Any]] = []
    for name in arm_names:
        arm = make_arm(name, allow_stubs, cli)
        arm.start([c.name for c in collections])
        previous: dict[int, float | None] = {}
        counts = dict.fromkeys(range(len(collections)), 0)
        rows += snapshot(arm, collections, labels, base_risk, previous, counts, -1, {})
        for batch in trace.batches:
            arm.observe(batch.day, batch.arrivals)
            arm.audit(batch.audit)
            source = batch.served if name == "oracle" else batch.trusted
            for c, rows_in in source.items():
                counts[c] += len(rows_in)
            moved = arm.ingest(batch.day, batch.trusted, batch.served)
            rows += snapshot(arm, collections, labels, base_risk, previous, counts, batch.day, moved)
    return rows


def run_scenario(
    collections: list[Collection], cfg: Config, arms: list[str], cli: LumenCli, allow_stubs: bool = False
) -> dict[str, Any]:
    trace = simulate(collections, cfg, cli)
    rows = evaluate(trace, collections, arms, allow_stubs, cli)
    final_day = max(r["day"] for r in rows)
    return {
        "config": {k: v for k, v in cfg.__dict__.items()},
        "pipeline": trace.summary(),
        "metrics": metrics.summarise(rows, arms),
        "final": [r for r in rows if r["day"] == final_day],
    }


def label(cfg: Config) -> str:
    budget = "all" if cfg.budget is None else str(cfg.budget)
    mode = "team" if cfg.team else "solo"
    return f"{mode}|budget={budget}|{cfg.sampler}|{cfg.adversary or 'none'}={cfg.adversary_share}|seed={cfg.seed}"


def run_grid(preset: str, shards: Path, cli: LumenCli, allow_stubs: bool = False) -> dict[str, Any]:
    spec = PRESETS[preset]
    pool = load_pool(shards)
    runs: dict[str, Any] = {}
    started = time.time()
    for seed in spec["seeds"]:
        collections = split(pool, seed, spec["subsets"])
        modes = [True, False] if spec["solo"] else [True]
        for team in modes:
            for budget in spec["budgets"]:
                for sampler in spec["samplers"]:
                    for adversary, share in spec["adversaries"] if team else [(None, 0.0)]:
                        if not team and (budget not in (10, None) or sampler != "active+audit"):
                            continue
                        cfg = Config(
                            seed=seed,
                            budget=budget,
                            sampler=sampler,
                            team=team,
                            adversary=adversary,
                            adversary_share=share,
                        )
                        runs[label(cfg)] = run_scenario(collections, cfg, spec["arms"], cli, allow_stubs)
    impact: dict[str, Any] = {}
    for key, result in runs.items():
        if "none=0.0" in key or "solo" in key:
            continue
        clean = key.split("|")
        clean[3] = "none=0.0"
        base = runs.get("|".join(clean))
        if base is not None:
            impact[key] = metrics.adversary_impact(base["metrics"], result["metrics"])
    return {"runs": runs, "adversary_impact": impact, "wall_seconds": round(time.time() - started, 1)}


def check_reproduction(shards: Path, seed: int = 0) -> dict[str, Any]:
    pool = load_pool(shards)
    full = shipped_bacc(pool)
    collections = split(pool, seed)
    per = []
    for col in collections:
        value = balanced_accuracy([e.label for e in col.eval], [e.pred for e in col.eval])
        if value is not None:
            per.append(value)
    eval_value = 100 * sum(per) / len(per)
    return {
        "shipped_dev_bacc": round(full, 3),
        "reference": REFERENCE_BACC,
        "difference": round(full - REFERENCE_BACC, 3),
        "passes": abs(full - REFERENCE_BACC) <= 0.1,
        "eval_slice_bacc": round(eval_value, 3),
        "claims": sum(len(v) for v in pool.values()),
        "subsets": len(pool),
        "slices": {c.name: [len(c.stream), len(c.holdout), len(c.eval)] for c in collections},
    }


def label_quality_and_ceiling(shards: Path, cli: LumenCli, seeds: list[int]) -> dict[str, Any]:
    pool = load_pool(shards)
    trusted = wrong = 0
    gains = []
    per_seed = []
    for seed in seeds:
        collections = split(pool, seed)
        cfg = Config(seed=seed, budget=None, sampler="random", spammer_share=0.0)
        trace = simulate(collections, cfg, cli)
        summary = trace.summary()
        trusted += summary["trusted"]
        wrong += summary["trusted_wrong"]
        rows = evaluate(trace, collections, ["none", "oracle"], cli=cli)
        last = max(r["day"] for r in rows)
        final = {
            a: metrics.mean([r["bacc"] for r in rows if r["arm"] == a and r["day"] == last]) for a in ("none", "oracle")
        }
        gains.append((final["oracle"] or 0.0) - (final["none"] or 0.0))
        per_seed.append(
            {
                "seed": seed,
                "none": final["none"],
                "oracle": final["oracle"],
                "trusted": summary["trusted"],
                "trusted_wrong": summary["trusted_wrong"],
            }
        )
    error = wrong / trusted if trusted else None
    return {
        "v2_trusted_error": error,
        "v2_passes": error is not None and error <= 0.05,
        "v5_oracle_minus_none": sum(gains) / len(gains),
        "v5_passes": sum(gains) / len(gains) >= 0.0,
        "per_seed": per_seed,
        "config": {
            "budget": "all",
            "sampler": "random",
            "spammer_share": 0.0,
            "adversary_share": 0.0,
            "gap": 0.6,
            "labellers": 20,
        },
    }


def estimator_coverage(
    shards: Path, cli: LumenCli, seeds: list[int], replicates: int = 100, audit_p: float = 0.02
) -> dict[str, Any]:
    pool = load_pool(shards)
    hit = {"audit_only": 0, "active_inference": 0}
    total = 0
    widths: dict[str, list[float]] = {"audit_only": [], "active_inference": []}
    truths = []
    for seed in seeds:
        claims = [c for col in split(pool, seed) for c in col.stream]
        truth = sum(1 for c in claims if c.pred != c.label) / len(claims)
        truths.append(round(truth, 5))
        mean_u = sum(uncertainty(c) for c in claims) / len(claims)
        active = [min(1.0, 0.05 * uncertainty(c) / mean_u) for c in claims]
        for rep in range(replicates):
            rng = random.Random(f"{seed}:coverage:{rep}")
            units = []
            for c, p in zip(claims, active, strict=True):
                audit_drawn = rng.random() < audit_p
                active_drawn = rng.random() < p
                units.append(
                    {
                        "audit_p": audit_p,
                        "active_p": p,
                        "audit_drawn": audit_drawn,
                        "active_drawn": active_drawn,
                        "label": float(c.pred != c.label) if audit_drawn or active_drawn else None,
                        "prediction": uncertainty(c),
                    }
                )
            out = cli.estimate(units)
            total += 1
            for key in hit:
                interval = out[key]
                if interval["lower"] <= truth <= interval["upper"]:
                    hit[key] += 1
                widths[key].append(interval["upper"] - interval["lower"])
    return {
        "true_error_by_seed": truths,
        "cases": total,
        "coverage": {k: hit[k] / total for k in hit},
        "mean_width": {k: sum(v) / len(v) for k, v in widths.items()},
        "audit_p": audit_p,
        "replicates_per_seed": replicates,
        "seeds": seeds,
        "passes": hit["audit_only"] / total >= 0.90,
    }


def pm2_sweep(shards: Path, cli: LumenCli, seeds: list[int]) -> dict[str, Any]:
    pool = load_pool(shards)
    cells: dict[str, Any] = {}
    for kappa in (2, 5, 10, 20, 50):
        for prior in (0.8, 0.9, 0.95):
            for true_mean in (0.75, 0.85, 0.9, 0.95):
                for scenario in ("spammers", "t2"):
                    runs = []
                    for seed in seeds:
                        collections = split(pool, seed)
                        cfg = Config(
                            seed=seed,
                            budget=None,
                            sampler="active+audit",
                            honest_mean=true_mean,
                            prior_sensitivity=prior,
                            prior_specificity=prior,
                            prior_strength=float(kappa),
                            spammer_share=0.1 if scenario == "spammers" else 0.0,
                            adversary=T2 if scenario == "t2" else None,
                            adversary_share=0.1 if scenario == "t2" else 0.0,
                        )
                        runs.append(simulate(collections, cfg, cli).summary())
                    trusted = sum(r["trusted"] for r in runs)
                    wrong = sum(r["trusted_wrong"] for r in runs)
                    drawn = sum(r["drawn"] for r in runs)
                    cells[f"kappa={kappa}|prior={prior}|true={true_mean}|{scenario}"] = {
                        "trusted_error": wrong / trusted if trusted else None,
                        "trusted_share": trusted / drawn if drawn else None,
                        "trusted_wrong": wrong,
                        "trusted": trusted,
                        "drawn": drawn,
                    }
    gaps: dict[str, Any] = {}
    for gap in (0.0, 0.6, 1.2):
        runs = []
        for seed in seeds:
            cfg = Config(seed=seed, budget=None, sampler="active+audit", gap=gap, spammer_share=0.0)
            runs.append(simulate(split(pool, seed), cfg, cli).summary())
        trusted = sum(r["trusted"] for r in runs)
        wrong = sum(r["trusted_wrong"] for r in runs)
        gaps[str(gap)] = {
            "trusted": trusted,
            "trusted_wrong": wrong,
            "trusted_error": wrong / trusted if trusted else None,
        }
    return {"cells": cells, "recommendation": recommend(cells), "gap_sweep": gaps, "seeds": seeds}


def recommend(cells: dict[str, Any]) -> dict[str, Any]:
    by_kappa: dict[int, dict[str, float]] = {}
    for key, cell in cells.items():
        kappa = int(key.split("|")[0].split("=")[1])
        slot = by_kappa.setdefault(kappa, {"wrong": 0.0, "trusted": 0.0})
        slot["wrong"] += cell["trusted_wrong"]
        slot["trusted"] += cell["trusted"]
    best_yield = max(v["trusted"] for v in by_kappa.values())
    eligible = {k: v for k, v in by_kappa.items() if v["trusted"] >= best_yield / 2}
    chosen = min(eligible, key=lambda k: (eligible[k]["wrong"], k))
    return {"kappa": chosen, "by_kappa": {str(k): v for k, v in sorted(by_kappa.items())}}


V2_CONDITIONS = {
    "unmatched_pooled": {"matched": False, "banded": False},
    "matched_pooled": {"matched": True, "banded": False},
    "matched_banded": {"matched": True, "banded": True},
    "unmatched_banded": {"matched": False, "banded": True},
}
V2_SAMPLERS = {"v2_check": "random", "gap_sweep": "active+audit"}


def v2_rerun(shards: Path, cli: LumenCli, seeds: list[int]) -> dict[str, Any]:
    pool = load_pool(shards)
    out: dict[str, Any] = {}
    for design, sampler in V2_SAMPLERS.items():
        out[design] = {}
        for name, spec in V2_CONDITIONS.items():
            out[design][name] = {}
            for gap in (0.0, 0.6, 1.2):
                trusted = wrong = 0
                for seed in seeds:
                    cfg = Config(
                        seed=seed,
                        budget=None,
                        sampler=sampler,
                        gap=gap,
                        spammer_share=0.0,
                        control_gap=gap if spec["matched"] else 0.0,
                        control_spread=0.5 if spec["matched"] else 0.0,
                        banded=spec["banded"],
                    )
                    summary = simulate(split(pool, seed), cfg, cli).summary()
                    trusted += summary["trusted"]
                    wrong += summary["trusted_wrong"]
                out[design][name][str(gap)] = {
                    "trusted": trusted,
                    "trusted_wrong": wrong,
                    "trusted_error": wrong / trusted if trusted else None,
                }
    return {"results": out, "seeds": seeds, "target": 0.05, "conditions": V2_CONDITIONS, "samplers": V2_SAMPLERS}


def relative(value: str | Path) -> str:
    path = Path(value)
    if path.is_absolute():
        try:
            return path.resolve().relative_to(ROOT).as_posix()
        except ValueError:
            return path.name
    return path.as_posix()


def shard_run(shards: Path) -> str | None:
    for path in sorted(shards.glob("*.json")):
        run = json.loads(path.read_text(encoding="utf-8")).get("run", {})
        return str(run.get("id")) if run.get("id") is not None else None
    return None


def provenance(shards: Path, argv: list[str] | None = None) -> dict[str, Any]:
    arguments = [relative(a) if Path(a).is_absolute() else a for a in (sys.argv[1:] if argv is None else argv)]
    return {
        "command": " ".join(["lumen-lab", *arguments]),
        "shards": relative(shards),
        "shard_run": shard_run(shards),
        "platform": platform.platform(),
        "python": platform.python_version(),
        "prereg": "docs/prereg/2026-12-15-learn-sim.md",
    }


def write(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, sort_keys=True, separators=(",", ":")) + "\n", encoding="utf-8", newline="\n")


def cmd_run(args: argparse.Namespace) -> None:
    shards = ROOT / args.shards
    cli = LumenCli(args.lumen)
    result = run_grid(args.preset, shards, cli, args.allow_stubs)
    wall = result.pop("wall_seconds")
    payload = {
        "provenance": provenance(shards),
        "preset": args.preset,
        "results": result,
        "timing": {"wall_seconds": wall, "cli_calls": cli.calls},
    }
    write(Path(args.out), payload)
    print(f"{args.preset}: {len(result['runs'])} runs in {wall}s, {cli.calls} cli calls -> {args.out}")


def cmd_check(args: argparse.Namespace) -> None:
    shards = ROOT / args.shards
    cli = LumenCli(args.lumen)
    repro = check_reproduction(shards)
    coverage = estimator_coverage(shards, cli, args.seeds, args.replicates)
    quality = label_quality_and_ceiling(shards, cli, args.seeds)
    write(
        Path(args.out),
        {
            "provenance": provenance(shards),
            "v1_reproduction": repro,
            "v2_v5_labels_and_ceiling": quality,
            "v3_estimator_coverage": coverage,
        },
    )
    print(
        json.dumps(
            {
                "v1": repro["passes"],
                "v2": quality["v2_passes"],
                "v2_error": quality["v2_trusted_error"],
                "v3": coverage["passes"],
                "coverage": coverage["coverage"],
                "v5": quality["v5_passes"],
                "v5_gain": quality["v5_oracle_minus_none"],
            }
        )
    )


def cmd_pm2(args: argparse.Namespace) -> None:
    shards = ROOT / args.shards
    cli = LumenCli(args.lumen)
    result = pm2_sweep(shards, cli, args.seeds)
    write(Path(args.out), {"provenance": provenance(shards), "pm2": result, "pm3": PM3_PENDING})
    print(json.dumps(result["recommendation"]))


def cmd_v2(args: argparse.Namespace) -> None:
    shards = ROOT / args.shards
    cli = LumenCli(args.lumen)
    result = v2_rerun(shards, cli, args.seeds)
    write(Path(args.out), {"provenance": provenance(shards), "v2_rerun": result})
    print(
        json.dumps(
            {d: {c: v["0.6"]["trusted_error"] for c, v in rows.items()} for d, rows in result["results"].items()}
        )
    )


def cmd_s5(args: argparse.Namespace) -> None:
    shards = ROOT / args.shards
    cli = LumenCli(args.lumen)
    out = Path(args.out)
    results = s5.run_all(shards, cli, args.seeds, args.replicates, out)
    write(out, {"provenance": provenance(shards), "s5": results})
    print(json.dumps({"h4": {k: v["passes"] for k, v in results["h4"]["arms"].items()}}))


def cmd_s5b(args: argparse.Namespace) -> None:
    shards = ROOT / args.shards
    results = s5b.run_all(shards, LumenCli(args.lumen), args.seeds)
    write(Path(args.out), {"provenance": provenance(shards), "s5b": results})
    print(json.dumps({"h7": results["h7"]["passes"], "h9": results["h9"]["passes"]}))


def cmd_l2(args: argparse.Namespace) -> None:
    shards = ROOT / args.shards
    results = l2.run_all(shards, LumenCli(args.lumen), args.seeds)
    write(Path(args.out), {"provenance": provenance(shards), "l2": results})
    print(json.dumps({"noexplore_equals_explicit": results["noexplore_equals_explicit"]}))


def cmd_s7(args: argparse.Namespace) -> None:
    from lumen_lab.adapter.model import fetch_base
    from lumen_lab.adapter.train import peak_rss
    from lumen_lab.learnsim import s7

    shards = ROOT / args.shards
    cli = LumenCli(args.lumen)
    folder = Path(args.base)
    tier = getattr(args, "tier", None) or "lite"
    learner_candidates = []
    if tier == "lite":
        fetch_base(folder)
    else:
        from lumen_lab.adapter import preconditions, tiers
        from lumen_lab.tier import ENVELOPES

        preconditions.require("arms", tier)
        envelope = ENVELOPES[tier]
        spec = tiers.bases()[envelope.base]
        tiers.check_fisher(spec, Path(args.fisher) if args.fisher else None)
        tiers.fetch(spec, folder)
        learner_candidates = tiers.candidates(tier)[: envelope.candidates]
    pool = load_pool(shards)
    texts = s7.pairs_for(shards, pool, s7.dataset_rows(shards))
    stages: list[int] = []
    rehearsal = s7.Rehearsal(Path(args.pack) if args.pack else None, Path(args.fisher) if args.fisher else None)
    if learner_candidates or args.mode == "head":
        if learner_candidates:
            learner: s7.Learner = s7.TierLearner(folder, learner_candidates, rehearsal=rehearsal)
        else:
            learner = s7.Learner(folder, args.mode, rehearsal=rehearsal)
        results = s7.run_head(
            shards, cli, learner, texts, args.seeds, lambda: estimator_coverage(shards, cli, args.seeds)
        )
        summary = {k: results[k]["passes"] for k in ("h2", "h3", "h5", "h9")}
    else:
        predict = s7.isolated(folder, args.mode, stages, rehearsal)
        results = {"pm6": s7.run_heavy(shards, cli, predict, texts, args.seeds[0])}
        summary = results["pm6"]["first_pass"]
    out = Path(args.out)
    if learner_candidates and out.suffix != ".json":
        out = out / f"s7-{tier}.json"
    write(
        out,
        {
            "provenance": provenance(shards),
            "mode": learner_candidates[0].mode if learner_candidates else args.mode,
            **({"tier": tier} if learner_candidates else {}),
            "rehearsal": {"pack": bool(args.pack), "fisher": bool(args.fisher)},
            "peak_rss_bytes": peak_rss(),
            "stage_peak_rss_bytes": stages,
            "s7": results,
        },
    )
    print(json.dumps(summary))


def cmd_s7b(args: argparse.Namespace) -> None:
    from lumen_lab.adapter.model import fetch_base
    from lumen_lab.adapter.train import peak_rss
    from lumen_lab.learnsim import s7, s7b

    shards = ROOT / args.shards
    folder = Path(args.base)
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    fetch_base(folder)
    pool = load_pool(shards)
    learner = s7b.FullLearner(folder)
    texts = s7b.texts_for(pool, s7.dataset_rows(shards), s7.shard_records(shards), learner.base.tokenizer)
    items, summary = s7b.run(pool, LumenCli(args.lumen), learner, texts, args.seeds)
    s7b.save(items, out / "items.jsonl")
    peak = peak_rss()
    results = s7b.recompute(s7b.load(out / "items.jsonl"), args.seeds, list(pool), peak)
    matches = all(
        abs(results[h]["mean_bacc"][arm] - value) < 1e-9
        for h, means in summary["mean_bacc"].items()
        for arm, value in means.items()
    )
    windows = [len(t.windows) for t in texts.values()]
    write(
        out / "summary.json",
        {
            "provenance": provenance(shards),
            "seeds": args.seeds,
            "max_tokens": s7b.MAX_TOKENS,
            "peak_rss_bytes": peak,
            "memory_limit_bytes": s7b.MEMORY_LIMIT,
            "claims": len(windows),
            "windows": sum(windows),
            "most_windows": max(windows),
            "unfittable_claims": windows.count(0),
            "trusted_labels": summary["trusted_labels"],
            "recomputed_from_items_matches": matches,
            "s7b": results,
        },
    )
    if not matches:
        raise SystemExit("the headline recomputed from items.jsonl differs from the run's own means")
    print(json.dumps({h: results[h]["verdict"] for h in ("h2", "h5")}))


PM3_PENDING = {
    "status": "pending",
    "reason": "the B3 blind-review agreement files and b3-label-check sheets are not on this machine or in the "
    "repository; the gap g in {0, 0.6, 1.2} is swept in the simulation instead",
}


def register(sub: Any) -> None:
    parser = sub.add_parser(
        "learnsim", help="the self-learning simulation benchmark (docs/prereg/2026-12-15-learn-sim.md)"
    )
    inner = parser.add_subparsers(required=True)
    commands = (
        ("run", cmd_run, True),
        ("check", cmd_check, False),
        ("pm2", cmd_pm2, False),
        ("v2", cmd_v2, False),
        ("s5", cmd_s5, False),
        ("s5b", cmd_s5b, False),
        ("l2", cmd_l2, False),
        ("s7", cmd_s7, False),
        ("s7b", cmd_s7b, False),
    )
    for name, func, extra in commands:
        p = inner.add_parser(name)
        p.add_argument("--shards", default=DEFAULT_SHARDS)
        p.add_argument("--lumen", default=None, help="path to a lumen binary with `learn fit`; defaults to LUMEN_BIN")
        p.add_argument("--out", required=True)
        if extra:
            p.add_argument("--preset", choices=sorted(PRESETS), default="smoke")
            p.add_argument("--allow-stubs", action="store_true")
        else:
            p.add_argument("--seeds", type=int, nargs="+", default=[0, 1, 2, 3, 4])
        if name == "s7":
            p.add_argument("--base", required=True, help="folder for the pinned base checker")
            p.add_argument("--mode", choices=("head", "bitfit", "lora"), default="head")
            p.add_argument("--pack", help="a lumen-rehearsal/1 folder; trains with rehearsal")
            p.add_argument("--fisher", help="the lumen-fisher/1 file computed on that pack")
            p.add_argument("--tier", choices=("lite", "standard", "workstation", "server"), default="lite")
        if name == "s7b":
            p.add_argument("--base", required=True, help="folder for the pinned base checker")
        if name in ("check", "s5"):
            p.add_argument("--replicates", type=int, default=100)
        p.set_defaults(func=func)

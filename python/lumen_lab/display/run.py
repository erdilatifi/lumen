import argparse
import json
from pathlib import Path
from typing import Any

from lumen_lab.display import evaluate as ev
from lumen_lab.display import sets
from lumen_lab.display.methods import METHODS
from lumen_lab.learnsim.data import DEFAULT_SHARDS, load_pool
from lumen_lab.paths import ROOT

PREREG = "docs/prereg/2026-12-22-display-probability.md"
SEEN_FORMAT = "lumen-display-seen/1"
UNSEEN_FORMAT = "lumen-display-unseen/1"
CUT_OF_A = 0.55
LARGEST_FAILED_SHARE = 0.02


def write(path: Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as file:
        file.write(json.dumps(value, indent=1) + "\n")


def read(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8"))


def seen(shards: Path) -> dict[str, Any]:
    data = {
        name: ev.Scored(
            name,
            [c.score for c in claims],
            [c.label for c in claims],
            [c.pred for c in claims],
            [c.group for c in claims],
            CUT_OF_A,
        )
        for name, claims in load_pool(shards).items()
    }
    results = {name: ev.evaluate(d) for name, d in data.items()}
    return {
        "format": SEEN_FORMAT,
        "prereg": PREREG,
        "judgement": ev.judge_seen(results),
        "overall": ev.overall(results),
        "shown_when_raw_is_right": ev.false_promotion([d.scores for d in data.values()]),
        "sets": results,
    }


def load_scored(name: str, folder: Path) -> tuple[ev.Scored, list[str], dict[str, Any]]:
    counts = read(folder / f"{name}.counts.json")
    run = read(folder / f"{name}.run.json")
    rows = list(sets.lines(folder / f"{name}.scores.jsonl"))
    if len(rows) + run["failed"] != counts["after_cut"]:
        raise ValueError(f"{name}: {len(rows)} scored and {run['failed']} failed of {counts['after_cut']} claims")
    reasons = list(counts["shortfall"])
    if run["failed"] > LARGEST_FAILED_SHARE * counts["after_cut"]:
        reasons.append(f"{run['failed']} of {counts['after_cut']} claims failed to score, over 2%")
    scored = ev.Scored(
        name,
        [r["score"] for r in rows],
        [r["label"] for r in rows],
        [r["pred"] for r in rows],
        [r["group_sha256"] for r in rows],
        run["cut"],
    )
    return scored, reasons, {"selection": counts, "scoring": run}


def unseen(seen_result: dict[str, Any], folder: Path) -> dict[str, Any]:
    if seen_result.get("format") != SEEN_FORMAT or seen_result["judgement"].get("passes") is not True:
        raise ValueError("set B is judged only after A1 and A2 pass")
    counting: dict[str, ev.Scored] = {}
    results: dict[str, dict[str, Any]] = {}
    for name in sets.SOURCES:
        scored, reasons, about = load_scored(name, folder)
        result = ev.evaluate(scored) if len(scored.scores) else scored.about() | {"sizes": {}}
        at = result["sizes"].get(str(ev.JUDGED), {"reported": False, "draws": 0})
        if not at["reported"]:
            reasons.append(f"{at['draws']} usable draws at {ev.JUDGED} labels, needs {ev.LEAST_DRAWS}")
        if not reasons:
            counting[name] = scored
        results[name] = about | {"does_not_count": reasons} | result
    judgement = ev.judge_unseen(counting, results)
    return {
        "format": UNSEEN_FORMAT,
        "prereg": PREREG,
        "judgement": judgement,
        "rivals": ev.rival_verdicts(seen_result["judgement"], judgement) if judgement["judged"] else None,
        "overall": ev.overall({name: results[name] for name in counting}),
        "sets": results,
    }


def number(value: float | None) -> str:
    return "n/a" if value is None else f"{value:.4f}"


def span(ends: list[float]) -> str:
    return f"[{ends[0]:.4f}, {ends[1]:.4f}]"


def summary(result: dict[str, Any]) -> str:
    judgement = result["judgement"]
    side = "A" if result["format"] == SEEN_FORMAT else "B"
    out = [f"## Displayed probability, set {side}", ""]
    if "mean_gain" in judgement:
        out += [
            f"- {side}1, mean gain at {ev.JUDGED} labels above 0: {number(judgement['mean_gain'])} "
            f"{span(judgement['interval'])}, {'pass' if judgement['mean_gain_passes'] else 'FAIL'}",
            f"- {side}2, no set worse by more than {ev.LARGEST_LOSS}: lowest gain "
            f"{number(min(judgement['gains'].values()))}, {'pass' if judgement['no_large_loss_passes'] else 'FAIL'}",
        ]
        for rival, found in judgement["rivals"].items():
            verdict = f", {result['rivals'][rival]}" if result.get("rivals") else ""
            out.append(f"- {rival} minus Platt: {number(found['difference'])} {span(found['interval'])}{verdict}")
    elif side == "A":
        out.append(f"- A1 FAIL: too few draws for {', '.join(judgement['too_few_draws'])}")
    else:
        out.append(f"- Not judged: {len(judgement['counting'])} sets count, two are needed. The feature stays off.")
    out += ["", f"| Labels | Sets | {' | '.join(METHODS)} | Shown |", "| ---: " * (len(METHODS) + 3) + "|"]
    for n, row in result["overall"].items():
        if row["sets"]:
            cells = " | ".join(number(row["brier"][m]) for m in METHODS)
            out.append(f"| {n} | {row['sets']} | {cells} | {row['shown']:.0%} |")
    out += ["", "Brier score, mean over the sets."]
    if side == "A":
        rates = ", ".join(f"{share:.1%} at {size}" for size, share in result["shown_when_raw_is_right"].items())
        out += ["", f"Shown at least once when the raw score is right, by claims per answer: {rates}."]
    else:
        out.append("")
        for name, found in result["sets"].items():
            chosen, run = found["selection"], found["scoring"]
            state = "counts" if not found["does_not_count"] else "does not count: " + "; ".join(found["does_not_count"])
            dropped = ", ".join(f"{count} {reason}" for reason, count in chosen["dropped"].items()) or "none"
            out.append(
                f"- {name}: {state}. Read {chosen['read']}, dropped {dropped}; kept {chosen['kept']}, "
                f"{chosen['after_cut']} after the cut, {run['failed']} failed to score, "
                f"{found['overruled_removed']} overruled removed."
            )
    return "\n".join(out) + "\n"


def cmd_seen(args: argparse.Namespace) -> None:
    result = seen(ROOT / args.shards)
    write(Path(args.out), result)
    print(summary(result))
    if not result["judgement"]["passes"]:
        raise SystemExit(1)


def cmd_prepare(args: argparse.Namespace) -> None:
    for name in sets.SOURCES:
        print(json.dumps(sets.prepare(name, sets.fetch(name, Path(args.files)), Path(args.out))))


def cmd_unseen(args: argparse.Namespace) -> None:
    result = unseen(read(Path(args.seen)), Path(args.scores))
    write(Path(args.out), result)
    print(summary(result))


def register(sub: Any) -> None:
    parser = sub.add_parser("display", help=f"the displayed-probability evaluation ({PREREG})")
    inner = parser.add_subparsers(required=True)
    p = inner.add_parser("seen", help="A1 and A2 on the committed dev shards; exits with 1 when one fails")
    p.add_argument("--shards", default=DEFAULT_SHARDS)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_seen)
    p = inner.add_parser("prepare", help="download and select the unseen sets; run by display-eval.yml only")
    p.add_argument("--files", required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_prepare)
    p = inner.add_parser("unseen", help="B1, B2 and the rivals on scored unseen sets")
    p.add_argument("--seen", required=True)
    p.add_argument("--scores", required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_unseen)

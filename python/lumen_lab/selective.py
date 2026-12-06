import json
import re
import sqlite3
from collections import Counter
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, replace
from typing import Any

import numpy as np

from lumen_lab import audit, stage2, stats
from lumen_lab.shown import graded

RISKS = (0.05, 0.10)
FLOOR = 10
RESAMPLES = 2_000
PAIRED_RESAMPLES = 10_000
SEED = 7
REFUSALS = ("no_evidence", "off_topic")
MAX_RIGHT_REMOVED = 0.01
SOURCES = r"(the )?(reference|references|documentation|documents|docs|context|sources?|passages?|text|evidence|corpus)"
GATES = {
    "G1": re.compile(
        rf"\b{SOURCES}( provided| given)? (does not|doesn't|do not|don't) "
        r"(specify|say|state|mention|describe|provide|contain|include|explain|define|list)\b"
        rf"|\bnot (specified|mentioned|stated|described|provided|covered|defined) in {SOURCES}\b"
        r"|\b(i )?cannot (answer|determine|find)\b"
    ),
    "G2": re.compile(r"\((or|alternatively|possibly|perhaps) "),
}
FAMILY = (("G1",), ("G2",))
CORPORA = {"rust": ("rust-synth-300", "rust-synth-300-g1"), "rmcp": ("rmcp-synth-300", "rmcp-synth-300-g4")}
DESIGN = ("rust-synth-stage2-m23-test", "rmcp-synth-stage2-m23-test")
CHECK = ("rust-synth-stage2-v2", "rmcp-synth-stage2-v2")
PREREG = "docs/prereg/2026-11-20-answer-quality.md"
MODEL_JUDGED = "model-judged (dev tier)"
HUMAN_NOTE = (
    "Human-labelled answers from the blind answer audit. Candidates are the audited shown answers; "
    "the audit covered the test-split cases of these runs, so this reports burned cases, not a held-out estimate."
)
RULE_NOTE = (
    "The rule is a necessary condition. A gate that fires on no check-set answer is reported as silent: "
    "it meets the rule only vacuously, the check set says nothing about it, and it is not adopted."
)
GATE_NOTE = (
    "Gates and the decision rule are fixed in the pre-registration. The design set is where the gates were read off; "
    "the check set is the only one the rule is applied to. Label type: model-judged."
)


@dataclass(frozen=True)
class Outcome:
    case_id: str
    confidence: float
    candidate: bool
    shown: bool
    answerable: bool
    label: str | None
    answer: str

    def wrong(self, harsh: bool = False) -> bool:
        return self.candidate and (
            not self.answerable or self.label == "incorrect" or (harsh and self.label == "partial")
        )


def load_cases(db: sqlite3.Connection, eval_set: str) -> list[dict[str, Any]]:
    rows = db.execute(
        "select e.id, e.question, e.gold_spans, e.split from eval_cases e "
        "join eval_sets s on s.id = e.eval_set_id where s.name = ? order by e.id",
        (eval_set,),
    ).fetchall()
    return [{"id": r[0], "question": r[1], "gold_spans": json.loads(r[2] or "[]"), "split": r[3]} for r in rows]


def outcomes(
    rows: Mapping[str, Mapping[str, Any]],
    cases: Mapping[str, Mapping[str, Any]],
    relabelled: Iterable[str],
) -> tuple[list[Outcome], Counter[str]]:
    moved = set(relabelled)
    out: list[Outcome] = []
    dropped: Counter[str] = Counter()
    for case_id, row in sorted(rows.items()):
        if case_id not in cases:
            continue
        answerable = bool(cases[case_id]["gold_spans"])
        if not answerable and case_id in moved:
            dropped["labelled unanswerable, audited answerable"] += 1
            continue
        answer = graded(row)
        candidate = not row.get("error") and bool(answer.strip()) and row.get("abstain_reason") not in REFUSALS
        label = stage2.verdict(dict(row))
        if candidate and answerable and label is None:
            dropped["answer without a verdict"] += 1
            continue
        shown = candidate and not row["abstained"]
        out.append(Outcome(case_id, float(row.get("confidence") or 0.0), candidate, shown, answerable, label, answer))
    return out, dropped


def human_outcomes(
    key: Mapping[str, Any], labels: Mapping[str, Mapping[str, str]], run: str, rows: Mapping[str, Mapping[str, Any]]
) -> list[Outcome]:
    eval_set = next(r["eval_set"] for r in key["runs"] if r["run"] == run)
    found = audit.answerable(key, labels, eval_set)
    shown = {it["case_id"]: labels[it["item"]]["correct"] for it in key["items"] if it["run"] == run}
    out = []
    for case_id, o in sorted(key["outcomes"][run].items()):
        if o["outcome"] == "error":
            continue
        label = shown.get(case_id)
        verdict = "incorrect" if label == "wrong" else label
        row = rows[case_id]
        conf = float(row.get("confidence") or 0.0)
        out.append(Outcome(case_id, conf, label is not None, label is not None, case_id in found, verdict, ""))
    return out


@dataclass(frozen=True)
class Point:
    threshold: float
    shown: int
    wrong: int
    covered: int

    @property
    def risk(self) -> float:
        return self.wrong / self.shown if self.shown else 0.0


def curve(items: Sequence[Outcome], harsh: bool = False) -> list[Point]:
    ranked = sorted((o for o in items if o.candidate), key=lambda o: -o.confidence)
    points: list[Point] = []
    wrong = covered = 0
    for shown, o in enumerate(ranked, 1):
        wrong += o.wrong(harsh)
        covered += o.answerable
        if shown == len(ranked) or ranked[shown].confidence != o.confidence:
            points.append(Point(o.confidence, shown, wrong, covered))
    return points


def total(items: Sequence[Outcome]) -> int:
    return sum(o.answerable for o in items)


def coverage_at(points: Sequence[Point], answerable: int, risk: float) -> float:
    if not answerable:
        return float("nan")
    best = max((p.covered for p in points if p.shown >= FLOOR and p.risk <= risk), default=0)
    return best / answerable


def area(points: Sequence[Point], answerable: int) -> float:
    if not answerable:
        return float("nan")
    out, last = 0.0, 0.0
    for p in points:
        cov = p.covered / answerable
        out += p.risk * (cov - last)
        last = cov
    return out


def measures(items: Sequence[Outcome], harsh: bool) -> list[float]:
    points, n = curve(items, harsh), total(items)
    return [*(coverage_at(points, n, r) for r in RISKS), area(points, n)]


def bootstrap(items: Sequence[Outcome], harsh: bool) -> list[stats.Estimate]:
    point = measures(items, harsh)
    if not items:
        return [stats.Estimate(float("nan"), float("nan"), float("nan"), 0) for _ in point]
    rng = np.random.default_rng(SEED)
    draws = np.array(
        [measures([items[i] for i in idx], harsh) for idx in rng.integers(0, len(items), (RESAMPLES, len(items)))]
    )
    low, high = np.nanpercentile(draws, [2.5, 97.5], axis=0)
    return [stats.Estimate(p, float(lo), float(hi), len(items)) for p, lo, hi in zip(point, low, high, strict=True)]


@dataclass(frozen=True)
class Operating:
    shown: int
    wrong: int
    covered: int
    answerable: int


def operating(items: Sequence[Outcome], harsh: bool = False) -> Operating:
    shown = [o for o in items if o.shown]
    return Operating(len(shown), sum(o.wrong(harsh) for o in shown), sum(o.answerable for o in shown), total(items))


def gated(o: Outcome, gates: Sequence[str]) -> bool:
    return o.shown and any(GATES[g].search(o.answer.lower()) for g in gates)


def apply(items: Sequence[Outcome], gates: Sequence[str]) -> list[Outcome]:
    return [replace(o, shown=False) if gated(o, gates) else o for o in items]


def returned_wrong(items: Sequence[Outcome]) -> float:
    shown = [o for o in items if o.shown]
    return sum(o.wrong() for o in shown) / len(shown) if shown else 0.0


@dataclass(frozen=True)
class GateResult:
    gates: tuple[str, ...]
    before: Operating
    after: Operating
    removed_wrong: int
    removed_right: int
    delta: stats.Estimate
    p_wrong: float
    p_right: float

    @property
    def rule(self) -> str:
        if not self.removed_wrong + self.removed_right:
            return "silent"
        cheap = self.removed_right <= MAX_RIGHT_REMOVED * self.before.shown
        return "passes" if self.removed_right <= self.removed_wrong and cheap else "fails"


def paired_delta(items: Sequence[Outcome], gates: Sequence[str]) -> stats.Estimate:
    after = apply(items, gates)
    point = returned_wrong(after) - returned_wrong(items)
    if not items:
        return stats.Estimate(point, float("nan"), float("nan"), 0)
    rng = np.random.default_rng(SEED)
    draws = [
        returned_wrong([after[i] for i in idx]) - returned_wrong([items[i] for i in idx])
        for idx in rng.integers(0, len(items), (PAIRED_RESAMPLES, len(items)))
    ]
    low, high = np.percentile(draws, [2.5, 97.5])
    return stats.Estimate(point, float(low), float(high), len(items))


def gate(items: Sequence[Outcome], gates: Sequence[str]) -> GateResult:
    removed = [o for o in items if gated(o, gates)]
    wrong = sum(o.wrong() for o in removed)
    right = len(removed) - wrong
    return GateResult(
        tuple(gates),
        operating(items),
        operating(apply(items, gates)),
        wrong,
        right,
        paired_delta(items, gates),
        stats.sign_test(wrong, 0),
        stats.sign_test(right, 0),
    )


def share(k: int, n: int) -> str:
    return audit.share(k, n)


def coverage(op: Operating) -> str:
    return f"{op.covered}/{op.answerable} = {100 * op.covered / op.answerable:.1f}%" if op.answerable else "0/0"


def estimate(e: stats.Estimate) -> str:
    return f"{100 * e.mean:.1f}% [{100 * e.low:.1f}, {100 * e.high:.1f}]"


def curve_section(name: str, items: Sequence[Outcome], label_type: str) -> list[str]:
    lines = [
        f"### {name}",
        "",
        f"Label type: {label_type}. Population {len(items)} cases, {total(items)} answerable.",
        "",
    ]
    lines += [
        "| Partial counts as | Pipeline wrong of returned | Pipeline coverage | Coverage at 5% risk [95%] "
        "| Coverage at 10% risk [95%] | Area under risk-coverage [95%] |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for harsh in (False, True):
        op = operating(items, harsh)
        at5, at10, aurc = bootstrap(items, harsh)
        lines.append(
            f"| {'wrong' if harsh else 'right'} | {share(op.wrong, op.shown)} | {coverage(op)} "
            f"| {estimate(at5)} | {estimate(at10)} | {aurc.mean:.3f} [{aurc.low:.3f}, {aurc.high:.3f}] |"
        )
    lines += ["", "Curve, partial counts as right (one row per distinct confidence):", ""]
    lines += ["| Confidence at least | Shown | Wrong | Risk | Coverage |", "| --- | --- | --- | --- | --- |"]
    n = total(items)
    for p in curve(items):
        cov = f"{p.covered}/{n} = {100 * p.covered / n:.1f}%" if n else "0/0"
        lines.append(f"| {p.threshold:.4f} | {p.shown} | {p.wrong} | {100 * p.risk:.1f}% | {cov} |")
    return [*lines, ""]


def gate_rows(name: str, results: Sequence[GateResult], holm: Sequence[float] | None) -> list[str]:
    lines = [
        f"### {name}",
        "",
        "| Gates | Removed wrong | Removed right | Wrong of returned before | after | Paired difference [95%] "
        "| Coverage before | after | McNemar p wrong | McNemar p right | Holm p wrong | Holm p right | Rule |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for i, r in enumerate(results):
        adjusted = f"| {holm[2 * i]:.3g} | {holm[2 * i + 1]:.3g} " if holm and i < len(holm) // 2 else "| - | - "
        d = r.delta
        diff = f"{100 * d.mean:+.2f} pp [{100 * d.low:+.2f}, {100 * d.high:+.2f}]"
        lines.append(
            f"| {' or '.join(r.gates)} | {r.removed_wrong} | {r.removed_right} "
            f"| {share(r.before.wrong, r.before.shown)} | {share(r.after.wrong, r.after.shown)} | {diff} "
            f"| {coverage(r.before)} | {coverage(r.after)} | {r.p_wrong:.3g} | {r.p_right:.3g} {adjusted}"
            f"| {r.rule} |"
        )
    return [*lines, ""]


def family(items: Sequence[Outcome]) -> list[GateResult]:
    return [gate(items, g) for g in (*FAMILY, tuple(GATES))]


def holm_family(results: Sequence[GateResult]) -> list[float]:
    return audit.holm([p for r in results[: len(FAMILY)] for p in (r.p_wrong, r.p_right)])


def removed_examples(items: Sequence[Outcome], lookup: Callable[[str], str]) -> list[str]:
    lines = ["| Case | Gate | Label | Answer (first 160 characters) |", "| --- | --- | --- | --- |"]
    for o in items:
        hit = [g for g in GATES if gated(o, (g,))]
        if hit:
            label = "wrong" if o.wrong() else (o.label or "-")
            text = o.answer[:160].replace("|", "\\|").replace("\n", " ")
            lines.append(f"| `{lookup(o.case_id)}` | {', '.join(hit)} | {label} | {text} |")
    return [*lines, ""]

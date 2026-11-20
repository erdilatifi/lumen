import csv
import io
import json
import re
from collections import Counter
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np

from lumen_lab import claims, stats

CORRECT = ("correct", "partial", "wrong")
SUPPORTED = ("yes", "partly", "no")
FIELDS = {"correct": CORRECT, "supported": SUPPORTED}
JUDGE = {"correct": "correct", "partial": "partial", "incorrect": "wrong"}
SEEDS = (20261120, 20261121)
PRACTICE = 5
DECIDED = ("discussion", "third", "self", "stricter")
TARGET = 0.05
COVERAGE = 0.70
KAPPA_FLOOR = 0.6
KAPPA_RESAMPLES = 2_000
PAIRED_RESAMPLES = 10_000
SEED = 7
TOLERANCE = 1e-6
TAG = re.compile(r"\[(S\d+)\]")

RUBRIC = "\n".join(
    [
        "Label every item on its own. Judge against the source corpus at the pinned revision, "
        "not against the reference.",
        "",
        "Correct:",
        "- correct: answers the question asked, and every statement is true according to the corpus.",
        "- partial: answers the question asked and is true, but leaves out part of what was asked, "
        "or adds a minor detail the corpus does not state.",
        "- wrong: answers a different question or names a different item than the one asked about, "
        "states something the corpus contradicts, or the corpus does not answer the question at all.",
        "",
        "Supported (do the cited passages, as shown, state everything the answer says?):",
        "- yes: every statement is stated by the cited passages.",
        "- partly: at least one statement is supported and at least one is not.",
        "- no: no statement is supported, or nothing is cited.",
        "",
        "Fill in the labels file that comes with this sheet: one row per item, `correct` and `supported` "
        "from the lists above, and an optional note. Do not open the key file, `python/runs/` or "
        "`benchmarks/labels/` until both reviewers have finished, and do not discuss items with the other "
        "reviewer before then.",
    ]
)


class Invalid(Exception):
    pass


def citations(hits: Iterable[Sequence[Any]], row: Mapping[str, Any]) -> list[dict[str, Any]]:
    found: dict[str, list[dict[str, Any]]] = {}
    for sources, confidence, generator, checked in hits:
        if generator != row["generator"] or abs((confidence or 0.0) - (row["confidence"] or 0.0)) > TOLERANCE:
            continue
        if [c["verdict"] for c in json.loads(checked)] != row["verdicts"]:
            continue
        cited = [{k: s[k] for k in ("tag", "document_id", "start", "end", "text")} for s in json.loads(sources)]
        found[json.dumps(cited, sort_keys=True)] = cited
    if len(found) != 1:
        raise Invalid(f"{len(found)} stored traces match this answer; expected exactly one")
    return next(iter(found.values()))


def cited_only(answer: str, sources: Sequence[Mapping[str, Any]]) -> list[Mapping[str, Any]]:
    tags = set(TAG.findall(answer))
    return [s for s in sources if s["tag"] in tags]


def order(n: int, seed: int) -> list[int]:
    return [int(i) for i in np.random.default_rng(seed).permutation(n)]


def number(records: Sequence[Mapping[str, Any]], prefix: str, seed: int) -> list[dict[str, Any]]:
    return [{**records[j], "item": f"{prefix}{k + 1:03d}"} for k, j in enumerate(order(len(records), seed))]


def fence(text: str) -> str:
    bar = "`" * max(3, max((len(m) for m in re.findall(r"`+", text)), default=0) + 1)
    return f"{bar}text\n{text}\n{bar}"


def passage(path: str, text: str, tag: str | None = None) -> str:
    head = f"[{tag}] `{path}`" if tag else f"`{path}`"
    return f"{head}\n\n{fence(text)}\n"


def card(item: Mapping[str, Any]) -> list[str]:
    lines = [f"## {item['item']}", "", "**Question**", "", fence(item["question"]), ""]
    if item["reference"] is None:
        lines += ["**Reference**: no reference.", ""]
    else:
        lines += ["**Reference answer**", "", fence(item["reference"]), "", "**Gold evidence**", ""]
        lines += [passage(g["path"], g["text"]) for g in item["gold"]]
    lines += ["**Answer**", "", fence(item["answer"]), "", "**Cited passages**", ""]
    lines += [passage(s["path"], s["text"], s["tag"]) for s in item["sources"]] or ["No passage is cited.", ""]
    return lines


def sheet(title: str, preface: str, items: Sequence[Mapping[str, Any]]) -> str:
    lines = [f"# {title}", "", preface, "", "## Rubric", "", RUBRIC, ""]
    for item in items:
        lines += card(item)
    return "\n".join(lines).rstrip() + "\n"


def template(items: Sequence[str], fields: Mapping[str, Sequence[str]] = FIELDS) -> str:
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["item", *fields, "note"])
    writer.writerows([i, *[""] * len(fields), ""] for i in items)
    return out.getvalue()


def read_labels(
    text: str, items: Sequence[str], fields: Mapping[str, Sequence[str]] = FIELDS
) -> dict[str, dict[str, str]]:
    out: dict[str, dict[str, str]] = {}
    problems = []
    for row in csv.DictReader(io.StringIO(text)):
        item = (row.get("item") or "").strip()
        values = {f: (row.get(f) or "").strip().lower() for f in fields}
        bad = [f"{f}={v!r}" for f, v in values.items() if v not in fields[f]]
        if bad:
            problems.append(f"{item}: {', '.join(bad)}")
        if item in out:
            problems.append(f"{item}: labelled twice")
        out[item] = {**values, "note": (row.get("note") or "").strip()}
    missing = [i for i in items if i not in out]
    unknown = sorted(out.keys() - set(items))
    if missing:
        problems.append(f"{len(missing)} items unlabelled, first {', '.join(missing[:5])}")
    if unknown:
        problems.append(f"unknown items {', '.join(unknown[:5])}")
    if problems:
        raise Invalid("; ".join(problems))
    return out


def kappa_interval(a: Sequence[str], b: Sequence[str], labels: Sequence[str]) -> stats.Estimate:
    n = len(a)
    if n == 0:
        nan = float("nan")
        return stats.Estimate(nan, nan, nan, 0)
    rng = np.random.default_rng(SEED)
    draws = [
        claims.kappa([a[i] for i in idx], [b[i] for i in idx], labels)
        for idx in rng.integers(0, n, size=(KAPPA_RESAMPLES, n))
    ]
    low, high = np.nanpercentile(draws, [2.5, 97.5])
    return stats.Estimate(claims.kappa(a, b, labels), float(low), float(high), n)


def worst(values: Sequence[str], labels: Sequence[str]) -> list[str]:
    return ["worst" if v == labels[-1] else "rest" for v in values]


@dataclass(frozen=True)
class Agreement:
    three: stats.Estimate
    two: stats.Estimate
    agreed: int
    n: int


def agree(a: Sequence[str], b: Sequence[str], labels: Sequence[str]) -> Agreement:
    return Agreement(
        kappa_interval(a, b, labels),
        kappa_interval(worst(a, labels), worst(b, labels), ("worst", "rest")),
        sum(x == y for x, y in zip(a, b, strict=True)),
        len(a),
    )


def disagreements(
    r1: Mapping[str, Mapping[str, str]],
    r2: Mapping[str, Mapping[str, str]],
    fields: Mapping[str, Sequence[str]] = FIELDS,
) -> list[dict[str, str]]:
    return [
        {"item": i, "field": f, "r1": r1[i][f], "r2": r2[i][f], "label": "", "decided_by": "", "reason": ""}
        for i in r1
        for f in fields
        if r1[i][f] != r2[i][f]
    ]


def write_rows(rows: Sequence[Mapping[str, str]], columns: Sequence[str]) -> str:
    out = io.StringIO()
    writer = csv.DictWriter(out, columns, lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return out.getvalue()


def stricter(field: str, a: str, b: str, fields: Mapping[str, Sequence[str]] = FIELDS) -> str:
    return max(a, b, key=fields[field].index)


def merge(
    r1: Mapping[str, Mapping[str, str]],
    r2: Mapping[str, Mapping[str, str]],
    decisions: Sequence[Mapping[str, str]],
    fields: Mapping[str, Sequence[str]] = FIELDS,
) -> tuple[dict[str, dict[str, str]], list[tuple[str, str]]]:
    decided = {(d["item"], d["field"]): d for d in decisions}
    merged: dict[str, dict[str, str]] = {}
    unresolved: list[tuple[str, str]] = []
    problems = []
    for item in r1:
        merged[item] = {}
        for field, labels in fields.items():
            a, b = r1[item][field], r2[item][field]
            if a == b:
                merged[item][field] = a
                continue
            d = decided.get((item, field))
            if d is None or d["label"] not in labels or d["decided_by"] not in DECIDED or not d["reason"].strip():
                problems.append(f"{item} {field}")
                continue
            if d["decided_by"] == "stricter":
                strict = stricter(field, a, b, fields)
                if d["label"] != strict:
                    problems.append(f"{item} {field} (stricter label is {strict})")
                    continue
                unresolved.append((item, field))
            merged[item][field] = d["label"]
    if problems:
        raise Invalid(f"adjudication missing or invalid for {len(problems)}: {', '.join(problems[:8])}")
    return merged, unresolved


def harsh(labels: Mapping[str, Mapping[str, str]]) -> dict[str, dict[str, str]]:
    return {i: {**v, "correct": "wrong" if v["correct"] == "partial" else v["correct"]} for i, v in labels.items()}


def holm(p: Sequence[float]) -> list[float]:
    out = [1.0] * len(p)
    running = 0.0
    for rank, i in enumerate(sorted(range(len(p)), key=lambda i: p[i])):
        running = max(running, min(1.0, (len(p) - rank) * p[i]))
        out[i] = running
    return out


def answerable(key: Mapping[str, Any], labels: Mapping[str, Mapping[str, str]], eval_set: str) -> set[str]:
    runs = [r["run"] for r in key["runs"] if r["eval_set"] == eval_set]
    labelled = {c for r in runs for c, o in key["outcomes"][r].items() if o["answerable"]}
    found = {
        it["case_id"]
        for it in key["items"]
        if it["eval_set"] == eval_set and labels[it["item"]]["correct"] in ("correct", "partial")
    }
    return labelled | found


@dataclass(frozen=True)
class RunResult:
    run: str
    version: str
    eval_set: str
    shown: int
    correct: int
    partial: int
    wrong: int
    answerable: int
    shown_answerable: int
    supported: dict[str, int]

    @property
    def coverage(self) -> float:
        return self.shown_answerable / self.answerable if self.answerable else float("nan")

    @property
    def wrong_share(self) -> float:
        return self.wrong / self.shown if self.shown else float("nan")


def run_result(key: Mapping[str, Any], labels: Mapping[str, Mapping[str, str]], run: Mapping[str, str]) -> RunResult:
    mine = [labels[it["item"]] for it in key["items"] if it["run"] == run["run"]]
    count = Counter(m["correct"] for m in mine)
    usable = {c: o for c, o in key["outcomes"][run["run"]].items() if o["outcome"] != "error"}
    pool = [c for c in usable if c in answerable(key, labels, run["eval_set"])]
    return RunResult(
        run["run"],
        run["version"],
        run["eval_set"],
        len(mine),
        count["correct"],
        count["partial"],
        count["wrong"],
        len(pool),
        sum(usable[c]["outcome"] == "shown" for c in pool),
        {s: sum(m["supported"] == s for m in mine) for s in SUPPORTED},
    )


@dataclass(frozen=True)
class Pair:
    eval_set: str
    candidate: str
    baseline: str
    outcome: str
    shared: int
    gains: int
    losses: int
    p: float
    delta: stats.Estimate


OUTCOMES: dict[str, Callable[[str | None], bool]] = {
    "shown, correct or partial": lambda label: label in ("correct", "partial"),
    "shown, wrong": lambda label: label == "wrong",
}


def pair(
    key: Mapping[str, Any],
    labels: Mapping[str, Mapping[str, str]],
    candidate: str,
    baseline: str,
    outcome: str,
) -> Pair:
    label_of = {(it["run"], it["case_id"]): labels[it["item"]]["correct"] for it in key["items"]}
    a_out, b_out = key["outcomes"][candidate], key["outcomes"][baseline]
    shared = sorted(c for c in a_out if c in b_out and "error" not in (a_out[c]["outcome"], b_out[c]["outcome"]))
    test = OUTCOMES[outcome]
    a = [test(label_of.get((candidate, c))) for c in shared]
    b = [test(label_of.get((baseline, c))) for c in shared]
    gains = sum(x and not y for x, y in zip(a, b, strict=True))
    losses = sum(y and not x for x, y in zip(a, b, strict=True))
    eval_set = next(r["eval_set"] for r in key["runs"] if r["run"] == candidate)
    compared = stats.paired([float(x) for x in a], [float(y) for y in b], PAIRED_RESAMPLES, SEED)
    return Pair(
        eval_set,
        candidate,
        baseline,
        outcome,
        len(shared),
        gains,
        losses,
        stats.sign_test(gains, losses),
        compared.delta,
    )


def pairs(key: Mapping[str, Any], labels: Mapping[str, Mapping[str, str]]) -> list[Pair]:
    out = []
    for eval_set in dict.fromkeys(r["eval_set"] for r in key["runs"]):
        versions = {r["version"]: r["run"] for r in key["runs"] if r["eval_set"] == eval_set}
        if {"m23", "v1"} <= versions.keys():
            out += [pair(key, labels, versions["m23"], versions["v1"], o) for o in OUTCOMES]
    return out


def share(k: int, n: int) -> str:
    if n == 0:
        return f"{k}/0"
    low, high = stats.wilson(k, n)
    return f"{k}/{n} = {100 * k / n:.1f}% [{100 * low:.1f}, {100 * high:.1f}]"


def interval(e: stats.Estimate) -> str:
    return f"{e.mean:.2f} [{e.low:.2f}, {e.high:.2f}]"


def run_table(results: Sequence[RunResult]) -> list[str]:
    lines = [
        "| Run | Version | Wrong of returned | Correct of shown | Correct or partial | Coverage | Target |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for r in results:
        high = stats.wilson(r.wrong, r.shown)[1]
        met = r.shown > 0 and r.wrong_share <= TARGET and r.coverage >= COVERAGE
        verdict = ("met" if met else "not met") + (", shown below 5%" if r.shown and high <= TARGET else "")
        coverage = f"{r.shown_answerable}/{r.answerable} = {100 * r.coverage:.1f}%"
        lines.append(
            f"| `{r.run}` | {r.version} | {share(r.wrong, r.shown)} | {share(r.correct, r.shown)} "
            f"| {share(r.correct + r.partial, r.shown)} | {coverage} | {verdict} |"
        )
    return lines


def pair_table(found: Sequence[Pair]) -> list[str]:
    adjusted = holm([p.p for p in found])
    lines = [
        "| Corpus | M23 vs v1 | Outcome | Paired | Only M23 | Only v1 | Difference [95%] | McNemar p | Holm p "
        "| Significant |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for p, h in zip(found, adjusted, strict=True):
        d = p.delta
        lines.append(
            f"| {p.eval_set} | `{p.candidate}` vs `{p.baseline}` | {p.outcome} | {p.shared} | {p.gains} | {p.losses} "
            f"| {d.mean:+.3f} [{d.low:+.3f}, {d.high:+.3f}] | {p.p:.3g} | {h:.3g} | {'yes' if h < 0.05 else 'no'} |"
        )
    return lines


def agreement_lines(title: str, rows: Mapping[str, Agreement]) -> list[str]:
    lines = [
        f"| {title} | κ 3-class [95%] | κ worst vs rest [95%] | Raw agreement | n |",
        "| --- | --- | --- | --- | --- |",
    ]
    for name, a in rows.items():
        lines.append(f"| {name} | {interval(a.three)} | {interval(a.two)} | {share(a.agreed, a.n)} | {a.n} |")
    return lines


def confusion(rated: Sequence[tuple[str, str]], rater: str) -> list[str]:
    table = Counter(rated)
    lines = [
        f"| {rater} \\ adjudicated | " + " | ".join(CORRECT) + " | Precision |",
        "| --- " * (len(CORRECT) + 2) + "|",
    ]
    for v in CORRECT:
        row = [table[v, h] for h in CORRECT]
        lines.append(f"| {v} | " + " | ".join(map(str, row)) + f" | {share(table[v, v], sum(row))} |")
    recall = [share(table[h, h], sum(table[v, h] for v in CORRECT)) for h in CORRECT]
    lines.append("| Recall | " + " | ".join(recall) + " | |")
    return lines


def rated(key: Mapping[str, Any], labels: Mapping[str, Mapping[str, str]], rater: str) -> list[tuple[str, str]]:
    return [(it[rater], labels[it["item"]]["correct"]) for it in key["items"] if it.get(rater)]


def support_table(results: Sequence[RunResult]) -> list[str]:
    lines = ["| Run | " + " | ".join(SUPPORTED) + " |", "| --- " * (len(SUPPORTED) + 1) + "|"]
    for r in results:
        lines.append(f"| `{r.run}` | " + " | ".join(share(r.supported[s], r.shown) for s in SUPPORTED) + " |")
    return lines


def analysis(key: Mapping[str, Any], labels: Mapping[str, Mapping[str, str]]) -> list[str]:
    results = [run_result(key, labels, r) for r in key["runs"]]
    return [
        "Wrong of returned and correct of shown with Wilson 95% intervals; target met when wrong of returned "
        "is at most 5% at coverage of at least 70%, shown below 5% when the upper bound is at most 5%.",
        "",
        *run_table(results),
        "",
        "Paired on test questions both runs returned without error; exact McNemar test, paired bootstrap interval "
        f"({PAIRED_RESAMPLES:,} resamples, seed {SEED}), Holm across the four tests of this table.",
        "",
        *pair_table(pairs(key, labels)),
        "",
        "Supported: do the cited passages state everything the answer says.",
        "",
        *support_table(results),
    ]


def report(
    name: str,
    manifest: Mapping[str, Any],
    key: Mapping[str, Any],
    r1: Mapping[str, Mapping[str, str]],
    r2: Mapping[str, Mapping[str, str]],
    decisions: Sequence[Mapping[str, str]],
    provenance: Mapping[str, str],
) -> str:
    items = [it["item"] for it in key["items"]]
    raters = {f: agree([r1[i][f] for i in items], [r2[i][f] for i in items], labels) for f, labels in FIELDS.items()}
    merged, unresolved = merge(r1, r2, decisions)
    kappa = raters["correct"].three.mean
    judged = rated(key, merged, "judge")
    reviewed = rated(key, merged, "assistant")
    against = {
        "LLM judge": agree([j for j, _ in judged], [h for _, h in judged], CORRECT),
        "AI assistant review": agree([a for a, _ in reviewed], [h for _, h in reviewed], CORRECT),
    }
    lines = [
        f"# {name}",
        "",
        "Label type: **human-labelled**. Two reviewers labelled every item blind to run, version, judge, verifier, "
        "confidence and the assistant's review; disagreements adjudicated as pre-registered in "
        "`docs/prereg/2026-11-20-blind-answer-audit.md`.",
        "",
        f"- Analysed: {provenance['date']} at commit {provenance['sha']}.",
        f"- Sheets generated: {manifest['created']} at commit {manifest['git_sha']}"
        + (" (working tree had changes)" if manifest.get("git_dirty") else "")
        + f"; seeds {', '.join(map(str, manifest['seeds']))}.",
        f"- Items: {len(items)}. Tiers of the items' cases: "
        + "; ".join(f"{s}: {json.dumps(v['tiers'], sort_keys=True)}" for s, v in manifest["eval_sets"].items())
        + ". Confirm and sealed cases were read before this audit and are not reported as hold-out results.",
        "- Generators: "
        + "; ".join(f"`{r['run']}` {json.dumps(r['generators'], sort_keys=True)}" for r in manifest["runs"])
        + f". Judge: {manifest['judge']}.",
        "",
        "## Reviewer agreement (raw labels, before adjudication)",
        "",
        *agreement_lines("Field", {f: raters[f] for f in FIELDS}),
        "",
        f"κ for `correct` over three classes is {kappa:.2f}; "
        + (
            f"below {KAPPA_FLOOR}, so the rubric is **unreliable** and every number below must be read with that κ."
            if kappa < KAPPA_FLOOR
            else f"at or above {KAPPA_FLOOR}, so the rubric is treated as reliable."
        ),
        "",
        f"Disagreements adjudicated: {len(decisions)}; unresolved (stricter label kept): {len(unresolved)}"
        + (f" ({', '.join(f'{i} {f}' for i, f in unresolved)})" if unresolved else "")
        + ".",
        "",
        "## Results",
        "",
        *analysis(key, merged),
        "",
        "## Model raters against the adjudicated labels",
        "",
        "Judge `incorrect` is mapped to `wrong`. The judge ran only on questions labelled answerable; the assistant "
        "reviewed only the verdicts the judge called incorrect.",
        "",
        *agreement_lines("Rater", against),
        "",
        *confusion(judged, "LLM judge"),
        "",
        "## Sensitivity: partial counted as wrong",
        "",
        "Pre-registered variant. Every adjudicated `partial` becomes `wrong`, and the same analysis runs again.",
        "",
        *analysis(key, harsh(merged)),
    ]
    return "\n".join(lines).rstrip() + "\n"

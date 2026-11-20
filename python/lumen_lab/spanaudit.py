import json
import sqlite3
from collections import Counter
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np

from lumen_lab import audit

CONTAINS = ("yes", "partly", "no")
AMBIGUOUS = ("no", "possibly", "yes")
FIELDS = {"contains": CONTAINS, "ambiguous": AMBIGUOUS}
SEED = 7
PER_SET = 50
PRACTICE = 5
CONTEXT = 400
CONTAINMENT_FLOOR = 0.9
AMBIGUITY_CEILING = 0.1
MIN_STRATUM = 10
NAME = "span-validation"
PURPOSE = "span validation sheets"
PREREG = "docs/prereg/2026-11-20-span-validation.md"
KEY_FIELDS = ("item", "eval_set", "collection", "case_id", "kind", "split", "review")
OPEN, CLOSE = "⟦", "⟧"

RUBRIC = "\n".join(
    [
        "Label every item on its own. Judge the gold spans against the question, using the source corpus at the "
        "pinned revision. The context is there to show where a span starts and ends; only the span counts.",
        "",
        "contains (do the gold spans, as shown, state the answer to the question as asked?):",
        "- yes: the spans state the whole answer.",
        "- partly: they state part of it: one of two things asked, an answer that runs past the edge of the span, "
        "or one of two spans missing the piece it should give.",
        "- no: they do not state the answer, or state a different item's.",
        "",
        "ambiguous (could a careful reader take the question to ask about something else, or is it answered as "
        "well by another place in the corpus?):",
        "- no: the question picks out one thing and the gold location is the place that answers it.",
        "- possibly: it can be read two ways, or another passage probably answers it but you did not confirm one.",
        "- yes: several items fit the question, or you found another passage that answers it as well or "
        "differently. Give that path in the note.",
        "",
        "Fill in the labels file that comes with this sheet: one row per item, `contains` and `ambiguous` from the "
        "lists above, and an optional note. Do not open `key.json`, `benchmarks/review/`, `docs/devlog/M2.md` or "
        "the eval-set exports until both reviewers have finished, and do not discuss items with the other reviewer "
        "before then.",
    ]
)


class Invalid(Exception):
    pass


@dataclass(frozen=True)
class Population:
    eval_set: str
    splits: tuple[str, ...] = ()
    tier_split: str | None = None


POPULATIONS = (
    Population("rust-template-300", splits=("train", "dev")),
    Population("rust-synth-300", tier_split="rust-synth-300-g1"),
    Population("rmcp-synth-300", tier_split="rmcp-synth-300-g4"),
)


def load_cases(db: sqlite3.Connection, eval_set: str) -> list[dict[str, Any]]:
    rows = db.execute(
        "select e.id, e.question, e.gold_spans, e.anchors, e.kind, e.split, e.stale, e.review, c.name "
        "from eval_cases e join eval_sets s on s.id = e.eval_set_id join collections c on c.id = s.collection_id "
        "where s.name = ? order by e.id",
        (eval_set,),
    ).fetchall()
    return [
        {
            "id": r[0],
            "question": r[1],
            "gold_spans": json.loads(r[2]),
            "anchors": json.loads(r[3]),
            "kind": r[4],
            "split": r[5],
            "stale": bool(r[6]),
            "review": r[7],
            "collection": r[8],
        }
        for r in rows
    ]


def eligible(
    cases: Sequence[Mapping[str, Any]], population: Population, tier_ids: Collection[str] = ()
) -> list[Mapping[str, Any]]:
    return [
        c
        for c in cases
        if c["gold_spans"]
        and not c["stale"]
        and c["review"] != "rejected"
        and (c["split"] in population.splits or c["id"] in tier_ids)
    ]


def allocate(counts: Mapping[str, int], total: int) -> dict[str, int]:
    size = sum(counts.values())
    if total >= size:
        return dict(counts)
    exact = {k: total * n / size for k, n in counts.items()}
    out = {k: int(v) for k, v in exact.items()}
    for k in sorted(exact, key=lambda k: (out[k] - exact[k], k))[: total - sum(out.values())]:
        out[k] += 1
    return out


def draw(
    pools: Mapping[str, Sequence[Mapping[str, Any]]], per_set: int = PER_SET, practice: int = PRACTICE
) -> tuple[list[dict[str, Any]], list[dict[str, Any]], dict[str, Any]]:
    rng = np.random.default_rng(SEED)
    chosen: list[dict[str, Any]] = []
    left: list[dict[str, Any]] = []
    summary: dict[str, Any] = {}
    for eval_set, cases in pools.items():
        strata: dict[str, list[Mapping[str, Any]]] = {}
        for c in sorted(cases, key=lambda c: c["id"]):
            strata.setdefault(c["kind"], []).append(c)
        quota = allocate({k: len(v) for k, v in sorted(strata.items())}, per_set)
        for kind, members in sorted(strata.items()):
            picked = {int(i) for i in rng.permutation(len(members))[: quota[kind]]}
            for i, c in enumerate(members):
                (chosen if i in picked else left).append({**c, "eval_set": eval_set})
        summary[eval_set] = {
            "population": {k: len(v) for k, v in sorted(strata.items())},
            "sample": quota,
        }
    left.sort(key=lambda c: (c["eval_set"], c["id"]))
    extra = [left[int(i)] for i in rng.permutation(len(left))[:practice]]
    return chosen, extra, summary


def spans(case: Mapping[str, Any], documents: Mapping[str, tuple[str, str]]) -> list[dict[str, str]]:
    out = []
    for span, anchor in zip(case["gold_spans"], case["anchors"], strict=True):
        path, text = documents[span["document_id"]]
        start, end = span["start"], span["end"]
        if text[start:end] != anchor["text"]:
            raise Invalid(f"{case['id']}: gold span text differs from its stored anchor")
        out.append(
            {
                "path": path,
                "text": text[start:end],
                "before": text[max(0, start - CONTEXT) : start],
                "after": text[end : end + CONTEXT],
            }
        )
    return out


def record(case: Mapping[str, Any], documents: Mapping[str, tuple[str, str]]) -> dict[str, Any]:
    return {
        "eval_set": case["eval_set"],
        "collection": case["collection"],
        "case_id": case["id"],
        "kind": case["kind"],
        "split": case["split"],
        "review": case["review"],
        "question": case["question"],
        "spans": spans(case, documents),
    }


def documents(db: sqlite3.Connection, ids: Collection[str]) -> dict[str, tuple[str, str]]:
    out = {}
    for i in sorted(ids):
        row = db.execute("select uri, text from documents where id = ?", (i,)).fetchone()
        if row is None:
            raise Invalid(f"document {i} is gone")
        out[i] = (row[0], row[1])
    return out


def card(item: Mapping[str, Any]) -> list[str]:
    lines = [f"## {item['item']}", "", "**Question**", "", audit.fence(item["question"]), ""]
    n = len(item["spans"])
    for k, s in enumerate(item["spans"], 1):
        lines += [
            f"**Gold span {k} of {n}** `{s['path']}`",
            "",
            audit.fence(s["text"]),
            "",
            f"Context, span between {OPEN} and {CLOSE}:",
            "",
            audit.fence(f"{s['before']}{OPEN}{s['text']}{CLOSE}{s['after']}"),
            "",
        ]
    return lines


def sheet(title: str, preface: str, items: Sequence[Mapping[str, Any]]) -> str:
    lines = [f"# {title}", "", preface, "", "## Rubric", "", RUBRIC, ""]
    for item in items:
        lines += card(item)
    return "\n".join(lines).rstrip() + "\n"


def sheets(items: Sequence[Mapping[str, Any]], practice: Sequence[Mapping[str, Any]], preface: str) -> dict[str, str]:
    numbered = audit.number(items, "S", SEED)
    second = [numbered[i] for i in audit.order(len(numbered), SEED + 1)]
    trial = audit.number(practice, "P", SEED)
    key = {
        "items": [{k: i[k] for k in KEY_FIELDS} for i in numbered],
        "practice": [{k: i[k] for k in KEY_FIELDS} for i in trial],
    }
    return {
        "sheet-r1.md": sheet("Gold span validation, reviewer 1", preface, numbered),
        "sheet-r2.md": sheet("Gold span validation, reviewer 2", preface, second),
        "labels-r1.csv": audit.template([i["item"] for i in numbered], FIELDS),
        "labels-r2.csv": audit.template([i["item"] for i in second], FIELDS),
        "practice.md": sheet("Gold span validation, practice", preface, trial),
        "practice-labels.csv": audit.template([i["item"] for i in trial], FIELDS),
        "key.json": json.dumps(key, indent=1) + "\n",
    }


@dataclass(frozen=True)
class Rates:
    n: int
    contains: int
    contains_any: int
    ambiguous: int
    ambiguous_any: int

    @property
    def weak(self) -> bool:
        return self.contains / self.n < CONTAINMENT_FLOOR or self.ambiguous / self.n > AMBIGUITY_CEILING


def rates(labels: Sequence[Mapping[str, str]]) -> Rates:
    contains = Counter(v["contains"] for v in labels)
    ambiguous = Counter(v["ambiguous"] for v in labels)
    return Rates(
        len(labels),
        contains["yes"],
        contains["yes"] + contains["partly"],
        ambiguous["yes"],
        ambiguous["yes"] + ambiguous["possibly"],
    )


def groups(key: Mapping[str, Any], labels: Mapping[str, Mapping[str, str]]) -> dict[tuple[str, str], Rates]:
    found: dict[tuple[str, str], list[Mapping[str, str]]] = {}
    for it in key["items"]:
        found.setdefault((it["eval_set"], ""), []).append(labels[it["item"]])
        found.setdefault((it["eval_set"], it["kind"]), []).append(labels[it["item"]])
    return {g: rates(v) for g, v in found.items()}


def rate_table(found: Mapping[tuple[str, str], Rates], by_kind: bool) -> list[str]:
    lines = [
        "| Eval set | Kind | Contains: yes [95%] | yes or partly [95%] | Ambiguous: yes [95%] | yes or possibly [95%] "
        "| Weak |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for (eval_set, kind), r in found.items():
        if bool(kind) != by_kind:
            continue
        small = by_kind and r.n < MIN_STRATUM
        weak = "" if by_kind else ("yes" if r.weak else "no")
        lines.append(
            f"| {eval_set} | {kind or 'all'}{' (n < 10, not interpreted)' if small else ''} "
            f"| {audit.share(r.contains, r.n)} | {audit.share(r.contains_any, r.n)} "
            f"| {audit.share(r.ambiguous, r.n)} | {audit.share(r.ambiguous_any, r.n)} | {weak} |"
        )
    return lines


def report(
    name: str,
    manifest: Mapping[str, Any],
    key: Mapping[str, Any],
    r1: Mapping[str, Mapping[str, str]],
    r2: Mapping[str, Mapping[str, str]],
    decisions: Sequence[Mapping[str, str]],
    provenance: Mapping[str, str],
    one_labeller: bool = False,
) -> str:
    items = [it["item"] for it in key["items"]]
    raters = {
        f: audit.agree([r1[i][f] for i in items], [r2[i][f] for i in items], labels) for f, labels in FIELDS.items()
    }
    merged, unresolved = audit.merge(r1, r2, decisions, FIELDS)
    found = groups(key, merged)
    unreliable = [f for f, a in raters.items() if a.three.mean < audit.KAPPA_FLOOR]
    who = (
        "Label type: **human-labelled, one labeller, self-agreement**. One person labelled every sampled gold span "
        "twice, at least 7 days apart, in two orders; κ below is intra-rater (test-retest) agreement, not inter-rater "
        "reliability, and overstates reliability. "
        if one_labeller
        else "Label type: **human-labelled**. Two reviewers labelled every sampled gold span independently. "
    )
    agreement = "Self-agreement between the two passes" if one_labeller else "Reviewer agreement"
    lines = [
        f"# {name}",
        "",
        who + "Labels were blind to eval set, kind, generator, reference answer and review status; disagreements "
        f"adjudicated as pre-registered in `{PREREG}`.",
        "",
        f"- Analysed: {provenance['date']} at commit {provenance['sha']}.",
        f"- Sheets generated: {manifest['created']} at commit {manifest['git_sha']}"
        + (" (working tree had changes)" if manifest.get("git_dirty") else "")
        + f"; seed {manifest['seed']}.",
        f"- Items: {len(items)}. Population and sample by kind: "
        + "; ".join(
            f"{s}: population {json.dumps(v['population'], sort_keys=True)}, "
            f"sample {json.dumps(v['sample'], sort_keys=True)}"
            for s, v in manifest["eval_sets"].items()
        )
        + ".",
        "",
        f"## {agreement} (raw labels, before adjudication)",
        "",
        *audit.agreement_lines("Field", raters),
        "",
        (
            f"κ (three classes) below {audit.KAPPA_FLOOR} on {', '.join(unreliable)}: that rubric is **unreliable** "
            "and its rates below must be read with that κ."
            if unreliable
            else f"κ (three classes) at or above {audit.KAPPA_FLOOR} on both fields."
        ),
        "",
        f"Disagreements adjudicated: {len(decisions)}; unresolved (stricter label kept): {len(unresolved)}"
        + (f" ({', '.join(f'{i} {f}' for i, f in unresolved)})" if unresolved else "")
        + ".",
        "",
        "## Results",
        "",
        "Shares of sampled answerable cases with Wilson 95% intervals. A set is weak when containment is below "
        f'{CONTAINMENT_FLOOR:.0%} or ambiguity above {AMBIGUITY_CEILING:.0%} (point estimates). The "or partly" and '
        '"or possibly" columns are the pre-registered sensitivity variant.',
        "",
        *rate_table(found, by_kind=False),
        "",
        "## By kind (descriptive)",
        "",
        *rate_table(found, by_kind=True),
    ]
    return "\n".join(lines).rstrip() + "\n"

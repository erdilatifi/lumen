import csv
import io
import random
import string
import time
from collections import Counter, defaultdict
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np

from lumen_lab import stats
from lumen_lab.anchor import occurrences
from lumen_lab.audit import fence, holm, interval, kappa_interval
from lumen_lab.revisions import SEED, SOURCES

METHODS = ("anchor", "diff", "both", "exact", "dmp")
PRIMARY = "both"
HUMAN_QUOTA = {"T3": 200, "T2": 40, "T1": 40}
SECOND_SHARE = 0.2
SCORED = ("T0", "T1", "T2", "T3")
CONSTRUCTED = ("T0", "T1")
STRATA = ("T0", "T1", "T2", "T3", "T4")
CLASSES = ("exact", "moved", "edited", "deleted")
CONTEXT = 200
JACCARD = 0.5
DMP_TIMEOUT = 5.0
RESAMPLES = 10_000
THRESHOLD = (0.01, 0.03)
GITHUB = {
    "rust-book": "https://github.com/rust-lang/book/blob/{ref}/{path}",
    "rust-reference": "https://github.com/rust-lang/reference/blob/{ref}/{path}",
    "rmcp": "https://github.com/modelcontextprotocol/rust-sdk/blob/{ref}/{path}",
    "rust-releases": "https://raw.githubusercontent.com/rust-lang/rust/{ref}/{path}",
}

Output = dict[str, Any]


@dataclass(frozen=True)
class Verdict:
    deleted: bool
    landing: list[int] | None
    correct: bool


def jaccard(a: Sequence[int], b: Sequence[int]) -> float:
    inter = max(0, min(a[1], b[1]) - max(a[0], b[0]))
    union = max(a[1], b[1]) - min(a[0], b[0])
    return inter / union if union else float(a[0] == b[0])


def exact_baseline(new: str, text: str, start: int) -> Output:
    found = occurrences(new, text)
    if not found:
        return {"category": "stale", "landing": None}
    return {"category": "exact" if found[0] == start else "moved", "landing": [found[0], found[0] + len(text)]}


@dataclass(frozen=True)
class DmpDiff:
    diffs: list[tuple[int, str]]
    timed_out: bool


def dmp_engine() -> Any:
    from diff_match_patch import diff_match_patch

    engine = diff_match_patch()
    engine.Diff_Timeout = DMP_TIMEOUT
    return engine


def dmp_diff(old: str, new: str) -> DmpDiff:
    started = time.perf_counter()
    diffs: list[tuple[int, str]] = dmp_engine().diff_main(old, new)
    return DmpDiff(diffs, time.perf_counter() - started >= DMP_TIMEOUT)


def dmp_baseline(diffs: Sequence[tuple[int, str]], new: str, text: str, start: int, end: int) -> Output:
    deleted, old_at = 0, 0
    for op, chunk in diffs:
        if op == -1:
            deleted += max(0, min(end, old_at + len(chunk)) - max(start, old_at))
        if op != 1:
            old_at += len(chunk)
    if deleted * 2 > end - start:
        return {"category": "stale", "landing": None}
    engine = dmp_engine()
    s = engine.diff_xIndex(diffs, start)
    e = max(s, engine.diff_xIndex(diffs, end))
    if new[s:e] == text:
        return {"category": "exact" if s == start else "moved", "landing": [s, e]}
    return {"category": "changed", "landing": [s, e]}


def lumen_outputs(row: Mapping[str, Any], new: str, text: str) -> dict[str, Output]:
    anchor = row["anchor"]
    if anchor["kind"] == "stale":
        found: Output = {"category": "stale", "landing": None}
    else:
        category = anchor["kind"]
        if category == "exact" and len(occurrences(new, text)) >= 2:
            category = "context"
        found = {"category": category, "landing": [anchor["start"], anchor["end"]]}
    outputs = {"anchor": found}
    for method in ("diff", "both"):
        r = row[method]
        outputs[method] = {"category": r["kind"], "landing": None if r["kind"] == "stale" else [r["start"], r["end"]]}
    return outputs


def run_methods(
    spans: Sequence[Mapping[str, Any]], documents: Sequence[Mapping[str, Any]], remap_rows: Iterable[Mapping[str, Any]]
) -> list[dict[str, Any]]:
    lumen = {(r["id"], r["start"], r["end"]): r for r in remap_rows}
    docs = {d["id"]: d for d in documents}
    diffs: dict[str, DmpDiff] = {}
    items = []
    for span in spans:
        item = {
            k: span[k] for k in ("id", "pair", "source", "path", "new_path", "kind", "start", "end", "stratum", "truth")
        }
        if span["stratum"] == "T4":
            items.append(item | {"outputs": {}, "dmp_timed_out": False})
            continue
        doc_id = f"{span['pair']}:{span['path']}"
        doc = docs[doc_id]
        text, start, end = span["text"], span["start"], span["end"]
        if doc_id not in diffs:
            diffs[doc_id] = dmp_diff(doc["old"], doc["new"])
        outputs = lumen_outputs(lumen[(doc_id, start, end)], doc["new"], text)
        outputs["exact"] = exact_baseline(doc["new"], text, start)
        outputs["dmp"] = dmp_baseline(diffs[doc_id].diffs, doc["new"], text, start, end)
        items.append(item | {"outputs": outputs, "dmp_timed_out": diffs[doc_id].timed_out})
    return items


def human_sample(items: Sequence[Mapping[str, Any]], seed: int = SEED) -> list[Mapping[str, Any]]:
    chosen: list[Mapping[str, Any]] = []
    for name, quota in HUMAN_QUOTA.items():
        pool = sorted((i for i in items if i["stratum"] == name), key=lambda i: str(i["id"]))
        chosen.extend(random.Random(f"{seed}/human/{name}").sample(pool, min(quota, len(pool))))
    random.Random(f"{seed}/human/order").shuffle(chosen)
    return chosen


def letters(n: int) -> list[str]:
    alphabet = string.ascii_uppercase
    return [alphabet[i] if i < 26 else alphabet[i // 26 - 1] + alphabet[i % 26] for i in range(n)]


def candidates(item: Mapping[str, Any], seed: int = SEED) -> dict[str, list[int]]:
    spans = sorted({tuple(o["landing"]) for o in item["outputs"].values() if o["landing"] is not None})
    random.Random(f"{seed}/letters/{item['id']}").shuffle(spans)
    return {letter: list(span) for letter, span in zip(letters(len(spans)), spans, strict=True)}


def marked(text: str, start: int, end: int) -> str:
    left = max(0, start - CONTEXT)
    return f"{text[left:start]}⟦{text[start:end]}⟧{text[end : end + CONTEXT]}"


def sheet(
    sample: Sequence[Mapping[str, Any]],
    spans: Mapping[str, Mapping[str, Any]],
    documents: Mapping[str, Mapping[str, Any]],
) -> tuple[str, str, dict[str, Any]]:
    refs = {f"{s.name}": s.snapshots for s in SOURCES}
    lines = [
        "# Re-anchoring audit",
        "",
        "Protocol: `docs/prereg/2026-11-20-real-edit-reanchoring.md`. For each item: the cited text in revision N",
        "between ⟦ ⟧, then every place a method put it in revision N+1. Record in `labels.csv`:",
        "",
        "- `class`: `exact` (same text, same place), `moved` (same text, elsewhere), `edited` (the evidence is",
        "  still there but reworded), `deleted` (the evidence is no longer in this document);",
        "- `accept`: every letter that marks where the evidence now is, separated by spaces (may be empty);",
        "- `quote`: if no letter is right and the class is not `deleted`, copy the N+1 text where the evidence now is",
        "  from the linked file.",
        "",
    ]
    key: dict[str, Any] = {}
    for n, item in enumerate(sample, 1):
        label = f"R{n:03d}"
        span = spans[item["id"]]
        doc = documents[f"{item['pair']}:{item['path']}"]
        new_ref = item["pair"].split("..")[1]
        source_refs = refs[item["source"]]
        new_full = next(r for r in source_refs if r.startswith(new_ref))
        url = GITHUB[item["source"]].format(ref=new_full, path=item["new_path"])
        found = candidates(item)
        key[label] = {"id": item["id"], "stratum": item["stratum"], "candidates": found}
        lines += [
            f"## {label}",
            "",
            f"N: `{item['path']}`. N+1: [{item['new_path']}]({url}).",
            "",
            fence(marked(doc["old"], span["start"], span["end"])),
            "",
        ]
        if not found:
            lines += ["No method found a place. Search the linked file.", ""]
        for letter, (s, e) in found.items():
            lines += [f"**{letter}**", "", fence(marked(doc["new"], s, e)), ""]
    return "\n".join(lines).rstrip() + "\n", label_template(key), key


def read_labels(text: str, key: Mapping[str, Any]) -> dict[str, dict[str, str]]:
    rows = {r["item"]: r for r in csv.DictReader(io.StringIO(text))}
    problems = []
    for label, entry in key.items():
        row = rows.get(label)
        if row is None or row["class"] not in CLASSES:
            problems.append(f"{label}: class must be one of {', '.join(CLASSES)}")
            continue
        accepted = row["accept"].split()
        if any(a not in entry["candidates"] for a in accepted):
            problems.append(f"{label}: accept names a letter that is not on the sheet")
        if row["class"] != "deleted" and not accepted and not row["quote"].strip():
            problems.append(f"{label}: give a letter or a quote unless the class is deleted")
    if problems:
        raise ValueError("\n".join(problems))
    return {k: dict(v) for k, v in rows.items() if k in key}


def quote_span(new: str, quote: str) -> list[int] | None:
    found = occurrences(new, quote.strip())
    return [found[0], found[0] + len(quote.strip())] if found else None


def human_truth(entry: Mapping[str, Any], row: Mapping[str, str], new: str) -> dict[str, Any]:
    quoted = quote_span(new, row["quote"]) if row["quote"].strip() else None
    if row["quote"].strip() and quoted is None:
        raise ValueError(f"quote for {entry['id']} is not in the N+1 text")
    return {
        "class": row["class"],
        "accepted": [entry["candidates"][a] for a in row["accept"].split()],
        "quoted": quoted,
    }


def label_template(labels: Iterable[str]) -> str:
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["item", "class", "accept", "quote", "note"])
    writer.writerows([label, "", "", "", ""] for label in labels)
    return out.getvalue()


def second_reviewer(labels: Sequence[str], seed: int = SEED) -> list[str]:
    return sorted(random.Random(f"{seed}/second").sample(list(labels), round(SECOND_SHARE * len(labels))))


def apply_labels(
    items: Sequence[Mapping[str, Any]],
    key: Mapping[str, Any],
    labels: Mapping[str, Mapping[str, str]],
    documents: Mapping[str, Mapping[str, Any]],
) -> list[dict[str, Any]]:
    by_id = {entry["id"]: (entry, labels[label]) for label, entry in key.items()}
    out = []
    for item in items:
        found = by_id.get(item["id"])
        if found is not None and item["stratum"] in ("T2", "T3"):
            new = documents[f"{item['pair']}:{item['path']}"]["new"]
            out.append({**item, "truth": human_truth(*found, new)})
        else:
            out.append(dict(item))
    return out


def t1_check(
    items: Sequence[Mapping[str, Any]],
    key: Mapping[str, Any],
    labels: Mapping[str, Mapping[str, str]],
    documents: Mapping[str, Mapping[str, Any]],
) -> tuple[int, int]:
    by_id = {i["id"]: i for i in items}
    confirmed = total = 0
    for label, entry in key.items():
        if entry["stratum"] != "T1":
            continue
        item = by_id[entry["id"]]
        new = documents[f"{item['pair']}:{item['path']}"]["new"]
        human = human_truth(entry, labels[label], new)
        span = item["truth"]["span"]
        agrees = human["class"] != "deleted" and (
            span in human["accepted"] or (human["quoted"] is not None and jaccard(span, human["quoted"]) >= JACCARD)
        )
        confirmed += agrees
        total += 1
    return confirmed, total


def human_lines(
    items: Sequence[Mapping[str, Any]],
    key: Mapping[str, Any],
    labels: Mapping[str, Mapping[str, str]],
    second: Mapping[str, Mapping[str, str]] | None,
    documents: Mapping[str, Mapping[str, Any]],
) -> list[str]:
    lines = [
        "## Checks on the human labels",
        "",
        f"Constructed T1 truth confirmed by the reviewer: {rate(*t1_check(items, key, labels, documents))}.",
        "",
    ]
    classes = Counter(labels[label]["class"] for label in key)
    lines += ["Reviewer classes: " + ", ".join(f"{c} {classes.get(c, 0)}" for c in CLASSES) + ".", ""]
    if second:
        shared = sorted(second)
        k = kappa_interval([labels[i]["class"] for i in shared], [second[i]["class"] for i in shared], CLASSES)
        lines += [f"Cohen's κ on `class`, {len(shared)} items labelled twice: {interval(k)}.", ""]
    else:
        lines += ["No second reviewer; κ is not reported.", ""]
    return lines


def judge(item: Mapping[str, Any], output: Mapping[str, Any]) -> Verdict:
    truth = item["truth"]
    landing = output["landing"]
    deleted = truth["class"] == "deleted"
    if landing is None:
        return Verdict(deleted, None, deleted)
    if deleted:
        return Verdict(True, landing, False)
    if "span" in truth:
        return Verdict(False, landing, jaccard(landing, truth["span"]) >= JACCARD)
    correct = landing in truth["accepted"] or (
        truth["quoted"] is not None and jaccard(landing, truth["quoted"]) >= JACCARD
    )
    return Verdict(False, landing, correct)


def rate(k: int, n: int) -> str:
    if n == 0:
        return "n/a"
    lo, hi = stats.wilson(k, n)
    return f"{100 * k / n:.1f}% [{100 * lo:.1f}, {100 * hi:.1f}] ({k}/{n})"


def false_anchor(item: Mapping[str, Any], method: str) -> bool:
    v = judge(item, item["outputs"][method])
    return v.landing is not None and not v.correct


def measures(items: Sequence[Mapping[str, Any]], method: str) -> dict[str, tuple[int, int]]:
    verdicts = [judge(i, i["outputs"][method]) for i in items]
    kept = [v for v in verdicts if not v.deleted]
    gone = [v for v in verdicts if v.deleted]
    return {
        "false_anchor": (sum(v.landing is not None and not v.correct for v in verdicts), len(verdicts)),
        "stale_miss": (sum(v.landing is not None for v in gone), len(gone)),
        "false_stale": (sum(v.landing is None for v in kept), len(kept)),
        "correct": (sum(v.correct and v.landing is not None for v in kept), len(kept)),
    }


def exact_share(items: Sequence[Mapping[str, Any]], method: str) -> tuple[int, int]:
    landed = [i for i in items if i["outputs"][method]["landing"] is not None and "span" in i["truth"]]
    return sum(i["outputs"][method]["landing"] == i["truth"]["span"] for i in landed), len(landed)


def precision(items: Sequence[Mapping[str, Any]], method: str) -> dict[str, tuple[int, int]]:
    tally: dict[str, list[int]] = defaultdict(lambda: [0, 0])
    for i in items:
        output = i["outputs"][method]
        tally[output["category"]][0] += judge(i, output).correct
        tally[output["category"]][1] += 1
    return {k: (v[0], v[1]) for k, v in sorted(tally.items())}


def recall(items: Sequence[Mapping[str, Any]], method: str) -> dict[str, tuple[int, int]]:
    tally: dict[str, list[int]] = defaultdict(lambda: [0, 0])
    for i in items:
        tally[i["truth"]["class"]][0] += judge(i, i["outputs"][method]).correct
        tally[i["truth"]["class"]][1] += 1
    return {c: (tally[c][0], tally[c][1]) for c in CLASSES if c in tally}


def mcnemar(items: Sequence[Mapping[str, Any]], other: str) -> tuple[int, int, float]:
    only_primary = sum(false_anchor(i, PRIMARY) and not false_anchor(i, other) for i in items)
    only_other = sum(false_anchor(i, other) and not false_anchor(i, PRIMARY) for i in items)
    return only_primary, only_other, stats.sign_test(only_primary, only_other)


def population(
    by_stratum: Mapping[str, Sequence[Mapping[str, Any]]], weights: Mapping[str, int], method: str, seed: int = SEED
) -> tuple[float, float, float]:
    total = sum(weights[s] for s in by_stratum)
    flags = {s: np.array([false_anchor(i, method) for i in by_stratum[s]], dtype=float) for s in by_stratum}
    point = sum(weights[s] / total * flags[s].mean() for s in flags)
    rng = np.random.default_rng(seed)
    draws = np.zeros(RESAMPLES)
    for s, f in flags.items():
        draws += weights[s] / total * f[rng.integers(0, len(f), size=(RESAMPLES, len(f)))].mean(axis=1)
    lo, hi = np.percentile(draws, [2.5, 97.5])
    return float(point), float(lo), float(hi)


def table(header: Sequence[str], rows: Iterable[Sequence[str]]) -> list[str]:
    return [
        "| " + " | ".join(header) + " |",
        "|" + " --- |" * len(header),
        *("| " + " | ".join(r) + " |" for r in rows),
    ]


def failures(
    items: Sequence[Mapping[str, Any]],
    spans: Mapping[str, Mapping[str, Any]],
    documents: Mapping[str, Mapping[str, Any]],
    limit: int | None,
) -> list[str]:
    lines: list[str] = []
    wrong = [i for i in items if false_anchor(i, PRIMARY)]
    for item in wrong[:limit]:
        doc = documents[f"{item['pair']}:{item['path']}"]
        span = spans[item["id"]]
        s, e = item["outputs"][PRIMARY]["landing"]
        truth = item["truth"]
        where = truth.get("span") or truth.get("quoted")
        lines += [
            f"### {item['id']} ({item['stratum']}, {item['kind']}, `{item['path']}`)",
            "",
            "N:",
            "",
            fence(marked(doc["old"], span["start"], span["end"])),
            "",
            f"`{PRIMARY}` landed ({item['outputs'][PRIMARY]['category']}):",
            "",
            fence(marked(doc["new"], s, e)),
            "",
        ]
        if where:
            lines += ["Truth:", "", fence(marked(doc["new"], where[0], where[1])), ""]
    return lines or ["None.", ""]


def report(
    items: Sequence[Mapping[str, Any]],
    spans: Mapping[str, Mapping[str, Any]],
    documents: Mapping[str, Mapping[str, Any]],
    manifest: Mapping[str, Any],
    human: bool,
) -> tuple[list[str], dict[str, Any]]:
    counts = Counter(i["stratum"] for i in items)
    strata = SCORED if human else CONSTRUCTED
    by_stratum = {s: [i for i in items if i["stratum"] == s and i["truth"] is not None] for s in strata}
    scored = [i for s in strata for i in by_stratum[s]]
    summary: dict[str, Any] = {"strata": dict(counts), "methods": {}}
    lines = [
        "## Spans",
        "",
        *table(
            ["Stratum", "Spans", "Truth"],
            [
                [s, str(counts.get(s, 0)), t]
                for s, t in (
                    ("T0", "constructed"),
                    ("T1", "constructed"),
                    ("T2", "human"),
                    ("T3", "human"),
                    ("T4", "not scored"),
                )
            ],
        ),
        "",
        f"Pairs: {len(manifest['pairs'])}. Renames found: {sum(p['renames'] for p in manifest['pairs'])}. "
        f"Spans in documents where diff-match-patch hit its {DMP_TIMEOUT:g} s timeout: "
        f"{sum(i['dmp_timed_out'] for i in items)}.",
        "",
        *table(
            ["Pair", "Files N", "Identical", "Renamed", "No successor", *STRATA],
            [
                [
                    f"`{p['pair']}`",
                    str(p["files_old"]),
                    str(p["files_identical"]),
                    str(p["renames"]),
                    str(p["files_without_successor"]),
                    *(str(p["strata"].get(s, 0)) for s in STRATA),
                ]
                for p in manifest["pairs"]
            ],
        ),
        "",
        "## False anchors per stratum",
        "",
        "A false anchor is a landing that is not where the evidence is. Wilson 95% intervals;"
        " denominators are all scored spans of the stratum.",
        "",
        *table(
            ["Method", *strata],
            [[m, *(rate(*measures(by_stratum[s], m)["false_anchor"]) for s in strata)] for m in METHODS],
        ),
        "",
        "## False stale per stratum",
        "",
        "Stale although the evidence is still there; denominators are spans whose evidence was not deleted.",
        "",
        *table(
            ["Method", *strata],
            [[m, *(rate(*measures(by_stratum[s], m)["false_stale"]) for s in strata)] for m in METHODS],
        ),
        "",
    ]
    if human:
        lines += [
            "## Stale misses",
            "",
            "A landing although the evidence was deleted.",
            "",
            *table(
                ["Method", *strata],
                [[m, *(rate(*measures(by_stratum[s], m)["stale_miss"]) for s in strata)] for m in METHODS],
            ),
            "",
        ]
    lines += [
        "## Landings on the exact truth span",
        "",
        "Of correct and incorrect landings on constructed strata, the share equal to the truth span.",
        "",
        *table(
            ["Method", "Exact span"],
            [[m, rate(*exact_share([i for s in CONSTRUCTED for i in by_stratum[s]], m))] for m in METHODS],
        ),
        "",
    ]
    lines += [
        "## Precision per output category",
        "",
        "Correct outputs over outputs in the category, all scored strata pooled.",
        "",
    ]
    for m in METHODS:
        lines += [f"`{m}`: " + "; ".join(f"{c} {rate(*kn)}" for c, kn in precision(scored, m).items()), ""]
    lines += [
        "## Recall per true class",
        "",
        *table(
            ["Method", *CLASSES], [[m, *(rate(*recall(scored, m).get(c, (0, 0))) for c in CLASSES)] for m in METHODS]
        ),
        "",
    ]
    by_source = sorted({i["source"] for i in scored})
    lines += [
        "## False anchors by source and unit kind",
        "",
        *table(
            ["Method", *by_source, "block", "sentence"],
            [
                [
                    m,
                    *(
                        rate(*measures([i for i in scored if i["source"] == src], m)["false_anchor"])
                        for src in by_source
                    ),
                    *(
                        rate(*measures([i for i in scored if i["kind"] == k], m)["false_anchor"])
                        for k in ("block", "sentence")
                    ),
                ]
                for m in METHODS
            ],
        ),
        "",
    ]
    tests = [mcnemar(scored, m) for m in METHODS if m != PRIMARY]
    adjusted = holm([t[2] for t in tests])
    lines += [
        "## `both` against each method on false anchors",
        "",
        "Exact McNemar test on the discordant items, Holm-corrected over four comparisons.",
        "",
        *table(
            ["Other", "Only `both` wrong", "Only other wrong", "p", "Holm p"],
            [
                [m, str(t[0]), str(t[1]), f"{t[2]:.3g}", f"{a:.3g}"]
                for m, t, a in zip([m for m in METHODS if m != PRIMARY], tests, adjusted, strict=True)
            ],
        ),
        "",
    ]
    for m in METHODS:
        summary["methods"][m] = {s: measures(by_stratum[s], m) for s in strata}
    if human:
        weights = {s: counts[s] for s in SCORED}
        pop = {m: population(by_stratum, weights, m) for m in METHODS}
        summary["population"] = pop
        point, _, hi = pop[PRIMARY]
        verdict = "meets" if point <= THRESHOLD[0] and hi <= THRESHOLD[1] else "does not meet"
        lines += [
            "## Population false-anchor rate",
            "",
            "Strata weighted by their share of scored spans; stratified bootstrap, 10,000 resamples.",
            "",
            *table(
                ["Method", "False anchor"],
                [[m, f"{100 * p:.2f}% [{100 * lo_:.2f}, {100 * hi_:.2f}]"] for m, (p, lo_, hi_) in pop.items()],
            ),
            "",
            f"`both` {verdict} the pre-registered threshold (point at most 1%, upper bound at most 3%).",
            "",
        ]
    lines += [
        "## Failure examples",
        "",
        "Every false anchor of `both` on constructed strata" + (", and up to 20 on human strata." if human else "."),
        "",
    ]
    lines += failures([i for s in CONSTRUCTED for i in by_stratum[s]], spans, documents, None)
    if human:
        lines += failures([i for s in ("T2", "T3") for i in by_stratum[s]], spans, documents, 20)
    return lines, summary


def document(body: Sequence[str], provenance: Mapping[str, str], human: bool) -> str:
    tiers = (
        "T0 and T1 constructed from the revision pair; T2 and T3 human-labelled by the owner"
        if human
        else "T0 and T1 constructed from the revision pair; T2 and T3 await human labels and are not scored"
    )
    head = [
        "# Re-anchoring on real revisions",
        "",
        "Pre-registered in `docs/prereg/2026-11-20-real-edit-reanchoring.md`.",
        "",
        *(f"- {k}: {v}" for k, v in provenance.items()),
        f"- Seed: {SEED}",
        f"- Truth: {tiers}",
        "- Models: none; no method uses a learned model",
        "",
    ]
    return "\n".join([*head, *body]).rstrip() + "\n"

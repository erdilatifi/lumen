import json
import re
from collections import Counter
from collections.abc import Iterable
from dataclasses import dataclass, field
from typing import Any

from lumen_lab import spans, stats
from lumen_lab.runner import METRICS

TOKEN = re.compile(r"\w+|[^\w\s]")
NOWHERE = spans.Span("", 0, 0)
FORMAT_VERSION = "1.0"
SUPPORTED_MAJOR = re.compile(r"1\.\d+")


class ResultsFormatError(ValueError):
    pass


def is_offset(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def check_passage(passage: Any, where: str) -> None:
    if not isinstance(passage, dict):
        raise ResultsFormatError(f"{where}: a passage must be an object")
    for key in ("text", "document"):
        if key in passage and not isinstance(passage[key], str):
            raise ResultsFormatError(f"{where}.{key}: must be a string")
    has_start, has_end = "start" in passage, "end" in passage
    if has_start != has_end:
        raise ResultsFormatError(f"{where}: give both start and end, or neither")
    if has_start:
        if not (is_offset(passage["start"]) and is_offset(passage["end"])):
            raise ResultsFormatError(f"{where}: start and end must be non-negative integers")
        if passage["end"] < passage["start"]:
            raise ResultsFormatError(f"{where}: end must not be before start")
        if "document" not in passage:
            raise ResultsFormatError(f"{where}: start and end need a document")
    elif "text" not in passage:
        raise ResultsFormatError(f"{where}: needs text, or document with start and end")


def check_result(line: Any, where: str) -> dict[str, Any]:
    if not isinstance(line, dict):
        raise ResultsFormatError(f"{where}: must be a JSON object")
    version = line.get("version", FORMAT_VERSION)
    if not isinstance(version, str) or not SUPPORTED_MAJOR.fullmatch(version):
        raise ResultsFormatError(
            f"{where}.version: {version!r} is not supported; this lumen-lab reads results format 1.x"
        )
    if not any(isinstance(line.get(k), str) for k in ("id", "question")):
        raise ResultsFormatError(f"{where}: needs a string id or question")
    for key in ("id", "question"):
        if key in line and not isinstance(line[key], str):
            raise ResultsFormatError(f"{where}.{key}: must be a string")
    passages = line.get("passages")
    if not isinstance(passages, list):
        raise ResultsFormatError(f"{where}.passages: required, a list in rank order")
    for i, passage in enumerate(passages):
        check_passage(passage, f"{where}.passages[{i}]")
    return line


def parse_results(text: str) -> list[dict[str, Any]]:
    results = []
    for number, raw in enumerate(text.splitlines(), 1):
        if not raw.strip():
            continue
        try:
            line = json.loads(raw)
        except json.JSONDecodeError as err:
            raise ResultsFormatError(f"line {number}: not valid JSON ({err.msg})") from err
        results.append(check_result(line, f"line {number}"))
    return results


@dataclass(frozen=True)
class Document:
    id: str
    uri: str
    text: str


@dataclass(frozen=True)
class Located:
    span: spans.Span | None
    how: str
    tokens: int


@dataclass
class Corpus:
    documents: list[Document]
    _normalized: dict[str, tuple[str, list[int]]] = field(default_factory=dict)

    def resolve(self, ref: str | None) -> list[Document]:
        if not ref:
            return self.documents
        clean = ref.replace("\\", "/").strip()
        exact = [d for d in self.documents if clean in (d.id, d.uri.replace("\\", "/"))]
        if exact:
            return exact
        tail = clean.lstrip("./")
        return [d for d in self.documents if d.uri.replace("\\", "/").endswith("/" + tail)]

    def normalized(self, doc: Document) -> tuple[str, list[int]]:
        if doc.id not in self._normalized:
            self._normalized[doc.id] = collapse(doc.text)
        return self._normalized[doc.id]


def token_count(text: str) -> int:
    return sum(1 for _ in TOKEN.finditer(text))


def collapse(text: str) -> tuple[str, list[int]]:
    chars: list[str] = []
    positions: list[int] = []
    for i, ch in enumerate(text):
        if ch.isspace():
            if not chars or chars[-1] == " ":
                continue
            ch = " "
        chars.append(ch)
        positions.append(i)
    return "".join(chars), positions


def locate(passage: dict[str, Any], corpus: Corpus) -> Located:
    text = str(passage.get("text") or "")
    candidates = corpus.resolve(passage.get("document"))
    if "start" in passage and "end" in passage and len(candidates) == 1:
        doc = candidates[0]
        start, end = max(0, int(passage["start"])), min(len(doc.text), int(passage["end"]))
        return Located(spans.Span(doc.id, start, end), "offsets", token_count(text or doc.text[start:end]))
    tokens = token_count(text)
    if not text.strip():
        return Located(None, "unlocated", tokens)
    for doc in candidates:
        at = doc.text.find(text)
        if at >= 0:
            return Located(spans.Span(doc.id, at, at + len(text)), "exact", tokens)
    needle = " ".join(text.split())
    for doc in candidates:
        flat, positions = corpus.normalized(doc)
        at = flat.find(needle)
        if at >= 0:
            return Located(spans.Span(doc.id, positions[at], positions[at + len(needle) - 1] + 1), "whitespace", tokens)
    return Located(None, "unlocated", tokens)


def new_tokens(item: Located, chosen: list[Located]) -> int:
    if item.span is None:
        return item.tokens
    shared = min(
        item.span.length,
        sum(spans.intersection(spans.merge([item.span]), spans.merge([c.span])) for c in chosen if c.span),
    )
    return item.tokens - item.tokens * shared // max(1, item.span.length)


def pack(ranked: list[Located], budget: int) -> list[Located]:
    chosen: list[Located] = []
    used = 0
    for item in ranked:
        cost = new_tokens(item, chosen)
        if used + cost <= budget:
            used += cost
            chosen.append(item)
    return chosen


def positions(items: list[Located]) -> list[spans.Span]:
    return [i.span or NOWHERE for i in items]


def score_case(case: dict[str, Any], ranked: list[Located], budget: int) -> dict[str, Any]:
    gold = [spans.Span(g["document_id"], int(g["start"]), int(g["end"])) for g in case["gold_spans"]]
    context = pack(ranked, budget)
    row: dict[str, Any] = {
        "case_id": case["id"],
        "kind": case.get("kind", ""),
        "context_tokens": sum(r.tokens for r in context),
        "passages": len(ranked),
        "located": Counter(r.how for r in ranked),
    }
    if gold:
        row |= {
            "recall_at_budget": spans.recall(gold, positions(context)),
            "context_precision": spans.precision(gold, positions(context)),
            "mrr": spans.reciprocal_rank(gold, positions(ranked)),
            "ndcg_at_10": spans.ndcg(gold, positions(ranked), 10),
        }
    return row


def match_results(cases: list[dict[str, Any]], results: Iterable[dict[str, Any]]) -> tuple[dict[str, list[Any]], int]:
    by_id = {c["id"]: c for c in cases}
    by_question = {" ".join(c["question"].split()).lower(): c for c in cases}
    matched: dict[str, list[Any]] = {}
    unknown = 0
    for r in results:
        case = by_id.get(str(r.get("id", ""))) or by_question.get(" ".join(str(r.get("question", "")).split()).lower())
        if case is None:
            unknown += 1
            continue
        matched[case["id"]] = list(r.get("passages", []))
    return matched, unknown


def score(
    cases: list[dict[str, Any]], documents: list[Document], results: Iterable[dict[str, Any]], budget: int
) -> dict[str, Any]:
    corpus = Corpus(documents)
    matched, unknown = match_results(cases, results)
    rows = [
        score_case(case, [locate(p, corpus) for p in matched.get(case["id"], [])], budget)
        for case in cases
        if not case.get("stale")
    ]
    answerable = [r for r in rows if "recall_at_budget" in r]
    located: Counter[str] = Counter()
    for r in rows:
        located.update(r["located"])
    return {
        "metrics": {m: stats.bootstrap([r[m] for r in answerable]) for m in METRICS},
        "rows": rows,
        "cases": len(rows),
        "answered": sum(1 for c in cases if c["id"] in matched),
        "unknown_results": unknown,
        "located": dict(located),
        "budget": budget,
    }


def report(name: str, data_source: str, result: dict[str, Any]) -> str:
    located = result["located"]
    passages = sum(located.values())
    lines = [
        f"# {name}",
        "",
        f"Data source: **{data_source}**. Intervals are bootstrap 95%. Budget {result['budget']} tokens.",
        "",
        "| Metric | Value | n |",
        "| --- | --- | --- |",
    ]
    labels = {
        "recall_at_budget": f"Recall@{result['budget']}",
        "context_precision": "Context precision",
        "mrr": "MRR",
        "ndcg_at_10": "nDCG@10",
    }
    for key in METRICS:
        e: stats.Estimate = result["metrics"][key]
        lines.append(f"| {labels[key]} | {e.mean:.3f} [{e.low:.3f}, {e.high:.3f}] | {e.n} |")
    lines += [
        "",
        f"Results for {result['answered']} of {result['cases']} cases; "
        f"{result['unknown_results']} result lines matched no case.",
        f"{passages} passages: "
        + ", ".join(f"{located.get(k, 0)} {k}" for k in ("offsets", "exact", "whitespace", "unlocated"))
        + ". Unlocated passages use budget but count as no evidence.",
    ]
    return "\n".join(lines)


def compare(baseline: dict[str, Any], candidate: dict[str, Any], baseline_name: str) -> str:
    base = {r["case_id"]: r for r in baseline["rows"] if "recall_at_budget" in r}
    cand = {r["case_id"]: r for r in candidate["rows"] if "recall_at_budget" in r}
    ids = [i for i in base if i in cand]
    lines = [
        "",
        f"## Against {baseline_name}",
        "",
        "Paired bootstrap interval and sign-flip permutation test on the same questions and gold spans; "
        f"Benjamini-Hochberg at q={stats.FDR:.2f} across metrics.",
        "",
        "| Metric | Change [95%] | Permutation p | MDE | Verdict |",
        "| --- | --- | --- | --- | --- |",
    ]
    comparisons = {key: stats.paired([cand[i][key] for i in ids], [base[i][key] for i in ids]) for key in METRICS}
    flags = stats.benjamini_hochberg([c.p_value for c in comparisons.values()])
    for (key, c), flag in zip(comparisons.items(), flags, strict=True):
        row = stats.SweepRow(key, c, flag)
        lines.append(
            f"| {key} | {c.delta.mean:+.3f} [{c.delta.low:+.3f}, {c.delta.high:+.3f}] | {c.p_value:.3f} "
            f"| {c.mde:.3f} | {row.verdict} |"
        )
    change = {i: cand[i]["recall_at_budget"] - base[i]["recall_at_budget"] for i in ids}
    for label, sign in (("lost", -1), ("gained", 1)):
        moved = [i for i in ids if change[i] * sign > 0]
        detail = ", ".join(
            f"{i} ({base[i]['recall_at_budget']:.2f} → {cand[i]['recall_at_budget']:.2f})" for i in moved
        )
        lines.append(f"\nEvidence {label}: {len(moved)} of {len(ids)} questions{'. ' + detail if moved else '.'}")
    return "\n".join(lines)

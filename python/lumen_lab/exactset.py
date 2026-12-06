import json
from collections import Counter
from collections.abc import Iterable
from pathlib import Path
from typing import Any

from lumen_lab import exact, reference

ERROR_CAUSES = frozenset({"negation", "attribution", "condition", "scope", "entity", "partial"})
CLEAN_CAUSES = frozenset({"clean", "clean-hard"})
FIELDS = {
    "id": str,
    "question": str,
    "passages": list,
    "answer": str,
    "quote_sentence": str,
    "quote_passage": int,
    "context_error": bool,
    "cause": str,
}
MIN_QUOTE_WORDS = 6


def problem(item: dict[str, Any]) -> str | None:
    if any(not isinstance(item.get(k), t) for k, t in FIELDS.items()):
        return "schema"
    passages = item["passages"]
    if not 1 <= len(passages) <= 3 or not all(isinstance(p, str) and p.strip() for p in passages):
        return "passages"
    if item["cause"] not in (ERROR_CAUSES if item["context_error"] else CLEAN_CAUSES):
        return "cause"
    if len(item["quote_sentence"].split()) < MIN_QUOTE_WORDS:
        return "short-quote"
    if not 0 <= item["quote_passage"] < len(passages):
        return "quote-passage"
    return None


def answer_span(item: dict[str, Any]) -> tuple[int, int] | None:
    answer, quote = item["answer"], item["quote_sentence"]
    if answer.count(quote) != 1:
        return None
    start = answer.index(quote)
    span = (start, start + len(quote))
    return span if span in exact.sentences(answer) else None


def passage_span(item: dict[str, Any]) -> tuple[int, int] | None:
    passage, quote = item["passages"][item["quote_passage"]], item["quote_sentence"]
    core = quote.rstrip(".!?")
    if not core or passage.count(core) != 1:
        return None
    start = passage.index(core)
    return start, start + (len(quote) if passage.startswith(quote, start) else len(core))


def matched(item: dict[str, Any], quote: tuple[int, int]) -> bool:
    passages = item["passages"]
    found = exact.find_all(item["quote_sentence"], passages, range(len(passages)))
    return any(o.passage == item["quote_passage"] and o.start < quote[1] and o.end > quote[0] for o in found)


def validate(items: Iterable[dict[str, Any]]) -> tuple[list[dict[str, Any]], Counter[str]]:
    kept: list[dict[str, Any]] = []
    dropped: Counter[str] = Counter()
    seen: set[str] = set()
    for item in items:
        reason = problem(item)
        answer = passage = None
        if reason is None and item["id"] in seen:
            reason = "duplicate-id"
        if reason is None and (answer := answer_span(item)) is None:
            reason = "answer-span"
        if reason is None and (passage := passage_span(item)) is None:
            reason = "passage-span"
        if reason is None and passage is not None and not matched(item, passage):
            reason = "no-match"
        if reason is not None or answer is None or passage is None:
            dropped[reason or "invalid"] += 1
            continue
        seen.add(item["id"])
        kept.append(
            {
                **item,
                "answer_quote": list(answer),
                "quote": {"passage": item["quote_passage"], "start": passage[0], "end": passage[1]},
            }
        )
    return kept, dropped


def read_items(paths: Iterable[Path]) -> tuple[list[dict[str, Any]], int]:
    items: list[dict[str, Any]] = []
    unreadable = 0
    for path in paths:
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            try:
                row = json.loads(line)
            except json.JSONDecodeError:
                unreadable += 1
                continue
            if isinstance(row, dict):
                items.append(row)
            else:
                unreadable += 1
    return items, unreadable


def label(item: dict[str, Any]) -> str:
    value = item.get("context_error")
    return "error" if value is True else "clean" if value is False else "unlabelled"


def summary(
    items: list[dict[str, Any]], kept: list[dict[str, Any]], dropped: Counter[str], unreadable: int
) -> dict[str, Any]:
    by_label = Counter(map(label, items))
    by_label.subtract(Counter(map(label, kept)))
    return {
        "kept": len(kept),
        "errors": sum(i["context_error"] for i in kept),
        "clean": sum(not i["context_error"] for i in kept),
        "causes": dict(sorted(Counter(i["cause"] for i in kept).items())),
        "dropped": dict(sorted(dropped.items())),
        "dropped_by_label": {k: v for k, v in sorted(by_label.items()) if v},
        "unreadable": unreadable,
    }


def build(sources: list[Path], out: Path) -> dict[str, Any]:
    items, unreadable = read_items(sources)
    kept, dropped = validate(items)
    out.write_bytes(reference.jsonl(kept))
    return {**summary(items, kept, dropped, unreadable), "sha256": reference.text_hash(out.read_bytes())}


def sample_natural(fit: Path, manifest: Path, out: Path) -> dict[str, Any]:
    data = fit.read_bytes()
    records = reference.read_jsonl(fit)
    salt = json.loads(manifest.read_text(encoding="utf-8"))["salt"]
    items = exact.natural(reference.groups(records), salt)
    ids = "\n".join(f"{i['id']}:{i['index']}" for i in items)
    body = {
        "source": fit.name,
        "source_sha256": reference.text_hash(data),
        "label_type": "external human-labelled",
        "groups": len(reference.groups(records)),
        "count": len(items),
        "ids_sha256": reference.digest(ids),
        "items": items,
    }
    out.write_text(json.dumps(body, indent=1) + "\n", encoding="utf-8", newline="\n")
    return {k: v for k, v in body.items() if k != "items"}

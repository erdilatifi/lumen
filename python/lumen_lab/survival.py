import json
import re
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab.client import Lumen

METHODS = ("anchor", "diff", "both")
EDITS = ("typo", "insert", "reflow", "quotes", "move", "delete")
INSERTED = "A paragraph added by a later revision, about a different subject entirely.\n\n"
WORD = re.compile(r"[A-Za-z]{5,}")
QUOTES = str.maketrans({"'": "\u2019", '"': "\u201d"})

Edit = tuple[str, tuple[int, int] | None]


def paragraph(text: str, start: int, end: int) -> tuple[int, int]:
    before = text.rfind("\n\n", 0, start)
    after = text.find("\n\n", end)
    return (0 if before < 0 else before + 2), (len(text) if after < 0 else after)


def edits(text: str, start: int, end: int) -> dict[str, Edit]:
    found: dict[str, Edit] = {}
    p0, p1 = paragraph(text, start, end)
    found["insert"] = (text[:p0] + INSERTED + text[p0:], (start + len(INSERTED), end + len(INSERTED)))
    word = WORD.search(text, start, end)
    if word:
        at = word.start() + 2
        found["typo"] = (text[:at] + text[at] + text[at:], (start, end + 1))
    space = text.find(" ", start, end)
    if space >= 0:
        found["reflow"] = (text[:space] + "\n" + text[space + 1 :], (start, end))
    curly = text.translate(QUOTES)
    if curly != text:
        found["quotes"] = (curly, (start, end))
    rest = (text[:p0] + text[p1 + 2 :]).rstrip("\n")
    if p0 > 0 and p1 < len(text) and rest:
        moved = rest + "\n\n" + text[p0:p1] + "\n"
        at = len(rest) + 2 + start - p0
        found["move"] = (moved, (at, at + end - start))
    found["delete"] = (text[:p0] + text[p1 + 2 :] if p1 < len(text) else text[:p0], None)
    return found


def landed(result: Mapping[str, Any]) -> tuple[int, int] | None:
    return None if result["kind"] == "stale" else (int(result["start"]), int(result["end"]))


def case_rows(client: Lumen, texts: dict[str, str], case: Mapping[str, Any]) -> list[dict[str, Any]]:
    rows = []
    for g, span in enumerate(case.get("gold_spans") or []):
        doc = span["document_id"]
        if doc not in texts:
            texts[doc] = client.get(f"/v1/documents/{doc}")["text"]
        text = texts[doc]
        if span["end"] <= span["start"] or span["end"] > len(text):
            continue
        for edit, (new, expected) in edits(text, span["start"], span["end"]).items():
            for method in METHODS:
                body = {"old": text, "new": new, "spans": [[span["start"], span["end"]]], "method": method}
                result = client.post("/v1/remap", body)["spans"][0]
                got = landed(result)
                rows.append(
                    {
                        "case_id": case["id"],
                        "span": g,
                        "edit": edit,
                        "method": method,
                        "kind": result["kind"],
                        "survived": got is not None,
                        "correct": got == (tuple(expected) if expected else None),
                    }
                )
    return rows


def probe(
    client: Lumen,
    collection: str,
    set_name: str,
    cases: list[dict[str, Any]],
    out: Path,
    progress: Callable[[int, int], None] = lambda done, total: None,
) -> list[dict[str, Any]]:
    texts: dict[str, str] = {}
    rows: list[dict[str, Any]] = []
    for i, case in enumerate(cases):
        rows += case_rows(client, texts, case)
        progress(i + 1, len(cases))
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")
    return rows


def share(rows: Sequence[Mapping[str, Any]], key: str) -> str:
    return f"{sum(bool(r[key]) for r in rows) / len(rows):.1%}" if rows else "—"


def table(groups: Mapping[str, list[dict[str, Any]]]) -> str:
    lines = [
        "| Set | Edit | Spans | " + " | ".join(f"{m} correct | {m} survived" for m in METHODS) + " |",
        "| --- | --- | --- | " + " | ".join("--- | ---" for _ in METHODS) + " |",
    ]
    for name, rows in groups.items():
        for edit in EDITS:
            mine = [r for r in rows if r["edit"] == edit]
            if not mine:
                continue
            cells = []
            for m in METHODS:
                picked = [r for r in mine if r["method"] == m]
                cells.append(f"{share(picked, 'correct')} | {share(picked, 'survived')}")
            lines.append(f"| {name} | {edit} | {len(mine) // len(METHODS)} | " + " | ".join(cells) + " |")
    return "\n".join(lines)

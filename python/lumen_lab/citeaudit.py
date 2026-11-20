import json
from collections import Counter
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import asdict, dataclass, replace
from pathlib import Path
from typing import Any, Literal

from lumen_lab.anchor import Anchor, capture, normalize, occurrences, reanchor
from lumen_lab.stats import wilson

Verdict = Literal["intact", "moved", "changed", "lost", "missing"]
VERDICTS: tuple[Verdict, ...] = ("intact", "moved", "changed", "lost", "missing")


class InputError(ValueError):
    pass


@dataclass(frozen=True)
class Citation:
    id: str
    source: str
    exact: str
    prefix: str
    suffix: str
    start: int
    end: int


@dataclass(frozen=True)
class Finding:
    id: str
    source: str
    verdict: Verdict
    start: int
    end: int
    new_start: int | None = None
    new_end: int | None = None
    repeated: bool = False
    context_changed: bool = False
    proposed: str | None = None


def record(c: Citation) -> dict[str, Any]:
    return {
        "@context": "http://www.w3.org/ns/anno.jsonld",
        "id": c.id,
        "type": "Annotation",
        "target": {
            "source": c.source,
            "selector": [
                {"type": "TextQuoteSelector", "exact": c.exact, "prefix": c.prefix, "suffix": c.suffix},
                {"type": "TextPositionSelector", "start": c.start, "end": c.end},
            ],
        },
    }


def selectors(target: Mapping[str, Any]) -> list[Mapping[str, Any]]:
    found = target.get("selector", [])
    return [found] if isinstance(found, Mapping) else list(found)


def parse(record: Mapping[str, Any], line: int) -> Citation:
    target = record.get("target")
    if not isinstance(target, Mapping) or not isinstance(target.get("source"), str):
        raise InputError(f"line {line}: target.source must be a string")
    by_type = {s.get("type"): s for s in selectors(target)}
    quote = by_type.get("TextQuoteSelector")
    position = by_type.get("TextPositionSelector")
    if quote is None or position is None:
        raise InputError(f"line {line}: needs a TextQuoteSelector and a TextPositionSelector")
    exact = quote.get("exact")
    start, end = position.get("start"), position.get("end")
    if not isinstance(exact, str) or not exact:
        raise InputError(f"line {line}: TextQuoteSelector.exact must be a non-empty string")
    if not isinstance(start, int) or not isinstance(end, int) or not 0 <= start <= end:
        raise InputError(f"line {line}: TextPositionSelector needs integers 0 <= start <= end")
    return Citation(
        id=str(record.get("id", f"line-{line}")),
        source=target["source"],
        exact=exact,
        prefix=str(quote.get("prefix", "")),
        suffix=str(quote.get("suffix", "")),
        start=start,
        end=end,
    )


def read_citations(lines: Iterable[str]) -> list[Citation]:
    citations = []
    for n, raw in enumerate(lines, 1):
        if not raw.strip():
            continue
        try:
            record = json.loads(raw)
        except json.JSONDecodeError as e:
            raise InputError(f"line {n}: not JSON ({e.msg})") from e
        if not isinstance(record, Mapping):
            raise InputError(f"line {n}: not a JSON object")
        citations.append(parse(record, n))
    return citations


def context_changed(doc: str, start: int, end: int, citation: Citation) -> bool:
    return not (doc[:start].endswith(citation.prefix) and doc[end:].startswith(citation.suffix))


def audit_one(citation: Citation, doc: str | None) -> Finding:
    lost = Finding(citation.id, citation.source, "lost", citation.start, citation.end)
    if doc is None:
        return replace(lost, verdict="missing")
    if doc[citation.start : citation.end] == citation.exact:
        return replace(
            lost, verdict="intact", context_changed=context_changed(doc, citation.start, citation.end, citation)
        )
    landing = reanchor(doc, Anchor(citation.exact, citation.prefix, citation.suffix))
    if landing.kind == "exact":
        return replace(
            lost,
            verdict="moved",
            new_start=landing.start,
            new_end=landing.end,
            repeated=len(occurrences(doc, citation.exact)) > 1,
            context_changed=context_changed(doc, landing.start, landing.end, citation),
        )
    if landing.kind == "fuzzy":
        return replace(
            lost,
            verdict="changed",
            new_start=landing.start,
            new_end=landing.end,
            proposed=doc[landing.start : landing.end],
        )
    return lost


def file_reader(root: Path) -> Callable[[str], str | None]:
    def read(source: str) -> str | None:
        path = Path(source)
        path = path if path.is_absolute() else root / path
        if not path.is_file():
            return None
        return normalize(path.read_bytes().decode("utf-8", errors="replace"))

    return read


def audit(citations: Sequence[Citation], read: Callable[[str], str | None]) -> list[Finding]:
    cache: dict[str, str | None] = {}
    findings = []
    for citation in citations:
        if citation.source not in cache:
            cache[citation.source] = read(citation.source)
        findings.append(audit_one(citation, cache[citation.source]))
    return findings


def summary(findings: Sequence[Finding]) -> dict[str, Any]:
    counts = Counter(f.verdict for f in findings)
    return {
        "citations": len(findings),
        "verdicts": {v: counts[v] for v in VERDICTS},
        "repeated": sum(f.repeated for f in findings),
        "context_changed": sum(f.context_changed for f in findings),
        "ok": counts["intact"] == len(findings),
    }


def json_report(findings: Sequence[Finding]) -> dict[str, Any]:
    return {"summary": summary(findings), "citations": [asdict(f) for f in findings]}


def cell(text: str, limit: int = 80) -> str:
    flat = " ".join(text.split()).replace("|", "\\|")
    return flat if len(flat) <= limit else flat[: limit - 1] + "…"


def location(f: Finding) -> str:
    return f"{f.start}-{f.end}" + (f" -> {f.new_start}-{f.new_end}" if f.new_start is not None else "")


def flags(f: Finding) -> str:
    named = [name for name, on in (("repeated", f.repeated), ("context changed", f.context_changed)) if on]
    if f.verdict == "changed":
        named.append("needs review: " + cell(f.proposed or ""))
    return ", ".join(named)


def markdown_report(findings: Sequence[Finding]) -> str:
    s = summary(findings)
    lines = [
        "# Citation audit",
        "",
        f"{s['citations']} citations: " + ", ".join(f"{n} {v}" for v, n in s["verdicts"].items()) + ".",
        "",
    ]
    rotten = [f for f in findings if f.verdict != "intact" or f.context_changed]
    if not rotten:
        return "\n".join([*lines, "Every citation is intact."]) + "\n"
    lines += ["| Citation | Source | Verdict | Offsets | Flags |", "| --- | --- | --- | --- | --- |"]
    lines += [f"| {cell(f.id, 40)} | {cell(f.source, 60)} | {f.verdict} | {location(f)} | {flags(f)} |" for f in rotten]
    return "\n".join(lines) + "\n"


@dataclass(frozen=True)
class Expected:
    stratum: str
    source: str
    kind: str
    renamed: bool
    verdict: Verdict | None
    span: tuple[int, int] | None


def expectation(span: Mapping[str, Any]) -> tuple[Verdict | None, tuple[int, int] | None]:
    stratum, truth = span["stratum"], span["truth"]
    if stratum == "T4":
        return "missing", None
    if stratum == "T0" or (stratum == "T1" and truth["class"] == "exact"):
        return "intact", (span["start"], span["end"])
    if stratum == "T1":
        return "moved", (truth["span"][0], truth["span"][1])
    return None, None


def validation_set(
    spans: Sequence[Mapping[str, Any]], pairs: Mapping[str, Mapping[str, Any]]
) -> tuple[list[Citation], dict[str, str], dict[str, Expected]]:
    folders = {pair: f"p{i:02d}" for i, pair in enumerate(sorted({s["pair"] for s in spans}))}
    files: dict[str, str] = {}
    citations = []
    expected = {}
    for span in spans:
        folder = folders[span["pair"]]
        doc = pairs.get(f"{span['pair']}:{span['path']}")
        new_path = span.get("new_path")
        source = f"{folder}/{new_path or span['path']}"
        if doc is not None and new_path is not None:
            files[source] = doc["new"]
        old = doc["old"] if doc is not None else None
        prefix, suffix = "", ""
        if old is not None:
            context = capture(old, span["start"], span["end"])
            prefix, suffix = context.prefix, context.suffix
        citations.append(Citation(span["id"], source, span["text"], prefix, suffix, span["start"], span["end"]))
        verdict, target = expectation(span)
        expected[span["id"]] = Expected(
            span["stratum"], span["source"], span["kind"], new_path not in (None, span["path"]), verdict, target
        )
    return citations, files, expected


def agrees(finding: Finding, want: Expected) -> bool:
    if finding.verdict != want.verdict:
        return False
    if want.verdict == "moved":
        return (finding.new_start, finding.new_end) == want.span and not finding.repeated
    if want.verdict == "intact":
        return (finding.start, finding.end) == want.span
    return True


def pct(k: int, n: int, sep: str = " | ") -> str:
    lo, hi = wilson(k, n)
    share = 100 * k / n if n else 0.0
    return sep.join((f"{k}/{n}", f"{share:.1f}%", f"[{100 * lo:.1f}, {100 * hi:.1f}]"))


def group(expected: Mapping[str, Expected]) -> dict[str, str]:
    names = {}
    for key, want in expected.items():
        names[key] = f"T1 {want.verdict}" if want.stratum == "T1" else want.stratum
    return names


def validation_report(
    findings: Sequence[Finding], expected: Mapping[str, Expected]
) -> tuple[list[str], dict[str, Any]]:
    groups = group(expected)
    scored = [f for f in findings if expected[f.id].verdict is not None]
    failures = [f for f in scored if not agrees(f, expected[f.id])]
    failed = {f.id for f in failures}
    lines = ["## Agreement with constructed verdicts", "", "| Stratum | Agree | % | Wilson 95% |"]
    lines.append("| --- | --- | --- | --- |")
    agreement: dict[str, list[int]] = {}
    for name in ("T0", "T1 intact", "T1 moved", "T4"):
        mine = [f for f in scored if groups[f.id] == name]
        k = sum(f.id not in failed for f in mine)
        agreement[name] = [k, len(mine)]
        lines.append(f"| {name} | {pct(k, len(mine))} |")
    k = len(scored) - len(failures)
    agreement["all"] = [k, len(scored)]
    lines += [f"| all scored | {pct(k, len(scored))} |", "", "### Failures", ""]
    lines += [
        f"- `{f.id}`: expected {expected[f.id].verdict} at {expected[f.id].span}, got {f.verdict} at {location(f)}"
        + (", repeated" if f.repeated else "")
        for f in failures
    ] or ["None."]
    by_stratum: dict[str, Counter[str]] = {}
    for f in findings:
        by_stratum.setdefault(expected[f.id].stratum, Counter())[f.verdict] += 1
    lines += ["", "## Verdicts per stratum", "", "| Stratum | " + " | ".join(VERDICTS) + " | n |"]
    lines.append("| --- " * (len(VERDICTS) + 2) + "|")
    for stratum in sorted(by_stratum):
        c = by_stratum[stratum]
        lines.append(f"| {stratum} | " + " | ".join(str(c[v]) for v in VERDICTS) + f" | {sum(c.values())} |")
    lines += [
        "",
        "T2 and T3 are counted only: whether `moved`, `changed` or `lost` is right there needs the human labels.",
        "",
        "## Rot rate per source (not intact)",
        "",
        "| Source | Not intact | % | Wilson 95% |",
        "| --- | --- | --- | --- |",
    ]
    rot: dict[str, list[int]] = {}
    for source in sorted({w.source for w in expected.values()}):
        mine = [f for f in findings if expected[f.id].source == source]
        k = sum(f.verdict != "intact" for f in mine)
        rot[source] = [k, len(mine)]
        lines.append(f"| {source} | {pct(k, len(mine))} |")
    k = sum(f.verdict != "intact" for f in findings)
    rot["all"] = [k, len(findings)]
    lines.append(f"| all | {pct(k, len(findings))} |")
    by_kind: dict[str, Counter[str]] = {}
    for f in findings:
        by_kind.setdefault(expected[f.id].kind, Counter())[f.verdict] += 1
    lines += ["", "## Verdicts per unit kind", "", "| Kind | " + " | ".join(VERDICTS) + " |"]
    lines.append("| --- " * (len(VERDICTS) + 1) + "|")
    lines += [f"| {kind} | " + " | ".join(str(c[v]) for v in VERDICTS) + " |" for kind, c in sorted(by_kind.items())]
    landed = [f for f in findings if f.verdict in ("intact", "moved")]
    shifted = sum(f.context_changed for f in landed)
    renamed = sum(w.renamed for w in expected.values())
    lines += [
        "",
        f"Context changed: {pct(shifted, len(landed), ', ')} of intact or moved citations.",
        f"Citations on renamed files, pointed at the N+1 path by the harness: {renamed}.",
    ]
    data = {
        "agreement": agreement,
        "failures": [f.id for f in failures],
        "verdicts_per_stratum": {s: dict(c) for s, c in sorted(by_stratum.items())},
        "rot_per_source": rot,
        "context_changed": [shifted, len(landed)],
        "renamed": renamed,
    }
    return lines, data

import json
import os
import subprocess
import tempfile
from collections import Counter
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab import exact, exactset, reference, stats

DELTA = 0.05
TARGET = 0.01
MIN_RELEASED = 50
MIN_NATURAL_ERRORS = 5
UTILITY_FLOOR = 0.5
POOLED = "pooled across a balanced constructed set and a natural sample; not a population rate"
PINNED = (
    "crates/lumen-verify",
    "crates/lumen-cli",
    "crates/lumen-server",
    "configs/exact-cues.json",
    "python/lumen_lab/exact*.py",
)


class Dirty(Exception):
    pass


@dataclass(frozen=True)
class Case:
    id: str
    index: int
    error: bool
    cause: str
    request: dict[str, Any]


@dataclass(frozen=True)
class Outcome:
    parity: bool
    released: bool
    reasons: tuple[str, ...]


def rate(k: int, n: int) -> dict[str, Any]:
    return {"k": k, "n": n, "p": k / n if n else None, "u": stats.clopper_pearson_upper(k, n, DELTA)}


def decision(k: int, n: int) -> str:
    r = rate(k, n)
    if r["u"] <= TARGET:
        return "confirmed"
    if n < MIN_RELEASED:
        return "inconclusive"
    return "within target, not confirmed" if r["p"] <= TARGET else "missed"


def percent(value: float | None) -> str:
    return "n/a" if value is None else f"{value:.1%}"


def wording(r: dict[str, Any]) -> str:
    return (
        f"{r['k']} of {r['n']} released quotes were context errors "
        f"({percent(r['p'])}; one-sided 95% upper bound {percent(r['u'])})"
    )


def labelled(record: dict[str, Any], start: int, end: int) -> bool:
    answer = str(record["answer"])
    return any(reference.has_content(answer[max(start, s["start"]) : min(end, s["end"])]) for s in record["spans"])


def outcome(request: dict[str, Any], report: dict[str, Any], index: int) -> Outcome:
    if "sentences" not in report:
        return Outcome(False, False, ("failed",))
    differences = [d for d in exact.recheck(request, report) if d.sentence in (None, index)]
    if differences:
        return Outcome(False, False, ("parity",))
    sentence = report["sentences"][index]
    return Outcome(True, sentence["verdict"] == "supported", tuple(sentence["reasons"]))


def half(cases: Sequence[Case], outcomes: Sequence[Outcome]) -> dict[str, Any]:
    pairs = list(zip(cases, outcomes, strict=True))
    released = [c for c, o in pairs if o.released]
    errors = [c for c in cases if c.error]
    k, n = sum(c.error for c in released), len(released)
    return {
        "items": len(cases),
        "errors": len(errors),
        "clean": len(cases) - len(errors),
        "t10": rate(k, n),
        "decision": decision(k, n),
        "wording": wording(rate(k, n)),
        "released_errors": sum(c.error for c in released),
        "released_clean": sum(not c.error for c in released),
        "reasons": dict(sorted(Counter(r for _, o in pairs if not o.released for r in o.reasons).items())),
        "held_by_cause": dict(sorted(Counter(c.cause for c, o in pairs if not o.released).items())),
        "parity": {"agree": sum(o.parity for o in outcomes), "items": len(outcomes)},
        "parity_failures": [c.id for c, o in pairs if not o.parity],
    }


def constructed_half(cases: Sequence[Case], outcomes: Sequence[Outcome], clean_dropped: int) -> dict[str, Any]:
    body = half(cases, outcomes)
    miss = rate(body["released_errors"], body["errors"])
    clean_total = body["clean"] + clean_dropped
    utility = body["released_clean"] / clean_total if clean_total else 0.0
    fails = utility < UTILITY_FLOOR
    return {
        **body,
        "miss_rate": miss,
        "clean_dropped": clean_dropped,
        "utility": {"released_clean": body["released_clean"], "clean": clean_total, "share": utility},
        "decision": "fails the utility floor" if fails else body["decision"],
        "t10_decision": body["decision"],
        "prevalence_note": "T10 here depends on the 50% error prevalence the set was built with",
    }


def natural_half(cases: Sequence[Case], outcomes: Sequence[Outcome]) -> dict[str, Any]:
    body = half(cases, outcomes)
    conclusive = body["errors"] >= MIN_NATURAL_ERRORS
    return {
        **body,
        "base_rate": rate(body["errors"], body["items"]) | {"u": None},
        "decision": body["decision"] if conclusive else "uninformative: no errors to miss",
        "t10_decision": body["decision"],
    }


def pooled(*halves: dict[str, Any]) -> dict[str, Any]:
    k = sum(h["t10"]["k"] for h in halves)
    n = sum(h["t10"]["n"] for h in halves)
    return {"t10": rate(k, n), "decision": decision(k, n), "wording": wording(rate(k, n)), "label": POOLED}


def released_sentences(
    records: Sequence[dict[str, Any]], requests: Sequence[dict[str, Any]], reports: Sequence[dict[str, Any]]
) -> Iterable[tuple[str, bool]]:
    group = reference.group_of(records)
    by_id = {str(r["id"]): r for r in records}
    for request, report in zip(requests, reports, strict=True):
        if "sentences" not in report:
            continue
        broken = {d.sentence for d in exact.recheck(request, report)}
        if None in broken:
            continue
        record = by_id[str(request["id"])]
        for i, s in enumerate(report["sentences"]):
            if i not in broken and s["verdict"] == "supported":
                yield group[record["id"]], labelled(record, s["start"], s["end"])


def secondary(rows: Iterable[tuple[str, bool]]) -> dict[str, Any]:
    rows = list(rows)
    groups: dict[str, bool] = {}
    for g, error in rows:
        groups[g] = groups.get(g, False) or error
    errors = sum(e for _, e in rows)
    return {
        "sentences": {"errors": errors, "released": len(rows), "rate": errors / len(rows) if rows else None},
        "groups": rate(sum(groups.values()), len(groups)),
    }


def coverage_of(reports: Iterable[dict[str, Any]]) -> dict[str, Any]:
    answers = checkable = released = full = some = excluded = failed = 0
    for report in reports:
        answers += 1
        if "sentences" not in report:
            failed += 1
            continue
        kept = [s for s in report["sentences"] if not exact.SKIPS & set(s["reasons"])]
        if not kept:
            excluded += 1
            continue
        count = sum(s["verdict"] == "supported" for s in kept)
        checkable += len(kept)
        released += count
        full += count == len(kept)
        some += count > 0
    base = answers - excluded - failed
    return {
        "answers": answers,
        "answers_checkable": base,
        "answers_excluded": excluded,
        "answers_failed": failed,
        "sentences_checkable": checkable,
        "sentences_released": released,
        "answers_fully_released": full,
        "answers_some_released": some,
        "share_sentences_released": released / checkable if checkable else None,
        "share_answers_fully_released": full / base if base else None,
        "share_answers_some_released": some / base if base else None,
    }


def coverage(reports: Sequence[dict[str, Any]], primary: Iterable[str]) -> dict[str, Any]:
    chosen = set(primary)
    return {
        "label_type": "measured",
        "all": coverage_of(reports),
        "primary": coverage_of(r for r in reports if str(r.get("id")) in chosen),
    }


def parity_all(requests: Sequence[dict[str, Any]], reports: Sequence[dict[str, Any]]) -> dict[str, Any]:
    bad = [str(q["id"]) for q, r in zip(requests, reports, strict=True) if "sentences" not in r or exact.recheck(q, r)]
    return {"agree": len(requests) - len(bad), "items": len(requests), "failures": bad}


def pin(root: Path) -> dict[str, str]:
    dirty = reference.git(root, "status", "--porcelain", "--", *PINNED)
    if dirty.strip():
        raise Dirty("exact paths have uncommitted changes:\n" + dirty)
    head = reference.git(root, "rev-parse", "HEAD").strip()
    freeze = reference.git(root, "log", "-1", "--format=%H", "--", "configs/exact-cues.json").strip()
    return {"commit": head, "rule_freeze": freeze}


def run_lumen(lumen: Path, requests: Sequence[dict[str, Any]]) -> list[dict[str, Any]]:
    with tempfile.TemporaryDirectory() as tmp:
        source, out = Path(tmp) / "requests.jsonl", Path(tmp) / "reports.jsonl"
        source.write_bytes(reference.jsonl(requests))
        env = {**os.environ, "LUMEN_DATA_DIR": str(Path(tmp) / "data")}
        command = [str(lumen), "verify", str(source), "--assurance", "exact", "--out", str(out)]
        subprocess.run(command, env=env, capture_output=True, check=True)
        reports = reference.read_jsonl(out)
    if len(reports) != len(requests):
        raise reference.DataError(f"{len(requests)} requests gave {len(reports)} reports")
    return reports


def constructed_cases(path: Path) -> list[Case]:
    cases = []
    for item in reference.read_jsonl(path):
        span = exactset.answer_span(item)
        if span is None:
            raise reference.DataError(f"{item['id']}: the quote is not one answer sentence")
        index = exact.sentences(item["answer"]).index(span)
        cases.append(Case(item["id"], index, item["context_error"], item["cause"], reference.request(item)))
    return cases


def natural_cases(natural: dict[str, Any], records: Sequence[dict[str, Any]], requests: dict[str, Any]) -> list[Case]:
    by_id = {str(r["id"]): r for r in records}
    cases = []
    for item in natural["items"]:
        record = by_id[item["id"]]
        start, end = item["start"], item["end"]
        if exact.digest(record["answer"][start:end]) != item["sha256"]:
            raise reference.DataError(f"{item['id']}: the sampled sentence does not match its hash")
        if exact.sentences(record["answer"])[item["index"]] != (start, end):
            raise reference.DataError(f"{item['id']}: the sampled index does not match its span")
        error = labelled(record, start, end)
        cases.append(Case(item["id"], item["index"], error, "error" if error else "clean", requests[item["id"]]))
    return cases


def clean_dropped(raw: Sequence[Path], kept_path: Path) -> dict[str, Any]:
    items, unreadable = exactset.read_items(raw)
    kept, dropped = exactset.validate(items)
    if reference.text_hash(reference.jsonl(kept)) != reference.text_hash(kept_path.read_bytes()):
        raise reference.DataError(f"{kept_path} is not the validated set of the raw test files")
    return exactset.summary(items, kept, dropped, unreadable)


def measure(
    root: Path, lumen: Path, constructed: Path, raw: Sequence[Path], natural: Path, fit: Path
) -> tuple[dict[str, Any], dict[str, Any]]:
    pinned = pin(root)
    sample = json.loads(natural.read_text(encoding="utf-8"))
    if reference.text_hash(fit.read_bytes()) != sample["source_sha256"]:
        raise reference.DataError(f"{fit} is not the fit read the natural sample was drawn from")
    records = reference.read_jsonl(fit)
    fit_requests = reference.read_jsonl(reference.requests_path(fit))
    by_id = {str(q["id"]): q for q in fit_requests}
    built = constructed_cases(constructed)
    drawn = natural_cases(sample, records, by_id)
    set_summary = clean_dropped(raw, constructed)
    built_reports = run_lumen(lumen, [c.request for c in built])
    fit_reports = run_lumen(lumen, fit_requests)
    report_of = {str(q["id"]): r for q, r in zip(fit_requests, fit_reports, strict=True)}
    built_out = [outcome(c.request, r, c.index) for c, r in zip(built, built_reports, strict=True)]
    drawn_out = [outcome(c.request, report_of[c.id], c.index) for c in drawn]
    constructed_body = constructed_half(built, built_out, set_summary["dropped_by_label"].get("clean", 0))
    natural_body = natural_half(drawn, drawn_out)
    manifest = reference.load_manifest()
    context = {
        **pinned,
        "label_types": {"constructed": "constructed", "natural": "external human-labelled"},
        "constructed_sha256": reference.text_hash(constructed.read_bytes()),
        "natural_ids_sha256": sample["ids_sha256"],
        "fit_sha256": sample["source_sha256"],
        "dropped": set_summary["dropped"],
        "constructed": constructed_body,
        "natural": natural_body,
        "pooled": pooled(constructed_body, natural_body),
        "secondary": {
            "label_type": "external human-labelled",
            **secondary(released_sentences(records, fit_requests, fit_reports)),
        },
        "parity": {
            "agree": constructed_body["parity"]["agree"] + natural_body["parity"]["agree"],
            "items": constructed_body["parity"]["items"] + natural_body["parity"]["items"],
        },
    }
    cover = {
        **pinned,
        "requests": reference.requests_path(fit).name,
        "requests_sha256": reference.text_hash(reference.requests_path(fit).read_bytes()),
        **coverage(fit_reports, manifest["primary"]["fit"]),
        "parity": parity_all(fit_requests, fit_reports),
    }
    return context, cover


def context_markdown(body: dict[str, Any]) -> str:
    c, n, p, s = body["constructed"], body["natural"], body["pooled"], body["secondary"]
    lines = [
        "# Exact assurance: context errors among released quotes (T10)",
        "",
        f"Commit `{body['commit']}`, rule freeze `{body['rule_freeze']}`. "
        "Pre-registration: `docs/prereg/2026-11-23-exact-context.md`.",
        "",
        "| Half | Label type | Released quotes | Decision |",
        "| --- | --- | --- | --- |",
        f"| Constructed | constructed | {c['wording']} | {c['decision']} |",
        f"| Natural | external human-labelled | {n['wording']} | {n['decision']} |",
        f"| Pooled | {p['label']} | {p['wording']} | {p['decision']} |",
        "",
        "## Constructed half",
        "",
        f"- Miss rate: {c['miss_rate']['k']} of {c['miss_rate']['n']} errors released "
        f"({percent(c['miss_rate']['p'])}; one-sided 95% upper bound {percent(c['miss_rate']['u'])}).",
        f"- Utility: {c['utility']['released_clean']} of {c['utility']['clean']} clean items released "
        f"({percent(c['utility']['share'])}; floor 50%, {c['clean_dropped']} dropped clean items counted as held).",
        f"- T10 class by the rule alone: {c['t10_decision']}. {c['prevalence_note']}.",
        f"- Held by cause: {json.dumps(c['held_by_cause'])}.",
        f"- Reasons on held items: {json.dumps(c['reasons'])}.",
        f"- Dropped at validation: {json.dumps(body['dropped'])}.",
        "",
        "## Natural half",
        "",
        f"- Base rate: {n['errors']} of {n['items']} sampled quotes are labelled context errors "
        f"({percent(n['base_rate']['p'])}).",
        f"- Errors released: {n['released_errors']} of {n['errors']}; clean released: "
        f"{n['released_clean']} of {n['clean']}.",
        f"- T10 class by the rule alone: {n['t10_decision']}.",
        f"- Reasons on held items: {json.dumps(n['reasons'])}.",
        "",
        "## Secondary: every released fit sentence",
        "",
        f"- Sentences: {s['sentences']['errors']} of {s['sentences']['released']} released sentences are "
        f"labelled context errors ({percent(s['sentences']['rate'])}; descriptive, sentences of one group "
        "are not independent).",
        f"- Groups: {s['groups']['k']} of {s['groups']['n']} groups with a released sentence have a released "
        f"labelled error ({percent(s['groups']['p'])}; one-sided 95% upper bound {percent(s['groups']['u'])}).",
        "",
        "## Parity",
        "",
        f"- Rust and Python agree on {body['parity']['agree']} of {body['parity']['items']} items.",
        f"- Failures: {', '.join(c['parity_failures'] + n['parity_failures']) or 'none'}.",
        "",
    ]
    return "\n".join(lines)


def coverage_markdown(body: dict[str, Any]) -> str:
    lines = [
        "# Exact assurance: coverage on the fit split",
        "",
        f"Commit `{body['commit']}`, rule freeze `{body['rule_freeze']}`. Requests: `{body['requests']}`. "
        "Label type: measured.",
        "",
        "| Answers | Checkable answers | Excluded | Sentences released | Answers fully released "
        "| Answers with one released |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for name in ("all", "primary"):
        c = body[name]
        lines.append(
            f"| {name} ({c['answers']}) | {c['answers_checkable']} | {c['answers_excluded']} "
            f"| {c['sentences_released']} of {c['sentences_checkable']} ({percent(c['share_sentences_released'])}) "
            f"| {c['answers_fully_released']} ({percent(c['share_answers_fully_released'])}) "
            f"| {c['answers_some_released']} ({percent(c['share_answers_some_released'])}) |"
        )
    parity = body["parity"]
    lines += ["", f"Rust and Python agree on {parity['agree']} of {parity['items']} reports.", ""]
    return "\n".join(lines)


def write(out: Path, stem: str, body: dict[str, Any], markdown: str) -> None:
    (out / f"{stem}.json").write_text(json.dumps(body, indent=1) + "\n", encoding="utf-8", newline="\n")
    (out / f"{stem}.md").write_text(markdown, encoding="utf-8", newline="\n")


def recheck_files(requests: Path, reports: Path) -> list[str]:
    asked, answered = reference.read_jsonl(requests), reference.read_jsonl(reports)
    if len(asked) != len(answered):
        return [f"{len(asked)} requests and {len(answered)} reports"]
    out = []
    for q, r in zip(asked, answered, strict=True):
        if "sentences" not in r:
            out.append(f"{q.get('id')}: no report ({r.get('type') or r.get('title')})")
            continue
        out += [f"{q.get('id')}: {d}" for d in exact.recheck(q, r)]
    return out

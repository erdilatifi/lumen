import hashlib
import json
from collections.abc import Mapping, Sequence
from typing import Any

from lumen_lab import cascade, reference, stats

PRIMARY = reference.CERTIFIED
DESCRIPTIVE = reference.HIGH
VERDICTS_FORMAT = "lumen-verdicts/1"


def tally(answers: Sequence[dict[str, Any]], threshold: float) -> tuple[int, int]:
    released = errors = 0
    for a in answers:
        shown = [s for s in a["sentences"] if s["support"] >= threshold]
        if shown:
            released += 1
            errors += any(s["flagged"] for s in shown)
    return released, errors


def preset(name: str, alpha: float, delta: float, released: int, errors: int) -> dict[str, Any]:
    upper = stats.clopper_pearson_upper(errors, released, delta)
    rows = []
    for m_u in reference.M_U:
        target = alpha * (1 - m_u)
        certified = released > 0 and stats.binomial_cdf(errors, released, target) <= delta
        rows.append(
            {
                "m_u": m_u,
                "target": target,
                "certified": certified,
                "certifiable_alpha": min(1.0, upper / (1 - m_u)),
            }
        )
    return {"preset": name, "alpha": alpha, "delta": delta, "upper": upper, "sensitivity": rows}


def t9(items: Sequence[dict[str, Any]], threshold: float) -> dict[str, Any]:
    answers = cascade.ltt_answers(items)
    released, errors = tally(answers, threshold)
    primary = preset(*PRIMARY, released, errors)
    return {
        "threshold": threshold,
        "answers": len(answers),
        "released": released,
        "errors": errors,
        "primary": primary,
        "descriptive": preset(*DESCRIPTIVE, released, errors),
        "met": primary["sensitivity"][0]["certified"],
    }


def markdown(body: Mapping[str, Any]) -> str:
    lines = [
        "# T9: the reference run on the lock split",
        "",
        f"Read once at milestone `{reference.LOCK_MILESTONE}`. Labels: {body['label_type']}. "
        f"Threshold {body['threshold']:.2f}, frozen from the calibration fixed sequence before the read.",
        "",
        f"{body['answers']} primary answers, {body['released']} released, {body['errors']} with a released "
        "unsupported sentence.",
        "",
        "| Preset | alpha | delta | Upper bound | Assumed m_u | Target alpha(1 - m_u) | Certified | Certifiable |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for p in (body["primary"], body["descriptive"]):
        for r in p["sensitivity"]:
            lines.append(
                f"| {p['preset']} | {p['alpha']:g} | {p['delta']:g} | {p['upper']:.4f} | {r['m_u']:g} "
                f"| {r['target']:.4f} | {'yes' if r['certified'] else 'no'} | {r['certifiable_alpha']:.4f} |"
            )
    verdict = "met" if body["met"] else "missed (not certifiable)"
    lines += [
        "",
        f"T9 at `{PRIMARY[0]}` (assumed m_u = 0): {verdict}. The `{DESCRIPTIVE[0]}` rows are descriptive. "
        "m_u is assumed, not measured: RAGTruth has no controls. This is a mechanics demonstration, "
        "not a certificate for any deployment.",
        "",
    ]
    return "\n".join(lines)


def digest(report: Mapping[str, Any]) -> str:
    rows = [[s["verdict"], round(float(s["score"]), 3)] for s in report["sentences"]]
    return hashlib.sha256(json.dumps(rows, separators=(",", ":")).encode()).hexdigest()


def _escalation_sha(blocks: Sequence[Mapping[str, Any]]) -> str | None:
    found = {b["escalation"].get("backend_sha256") for b in blocks if b.get("escalation")} - {None}
    if len(found) > 1:
        raise reference.DataError(f"{len(found)} different escalation backends in one run")
    return found.pop() if found else None


def _configuration(verifier: Mapping[str, Any]) -> dict[str, Any]:
    block = dict(verifier)
    if block.get("escalation"):
        block["escalation"] = {k: v for k, v in block["escalation"].items() if k != "escalated"}
    return block


def binding(reports: Sequence[Mapping[str, Any]]) -> str:
    blocks = [_configuration(r["verifier"]) for r in reports]
    sha = _escalation_sha(blocks)
    for block in blocks:
        if block.get("escalation"):
            block["escalation"]["backend_sha256"] = sha
    infos = {json.dumps(b, sort_keys=True, separators=(",", ":")) for b in blocks}
    if len(infos) != 1:
        raise reference.DataError(f"{len(infos)} different verifier blocks in one run")
    return hashlib.sha256(infos.pop().encode()).hexdigest()


def freeze(splits: Mapping[str, tuple[str, Sequence[Mapping[str, Any]]]]) -> dict[str, Any]:
    return {
        "format": VERDICTS_FORMAT,
        "splits": {
            name: {
                "requests": requests,
                "verifier_sha256": binding(reports),
                "answers": {str(r["id"]): digest(r) for r in reports},
            }
            for name, (requests, reports) in splits.items()
        },
    }


def differences(frozen: Mapping[str, Any], split: str, reports: Sequence[Mapping[str, Any]]) -> list[str]:
    expected = frozen["splits"][split]
    found = {str(r["id"]): digest(r) for r in reports}
    problems = []
    if binding(reports) != expected["verifier_sha256"]:
        problems.append(f"{split}: the verifier block differs from the frozen run")
    missing = sorted(set(expected["answers"]) - set(found))
    extra = sorted(set(found) - set(expected["answers"]))
    changed = sorted(i for i in expected["answers"] if i in found and found[i] != expected["answers"][i])
    problems += [f"{split}: no report for {i}" for i in missing]
    problems += [f"{split}: {i} is not in the frozen run" for i in extra]
    problems += [f"{split}: verdicts changed for {i}" for i in changed]
    return problems

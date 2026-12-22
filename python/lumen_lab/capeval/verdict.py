import json
import math
from collections.abc import Iterable, Mapping, Sequence
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from lumen_lab.capeval import common, conformance, h2h_tiers, stats
from lumen_lab.paths import ROOT

EFFICACY = "benchmarks/capeval/efficacy.json"
JOBS = ("labels", "calibration", "drift", "memory", "rerank", "adapter", "redaction", "recipe")
ORDER = ("H-B", "H-C", "H-D", "H-E", "H-F", "H-G", "H-H", "H-I", "H-J")
REACHED = "Reached"
NOT_SHOWN = "Built, benefit not shown"
PARTLY = "Partly built"
NOT_BUILT = "Not built"
NOT_MEASURABLE = "Not measurable here"

CAPABILITIES: tuple[tuple[str, str, tuple[str, ...], tuple[str, ...], tuple[str, ...]], ...] = (
    ("Capture", "3.1", ("C1",), (), ()),
    ("Blind review", "4", ("C2",), (), ()),
    ("Label model", "5", ("C3",), (), ("H-B",)),
    ("Unbiased estimates", "5.4", ("C4",), (), ()),
    ("L1 calibration and cut", "6.1", ("C5",), ("H1", "H4", "H6"), ("H-C",)),
    ("Drift control", "6.1 (c)", ("C6",), ("H6",), ("H-D",)),
    ("Gates and rollback", "7", ("C7",), (), ()),
    ("L0 exact memory", "6.4", ("C8",), ("H7",), ("H-E",)),
    ("Near memory", "6.4", ("C9",), (), ()),
    ("Error routing", "6.5", ("C10",), ("H9",), ()),
    ("Probes", "6.6", ("C11",), (), ()),
    ("Consolidation", "6.7", ("C12",), (), ()),
    ("L2 re-ranker", "6.2", ("C13",), (), ("H-F",)),
    ("L3 adapters", "6.3", ("C14",), ("H2", "H3"), ("H-G", "H-J")),
    ("Poisoning defences", "8", ("C15",), ("H5",), ()),
    ("Privacy and no network", "9", ("C16", "C17"), (), ("H-H",)),
    ("Consent and sharing (local side)", "9, S8", ("C18",), (), ()),
    ("Recipe evolution", "9.4", ("C19",), ("H8",), ("H-I",)),
    ("Frozen sets untouched", "7", ("C20",), (), ()),
)
UNMEASURABLE = (
    ("Commons (S9)", "9.2", "not built in this repository and needs many deployments"),
    ("Federated adapters (F9)", "9.3", "not built in this repository and needs many deployments"),
)
UNMATCHED = (
    "Blind review with planted controls",
    "Automatic rollback to the previous artefact",
    "Per-claim consent, signed packages and withdrawal",
)
LIMITS = (
    "Every label-based comparison uses simulated reviewers, not real ones.",
    "The re-ranker comparison uses a planted retrieval signal and says nothing about real retrieval.",
    "The memory comparison uses a constructed repeat rate, not one from real traffic.",
    "No LLM-based system and no closed service was compared.",
)


def number(value: Any) -> str:
    if value is None:
        return "-"
    if isinstance(value, str):
        return value
    if math.isinf(value):
        return "never"
    return f"{value:.3f}" if abs(value) < 10 else f"{value:.1f}"


def load(directory: Path) -> dict[str, dict[str, Any]]:
    found: dict[str, dict[str, Any]] = {}
    for job in JOBS:
        path = directory / f"{job}.json"
        if path.is_file():
            for comparison in common.read_json(path)["comparisons"]:
                found[comparison["comparison"]] = comparison
    return found


def current(paths: Iterable[Path]) -> list[Path]:
    return sorted(p for p in paths if not p.stem.endswith("-first"))


def checks(directory: Path) -> tuple[dict[str, dict[str, Any]], bool | None]:
    found: dict[str, dict[str, Any]] = {}
    unchanged: bool | None = None
    for path in current(directory.glob("conformance*.json")):
        value = common.read_json(path)
        found.update(value["checks"])
        unchanged = value["guarded_hashes_unchanged"] and unchanged is not False
    return found, unchanged


def judge(comparisons: Mapping[str, Mapping[str, Any]]) -> dict[str, dict[str, Any]]:
    draws = {name: c["draws"] for name, c in comparisons.items() if c.get("draws")}
    levels = stats.holm_levels(draws)
    out: dict[str, dict[str, Any]] = {}
    for name in ORDER:
        c = comparisons.get(name)
        if c is None:
            out[name] = {"word": stats.NOT_RUN, "reason": "no result file", "best": None, "comparison": None}
            continue
        if c.get("not_measured"):
            out[name] = {"word": stats.NOT_RUN, "reason": c["not_measured"], "best": None, "comparison": c}
            continue
        best = next((r for r in c["rivals"] if r["name"] == c["best_rival"]), None)
        if best is None or name not in draws:
            reason = next((r.get("status") for r in c["rivals"]), None) or c["lumen"].get("status") or stats.NOT_RUN
            out[name] = {"word": stats.NOT_RUN, "reason": reason, "best": None, "comparison": c}
            continue
        word = stats.outcome(draws[name], c["primary"]["margin"], levels[name])
        word = stats.apply_safety(word, c["lumen"].get("safe", True), best.get("safe", True))
        low, high = stats.interval(draws[name], levels[name] or stats.FAMILY)
        out[name] = {"word": word, "best": best, "comparison": c, "interval": (low, high)}
        if c.get("no_signal"):
            out[name].update(word=stats.NO_SIGNAL, reason=c["no_signal"])
    return out


def claim(name: str, row: Mapping[str, Any]) -> str:
    word, c, best = row["word"], row["comparison"], row["best"]
    if best is None or word in (stats.INCONCLUSIVE, stats.NOT_RUN, stats.NO_SIGNAL):
        return "none"
    rival, lumen = best["name"], c["lumen"]
    every_rival_unsafe = all(not r.get("safe", True) for r in c["rivals"] if r.get("status") == "ok")
    if name == "H-B":
        return {
            stats.BEATS: "On simulated reviewers with adversaries, Lumen's trusted labels have lower error than the "
            "best Crowd-Kit model at the same number of labels.",
            stats.MATCHES: "Lumen's label model is as accurate as the best classical label model.",
            stats.TRAILS: f"Crowd-Kit's {rival} gives cleaner labels than Lumen's label model at equal yield.",
        }[word]
    if name == "H-C":
        if word != stats.TRAILS and lumen["safe"] and every_rival_unsafe:
            return (
                "Lumen is the only calibrator here that kept false-support risk under the cap; the rivals that "
                "gained accuracy did so by breaking it."
            )
        if word == stats.TRAILS and best.get("safe", True):
            return f"{rival} gains {number(abs(c['delta']))} BAcc under the same risk cap; Lumen's L1 does not."
    if name == "H-D" and word == stats.TRAILS and rival == "nannyml_cbpe":
        return "An unlabelled performance estimate finds this drift sooner than Lumen's labelled alarm."
    if name == "H-E":
        stale = [r["safety"]["stale"] for r in c["rivals"] if r.get("status") == "ok" and not r.get("safe", True)]
        if lumen["safe"] and stale and lumen["safety"]["stale"] == 0:
            return (
                f"A query-keyed semantic cache served stale verdicts after edits in {100 * max(stale):.1f}% of cases; "
                "Lumen served none."
            )
        if word == stats.TRAILS and best.get("safe", True) and rival == "gptcache_exact_claim_evidence":
            return (
                "A plain exact cache keyed by claim and evidence is more accurate on repeats than Lumen's gated memory."
            )
    if name == "H-G":
        labels = c["secondary"]["trusted_labels"]
        floors = "keeping" if lumen["safe"] else "breaking"
        return (
            f"After learning from {labels} simulated trusted labels, Lumen's checker {word} {rival} on dev BAcc "
            f"while {floors} every floor."
        )
    return f"Lumen {word} {rival} on {c['primary']['name']}."


def safety(value: Mapping[str, Any] | None) -> str:
    if value is None:
        return "-"
    return "passes" if value.get("safe", True) else "fails safety"


def comparison_rows(judged: Mapping[str, Mapping[str, Any]]) -> list[str]:
    out = [
        "| Comparison | Primary metric | Lumen | Best rival (chosen on selection data) | Δ (95% Holm interval) "
        "| Safety: Lumen / rival | Outcome | Claim allowed |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for name, row in judged.items():
        c, best = row["comparison"], row["best"]
        title = f"{name} {c['title']}" if c else name
        if best is None:
            out.append(f"| {title} | - | - | - | - | - | {row['reason']} | none |")
            continue
        low, high = row["interval"]
        rival = f"{best['name']}: {number(best['value'])}"
        delta = f"{number(c['delta'])} [{number(low)}, {number(high)}]"
        out.append(
            f"| {title} | {c['primary']['name']} | {number(c['lumen']['value'])} | {rival} | {delta} | "
            f"{safety(c['lumen'])} / {safety(best)} | {outcome_cell(row)} | {claim(name, row)} |"
        )
    return out


def outcome_cell(row: Mapping[str, Any]) -> str:
    return f"{row['word']}: {row['reason']}" if row["word"] == stats.NO_SIGNAL else str(row["word"])


def not_run_rows(judged: Mapping[str, Mapping[str, Any]]) -> list[str]:
    out = []
    for name, row in judged.items():
        c = row["comparison"]
        lumen = c["lumen"] if c else None
        if lumen is not None and str(lumen.get("status", "")).startswith("not run"):
            out.append(f"- {name} Lumen: {lumen['status']}: {lumen.get('detail', '')}")
        for rival in c["rivals"] if c else []:
            if rival.get("status") != "ok":
                out.append(f"- {name} {rival['name']}: {rival['status']}: {rival.get('detail', '')}")
    return out


def capability_word(statuses: Sequence[str], efficacy: Sequence[str]) -> str:
    if conformance.FAIL in statuses:
        return PARTLY
    if conformance.NOT_BUILT in statuses or conformance.PENDING in statuses:
        return NOT_BUILT
    if conformance.NOT_CHECKABLE in statuses or conformance.OVER_BUDGET in statuses:
        return NOT_MEASURABLE
    return REACHED if all(e == conformance.PASS for e in efficacy) else NOT_SHOWN


def capability_rows(
    found: Mapping[str, Mapping[str, Any]], efficacy: Mapping[str, Any], judged: Mapping[str, Mapping[str, Any]]
) -> tuple[list[str], list[str]]:
    out = [
        "| Capability | Design | Conformance | Efficacy | Verdict | Best rival and outcome | Evidence |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    words = []
    for title, design, wanted, hypotheses, comparisons in CAPABILITIES:
        statuses = [found.get(c, {}).get("status", conformance.NOT_CHECKABLE) for c in wanted]
        word = capability_word(statuses, [efficacy[h]["status"] for h in hypotheses])
        words.append(word)
        rivals = []
        for name in comparisons:
            row = judged[name]
            best = row["best"]
            rivals.append(f"{name} {best['name']}: {row['word']}" if best else f"{name}: {row['word']}")
        evidence = sorted({efficacy[h]["evidence"] for h in hypotheses} | {f"{common.RESULTS}/conformance.json"})
        out.append(
            f"| {title} | {design} | {', '.join(f'{c} {s}' for c, s in zip(wanted, statuses, strict=True))} | "
            f"{', '.join(f'{h} {efficacy[h]["status"]}' for h in hypotheses) or '-'} | {word} | "
            f"{'; '.join(rivals) or '-'} | {', '.join(evidence)} |"
        )
    for title, design, reason in UNMEASURABLE:
        out.append(f"| {title} | {design} | - | - | {NOT_MEASURABLE} | - | {reason} |")
    return out, words


def addenda() -> list[str]:
    return sorted(p.name for p in (ROOT / "docs" / "prereg").glob("*-capability-eval-addendum*.md"))


def findings(found: Mapping[str, Mapping[str, Any]]) -> list[str]:
    return [
        f"- {check}: {step['finding']}"
        for check, result in sorted(found.items())
        for step in result.get("steps", [])
        if step.get("finding")
    ]


def header(directory: Path, found: Mapping[str, Any], unchanged: bool | None) -> list[str]:
    files = current(directory.glob("*.json"))
    provenance = [v["provenance"] for v in (common.read_json(p) for p in files) if "provenance" in v]
    commits = sorted({p["commit"] for p in provenance}) or ["unknown"]
    runs = sorted({p["run_id"] for p in provenance}) or ["unknown"]
    ledger = directory / "reads.jsonl"
    lines_read = ledger.read_text(encoding="utf-8").splitlines() if ledger.is_file() else []
    reads = len(lines_read)
    beyond_dev = sum(json.loads(line).get("tier") != "dev" for line in lines_read if line)
    frozen = "not checked" if unchanged is None or not found else ("yes" if unchanged else "no")
    smoke = any(p.get("smoke") for p in provenance)
    lines = [f"Capability evaluation, {datetime.now(UTC).date().isoformat()}"]
    if smoke:
        lines.append("SMOKE RUN: tiny inputs, one seed. No number below may be quoted.")
    return [
        *lines,
        f"Commit: {', '.join(commits)}   Workflow run: {', '.join(runs)}   Prereg: {common.PREREG} "
        f"(+ addenda: {', '.join(addenda()) or 'none'})",
        "Hardware: GitHub ubuntu-latest, cgroup cap 5,800 MB and 4 CPUs",
        f"Data: dev only; reads ledger lines added: {reads} ({beyond_dev} outside the dev tier); "
        f"frozen-set hashes unchanged: {frozen}",
    ]


def headline(words: Sequence[str], efficacy: Mapping[str, Any], judged: Mapping[str, Mapping[str, Any]]) -> list[str]:
    built = sum(w in (REACHED, NOT_SHOWN) for w in words)
    statuses = [e["status"] for name, e in efficacy.items() if not name.startswith("HT")]
    outcomes = [row["word"] for row in judged.values()]
    return [
        f"Design built: {built} of {len(words)} capabilities pass every conformance check; "
        f"{words.count(PARTLY)} fail at least one; {words.count(NOT_BUILT)} not built.",
        f"Design benefit: {statuses.count('pass')} of {len(statuses)} efficacy hypotheses pass; "
        f"{statuses.count('fail')} fail; {statuses.count('not measured')} not measured.",
        f"Against the market: Lumen beats the best free rival on {outcomes.count(stats.BEATS)} of {len(outcomes)} "
        f"comparisons, matches on {outcomes.count(stats.MATCHES)}, trails on {outcomes.count(stats.TRAILS)}, "
        f"inconclusive on {outcomes.count(stats.INCONCLUSIVE)}, no signal on {outcomes.count(stats.NO_SIGNAL)}, "
        f"not run on {outcomes.count(stats.NOT_RUN)}.",
    ]


def beyond(judged: Mapping[str, Mapping[str, Any]]) -> list[str]:
    out = []
    for name, row in judged.items():
        c = row["comparison"]
        ran = [r for r in c["rivals"] if r.get("status") == "ok"] if c else []
        unsafe = bool(ran) and c["lumen"].get("safe", True) and all(not r.get("safe", True) for r in ran)
        if row["word"] == stats.BEATS:
            out.append(f"- {name} {c['title']}: beats {row['best']['name']}.")
        elif unsafe:
            out.append(f"- {name} {c['title']}: every rival that ran failed safety and Lumen passed.")
    return out + [f"- {title}: no shortlisted rival offers it (documented, not measured)." for title in UNMATCHED]


def reading(
    words: Sequence[str], found: Mapping[str, Mapping[str, Any]], judged: Mapping[str, Mapping[str, Any]]
) -> list[str]:
    failing = sorted(c for c, row in found.items() if row.get("status") == conformance.FAIL)
    by_word: dict[str, list[str]] = {}
    for name, row in judged.items():
        best = row["best"]
        by_word.setdefault(row["word"], []).append(f"{name} ({best['name']})" if best else name)
    out = [
        f"Capabilities: {words.count(REACHED)} of {len(words)} reached"
        + (f"; conformance fails on {', '.join(failing)}." if failing else ".")
    ]
    for word, lead in (
        (stats.BEATS, "Head-to-head, Lumen beats the best rival on"),
        (stats.TRAILS, "Head-to-head, Lumen trails on"),
        (stats.NO_SIGNAL, "These comparisons give no signal by construction, so they make no claim:"),
    ):
        if by_word.get(word):
            out.append(f"{lead} {', '.join(by_word[word])}.")
    rest = by_word.get(stats.NOT_RUN, []) + by_word.get(stats.INCONCLUSIVE, [])
    if rest:
        out.append(f"No outcome is claimed for {', '.join(rest)} (not run or inconclusive; see their rows).")
    return out


def render(directory: Path) -> str:
    efficacy = common.read_json(ROOT / EFFICACY)
    comparisons = load(directory)
    judged = judge(comparisons)
    found, unchanged = checks(directory)
    capabilities, words = capability_rows(found, efficacy, judged)
    trails = [
        f"- {name} {row['comparison']['title']}: trails {row['best']['name']}. Follow-up: close this gap on "
        f"{row['comparison']['primary']['name']}."
        for name, row in judged.items()
        if row["word"] == stats.TRAILS
    ]
    sections = [
        "\n".join(header(directory, found, unchanged)),
        "\n".join(headline(words, efficacy, judged)),
        "## Capabilities\n\n" + "\n".join(capabilities),
        "## Head-to-head\n\n" + "\n".join(comparison_rows(judged)),
        "## Not run\n\n" + ("\n".join(not_run_rows(judged)) or "None."),
        "## Where Lumen goes beyond the rivals\n\n" + "\n".join(beyond(judged)),
        "## Where Lumen trails\n\n" + ("\n".join(trails) or "No comparison."),
        "## Findings recorded\n\n" + ("\n".join(findings(found)) or "None."),
        "## What this cannot show\n\n" + "\n".join(f"- {line}" for line in LIMITS),
        "## Reading\n\n" + " ".join(reading(words, found, judged)),
    ]
    if (directory / h2h_tiers.RESULT).is_file():
        rows = h2h_tiers.table(common.read_json(directory / h2h_tiers.RESULT))
        sections.insert(4, "## Hardware tiers\n\n" + "\n".join(rows))
    return "\n\n".join(sections) + "\n"


def run(directory: Path) -> Path:
    target = directory / "VERDICT.md"
    directory.mkdir(parents=True, exist_ok=True)
    target.write_text(render(directory), encoding="utf-8", newline="\n")
    return target

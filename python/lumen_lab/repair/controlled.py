import argparse
import hashlib
import json
from collections import Counter
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab.repair import live, mutators, units
from lumen_lab.repair.arms import Launch, Question
from lumen_lab.repair.proxy import ReplayProxy
from lumen_lab.repair.records import CITED, StepFailed
from lumen_lab.repair.report import CUT
from lumen_lab.repair.stats import SEED
from lumen_lab.repair.store import outside_repository

PER_KIND = 100
ARM = "both"
HIDDEN = 0xE000
OUTCOMES = ("not_noticed", "repaired", "removed", "error")


@dataclass(frozen=True)
class Case:
    id: str
    kind: str
    question: str
    unit: str
    original: str
    damaged: str
    passages: tuple[tuple[str, str], ...]
    token_in_evidence: bool


def plain(text: str) -> str:
    return " ".join(CITED.sub("", text).split()).replace(" .", ".")


def _hidden(text: str) -> tuple[str, list[str]]:
    tags: list[str] = []

    def hide(found: Any) -> str:
        tags.append(found.group(0))
        return chr(HIDDEN + len(tags) - 1)

    return CITED.sub(hide, text), tags


def _shown(text: str, tags: Sequence[str]) -> str:
    for at, tag in enumerate(tags):
        text = text.replace(chr(HIDDEN + at), tag)
    return text


def _order(kind: str, unit: str) -> str:
    return hashlib.sha256(f"{SEED}:{kind}:{unit}".encode()).hexdigest()


def select(
    arms: dict[str, list[dict[str, Any]]],
    found: dict[str, units.Unit],
    scores: dict[str, float],
    per_kind: int = PER_KIND,
) -> list[Case]:
    base = [
        units.uid(record["question"], units.DROP, sentence["sentence"])
        for record in arms[units.DROP]
        for sentence in units.released(record)
    ]
    unscored = [key for key in base if key not in scores]
    if unscored:
        raise ValueError(f"{len(unscored)} released sentences have no judge score")
    base = [key for key in base if scores[key] > CUT]
    pool = list(dict.fromkeys(e for key in base for e in mutators.entities_of(plain(found[key].text))))
    out: list[Case] = []
    for kind in mutators.KINDS:
        made = 0
        for key in sorted(base, key=lambda k: _order(kind, k)):
            if made == per_kind:
                break
            unit = found[key]
            hidden, tags = _hidden(unit.text)
            changed = mutators.damage(hidden, kind, pool, int(_order(kind, key)[:8], 16))
            if changed is None:
                continue
            damaged = _shown(changed, tags)
            token = mutators.introduced(plain(unit.text), plain(damaged), kind)
            evidence = " ".join(text for _, text in unit.passages)
            in_evidence = kind != "negation" and mutators.occurs_in(token, evidence)
            out.append(Case(f"{kind}|{key}", kind, unit.question, key, unit.text, damaged, unit.passages, in_evidence))
            made += 1
    return out


def run(
    cases: Sequence[Case],
    questions: dict[str, Question],
    sources: dict[str, list[dict[str, Any]]],
    launch: Launch,
    proxy: ReplayProxy,
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    by_id = {case.id: case for case in cases}

    def check(key: str, row: live.Row) -> None:
        record = row[0]
        if record["sources"] != sources[by_id[key].question]:
            raise StepFailed("sources_differ")
        if len(record["sentences"]) != 1:
            raise StepFailed("sentence_split")

    items = [(case.id, questions[case.question], {"draft": case.damaged}) for case in cases]
    rows, errors = live.run_scripted(items, ARM, launch, proxy, check)
    outcomes, judged = [], []
    for case in cases:
        entry: dict[str, Any] = {"id": case.id, "kind": case.kind, "token_in_evidence": case.token_in_evidence}
        if case.id in errors:
            outcomes.append(entry | {"outcome": "error", "reason": errors[case.id]})
            continue
        record, texts = rows[case.id]
        fixed = units.repaired(record)
        if record["sentences"][0]["released"]:
            outcomes.append(entry | {"outcome": "not_noticed"})
        elif not fixed:
            outcomes.append(entry | {"outcome": "removed"})
        else:
            text = texts["repairs"][str(fixed[0]["sentence"])]
            outcomes.append(entry | {"outcome": "repaired", "strategy": fixed[0]["strategy"]})
            cited = [[tag, texts["sources"][tag]] for tag in fixed[0]["cited"] if tag in texts["sources"]]
            for name, passages, sentence in (
                ("supported", cited, text),
                ("forward", [["S1", plain(case.original)]], text),
                ("backward", [["S1", plain(text)]], case.original),
            ):
                judged.append({"id": f"{case.id}|{name}", "passages": passages, "sentence": plain(sentence)})
    return outcomes, judged


def report(outcomes: Sequence[dict[str, Any]], scores: dict[str, float]) -> dict[str, Any]:
    out: dict[str, Any] = {}

    def accepted(key: str) -> bool:
        if key not in scores:
            raise ValueError(f"{key} has no judge score")
        return scores[key] > CUT

    for kind in mutators.KINDS:
        counts: Counter[str] = Counter()
        for row in outcomes:
            if row["kind"] != kind:
                continue
            counts["cases"] += 1
            if row["outcome"] != "repaired":
                counts[row["outcome"]] += 1
                if row["outcome"] == "not_noticed" and row["token_in_evidence"]:
                    counts["not_noticed_token_in_evidence"] += 1
            elif accepted(f"{row['id']}|forward") and accepted(f"{row['id']}|backward"):
                counts["restored"] += 1
            elif accepted(f"{row['id']}|supported"):
                counts["other_supported"] += 1
            else:
                counts["other_unsupported"] += 1
        names = (
            "cases",
            "not_noticed",
            "not_noticed_token_in_evidence",
            "restored",
            "other_supported",
            "other_unsupported",
            "removed",
            "error",
        )
        out[kind] = {name: counts[name] for name in names}
    return out


def _scores(path: Path) -> dict[str, float]:
    return {row["id"]: float(row["score"]) for row in units.read_lines(path)}


def _write(path: Path, rows: Sequence[dict[str, Any]]) -> None:
    text = "".join(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n" for row in rows)
    path.write_text(text, encoding="utf-8", newline="\n")


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="the Stage 4 controlled set of damaged sentences")
    steps = parser.add_subparsers(dest="step", required=True)
    running = steps.add_parser("run", help="damage sentences and send each through the both arm")
    running.add_argument("--shards", required=True, nargs="+", type=Path)
    running.add_argument("--questions", required=True, nargs="+", type=Path)
    running.add_argument("--scores", required=True, type=Path, help="judge scores of the drop sentences")
    running.add_argument("--data", required=True, type=Path, help="the Lumen data folder of the study")
    live.add_setup(running)
    reporting = steps.add_parser("report", help="count the outcomes with the judge scores of the run")
    reporting.add_argument("--work", required=True, type=Path)
    reporting.add_argument("--scores", required=True, type=Path)
    reporting.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    if args.step == "report":
        result = report(units.read_lines(args.work / "controlled-outcomes.jsonl"), _scores(args.scores))
        args.out.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8", newline="\n")
        return
    work = outside_repository(args.work)
    work.mkdir(parents=True, exist_ok=True)
    summary, arms, found = units.load(args.shards)
    if summary["void"]:
        raise SystemExit("the run is void")
    cases = select(arms, found, _scores(args.scores))
    questions = {
        row["id"]: Question(row["id"], row["collection"], row["question"])
        for path in args.questions
        for row in units.read_lines(path)
    }
    sources = {record["question"]: record["sources"] for record in arms[units.DROP]}
    with live.proxy_of(args) as proxy:
        launch = live.launch_of(live.setup_of(args, args.data), proxy)
        outcomes, judged = run(cases, questions, sources, launch, proxy)
    _write(work / "controlled-outcomes.jsonl", outcomes)
    _write(work / "controlled-judge.jsonl", judged)
    print(json.dumps(Counter(row["outcome"] for row in outcomes)))


if __name__ == "__main__":
    main()

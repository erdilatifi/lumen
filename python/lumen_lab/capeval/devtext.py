import json
import time
from collections.abc import Mapping, Sequence
from pathlib import Path

from lumen_lab import memcap
from lumen_lab.capeval import common, rivals
from lumen_lab.learnsim.data import Claim
from lumen_lab.paths import ROOT

LEDGER = ROOT / "benchmarks" / "aggrefact" / "reads.jsonl"

Text = dict[tuple[str, int], tuple[str, str]]


def synthetic(pool: Mapping[str, Sequence[Claim]]) -> Text:
    out: Text = {}
    for name, claims in pool.items():
        for claim in claims:
            tag = f"{name} {claim.index}"
            doc = f"Record {tag} was filed by the archive team. The count in record {tag} is {claim.index % 97}."
            said = f"The count in record {tag} is {claim.index % 97 if claim.label else claim.index % 97 + 1}."
            out[(name, claim.index)] = (doc, said)
    return out


def ledger_line(purpose: str, candidate: str) -> str:
    entry = {
        "at": int(time.time()),
        "tier": "dev",
        "purpose": purpose,
        "candidate": candidate,
        "milestone": "capability-eval",
        "run": common.git_commit(),
    }
    return json.dumps(entry) + "\n"


def guard(out: Path, text: Text) -> None:
    found = common.leaked_rows(out, [part for pair in text.values() for part in pair])
    if found:
        raise AssertionError(f"dataset text in {found}")


def record(out: Path, purpose: str) -> None:
    line = ledger_line(purpose, "lumen-capeval")
    with LEDGER.open("a", encoding="utf-8", newline="\n") as ledger:
        ledger.write(line)
    out.mkdir(parents=True, exist_ok=True)
    with (out / "reads.jsonl").open("a", encoding="utf-8", newline="\n") as copy:
        copy.write(line)


def load(
    pool: Mapping[str, Sequence[Claim]], out: Path, smoke: bool, purpose: str, rival: rivals.Rival | None = None
) -> Text:
    if smoke:
        return synthetic(pool)
    record(out, purpose)
    wanted = {"subsets": {name: [c.index for c in claims] for name, claims in pool.items()}}
    try:
        reply = (rival or rivals.Rival("classic"))("devtext", wanted)
    except rivals.NotRun as error:
        if error.reason == "budget":
            raise memcap.OverBudget(f"the dev text reader: {error.detail}") from error
        raise
    return {
        (name, int(index)): (row["doc"], row["claim"])
        for name, rows in reply["rows"].items()
        for index, row in rows.items()
    }

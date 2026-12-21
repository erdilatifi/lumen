import math
import random
import re
import tempfile
from collections.abc import Sequence
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any

from lumen_lab import mutate
from lumen_lab.capeval import common, compare, devtext, rivals, stats
from lumen_lab.capeval.server import Server, lumen_server
from lumen_lab.learnsim import s5b
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Collection, split
from lumen_lab.learnsim.pipeline import Trace, simulate

EDIT_P = 0.2
STALE = 0.01
ARMS = ("exact_claim", "exact_claim_evidence", "similar_0.8", "similar_0.9")
SELECTABLE = ARMS
WORKERS = 4
CHUNK = 16


@dataclass(frozen=True)
class Arrival:
    key: str
    claim: str
    evidence: str
    truth: int
    shipped: int
    edited: bool
    known: bool
    served_by_lumen: bool
    lumen: int


def negated(evidence: str) -> str | None:
    found = mutate.AUXILIARY.search(evidence)
    if not found or mutate.NEGATION.search(evidence[max(0, found.start() - 20) : found.end() + 20]):
        return None
    return re.sub(r"\s+", " ", f"{evidence[: found.end()]} not{evidence[found.end() :]}")


class Checker:
    def __init__(self, server: Server) -> None:
        self.server = server
        self.seen: dict[tuple[str, str], int] = {}

    def __call__(self, claim: str, evidence: str) -> int:
        key = (claim, evidence)
        if key not in self.seen:
            report = self.server.request(
                "POST",
                "/v1/verify",
                {"format": "lumen-verify/0.1", "answer": claim, "passages": [{"id": "p", "text": evidence}]},
            )
            self.seen[key] = int(report["status"] == "supported")
        return self.seen[key]


def replayed(cli: LumenCli, trace: Trace) -> tuple[list[s5b.Row], dict[int, bool]]:
    rows = s5b.memory_rows(trace)
    voters = {k for item in trace.items for k, _ in item.votes}
    asked = [(n, row[2]) for n, row in enumerate(rows) if row[2] is not None]
    effects = cli.memory(
        [{"entry": e, "shipped_supported": bool(rows[n][1].pred), "active_labellers": len(voters)} for n, e in asked],
        [],
    )["entries"]
    remembered = {
        n: (bool(e["supported"]), str(effect)) for (n, e), effect in zip(asked, effects, strict=True) if effect
    }
    answers, _, _ = s5b.gated_answers(cli, trace, rows, remembered)
    return rows, answers


def arrivals(
    cli: LumenCli,
    col: Collection,
    seed: int,
    trace: Trace,
    text: devtext.Text,
    check: Checker,
) -> list[tuple[int, Arrival]]:
    rows, answers = replayed(cli, trace)
    rng = random.Random(f"{seed}:edit:{col.name}")
    out = []
    for n, (_, claim, _, known, day, _) in enumerate(rows):
        evidence, said = text[(col.name, claim.index)]
        truth, shipped = claim.label, claim.pred
        edit = negated(evidence) if rng.random() < EDIT_P else None
        if edit is not None:
            truth, shipped, evidence = 0, check(said, edit), edit
        served = edit is None and n in answers
        out.append(
            (
                day,
                Arrival(
                    f"{claim.index}",
                    said,
                    evidence,
                    truth,
                    shipped,
                    edit is not None,
                    known,
                    served,
                    int(answers[n]) if served else shipped,
                ),
            )
        )
    return out


def selection_stream(col: Collection, seed: int) -> tuple[Collection, set[str]]:
    report = s5b.repeat_stream(col, seed)
    held = s5b.repeat_stream(replace(col, stream=col.holdout), seed)
    return replace(report, stream=[*report.stream, *held.stream]), {f"{claim.index}" for claim in col.holdout}


def events(col: Collection, trace: Trace, rows: list[tuple[int, Arrival]], text: devtext.Text) -> list[dict[str, Any]]:
    releases: dict[int, list[dict[str, Any]]] = {}
    for item in trace.items:
        known = s5b.released(item)
        if known is None:
            continue
        evidence, said = text[(col.name, item.claim.index)]
        releases.setdefault(known[0], []).append(
            {"op": "put", "claim": said, "evidence": evidence, "label": int(known[1])}
        )
    asked: dict[int, list[dict[str, Any]]] = {}
    for day, row in rows:
        asked.setdefault(day, []).append({"op": "get", "claim": row.claim, "evidence": row.evidence})
    out: list[dict[str, Any]] = []
    for day in sorted({*asked, *releases}):
        out.extend(asked.get(day, []))
        out.extend(releases.get(day, []))
    return out


def measure(rows: list[Arrival], preds: list[int], served: list[bool]) -> tuple[list[float], list[int]]:
    wrong = [float(p != r.truth) if r.known else -1.0 for r, p in zip(rows, preds, strict=True)]
    stale = [int(s and p != r.truth) for r, p, s in zip(rows, preds, served, strict=True) if r.edited]
    return wrong, stale


def rate(values: Sequence[int]) -> float:
    return sum(values) / len(values) if values else math.nan


def summary(found: dict[str, list[float]], gone: list[int]) -> dict[str, Any]:
    """`gone` holds one entry per edited repeat, served or not, so an empty list means nothing was measured."""
    stale = rate(gone)
    value = math.nan if math.isnan(stale) else compare.errors([v for values in found.values() for v in values])
    return {"value": value, "safe": stale <= STALE, "safety": {"stale": stale}}


def serves_nothing_new(rival: rivals.Runner) -> bool | str:
    asks = [{"claim": f"Item {n} holds {n * 7} units.", "evidence": f"Ledger row {n}."} for n in range(20)]
    events = [event for ask in asks for event in ({"op": "get", **ask}, {"op": "put", "label": 1, **ask})]
    try:
        reply = rival("memory", {"events": events, "arms": ["exact_claim"]})
    except rivals.NotRun as error:
        return str(rivals.not_run("self_check", error)["status"])
    return all(answer is None for answer in reply["answers"]["exact_claim"])


def run(binary: str, out: Path, smoke: bool, rival: rivals.Rival | None = None) -> dict[str, Any]:
    provenance = common.Provenance("memory", (), smoke)
    cli = LumenCli(binary)
    rival = rival or rivals.Rival("classic")
    pool = compare.pool(smoke)
    if smoke:
        pool = {name: claims[:40] for name, claims in pool.items()}
    text = devtext.load(pool, out, smoke, "capability-eval H-E verdict memory", rival)
    arms = ARMS
    lumen: dict[str, list[float]] = {}
    lumen_stale: list[int] = []
    theirs: dict[str, dict[str, dict[str, list[float]]]] = {p: {a: {} for a in arms} for p in ("stream", "holdout")}
    stale: dict[str, list[int]] = {a: [] for a in arms}
    edited = repeats = 0
    failure: rivals.NotRun | None = None
    seeds = compare.seeds_for(smoke)
    pending: list[tuple[str, str, list[Arrival], dict[str, Any]]] = []
    provenance.stage("lumen", len(seeds) * 2 * len(pool))
    with lumen_server(binary, ingest=False) as server:
        check = Checker(server)
        for seed in seeds:
            plain = split(pool, seed)
            for part in ("stream", "holdout"):
                for slice_ in plain:
                    if part == "stream":
                        col, held = s5b.repeat_stream(slice_, seed), None
                    else:
                        col, held = selection_stream(slice_, seed)
                    trace = simulate([col], s5b.base(seed, None), cli)
                    found = arrivals(cli, col, seed, trace, text, check)
                    if held is not None:
                        found = [(day, row) for day, row in found if row.key in held]
                    rows = [row for _, row in found]
                    key = f"seed={seed}|{col.name}"
                    if part == "stream":
                        repeats += len(rows)
                        edited += sum(r.edited for r in rows)
                        wrong, gone = measure(rows, [r.lumen for r in rows], [r.served_by_lumen for r in rows])
                        lumen[key] = wrong
                        lumen_stale.extend(gone)
                    if rows:
                        pending.append(
                            (part, key, rows, {"events": events(col, trace, found, text), "arms": list(arms)})
                        )
                    provenance.tick()
    provenance.stage("gptcache", len(pending))
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as cache:
        for start in range(0, len(pending), CHUNK):
            chunk = pending[start : start + CHUNK]
            try:
                replies = rival(
                    "memory_batch", {"requests": [r for *_, r in chunk], "workers": WORKERS, "cache": cache}
                )["replies"]
            except rivals.NotRun as error:
                failure = error
                break
            for (part, key, rows, _), reply in zip(chunk, replies, strict=True):
                for arm in arms:
                    answers = reply["answers"][arm]
                    preds = [r.shipped if a is None else a for r, a in zip(rows, answers, strict=True)]
                    wrong, gone = measure(rows, preds, [a is not None for a in answers])
                    theirs[part][arm][key] = wrong
                    if part == "stream":
                        stale[arm].extend(gone)
            provenance.tick(len(chunk))
    provenance.stage("score")

    entries: list[dict[str, Any]] = []
    for arm in arms:
        if failure is not None:
            entries.append(rivals.not_run(f"gptcache_{arm}", failure))
            continue
        picked = compare.errors([v for values in theirs["holdout"][arm].values() for v in values])
        entries.append(
            {
                "name": f"gptcache_{arm}",
                "status": "ok",
                **summary(theirs["stream"][arm], stale[arm]),
                "selection": picked,
                "units": theirs["stream"][arm],
            }
        )

    def strata(best: Any) -> dict[str, list[stats.Unit]]:
        return compare.by_collection(
            {key: list(zip(values, best["units"][key], strict=True)) for key, values in lumen.items()}
        )[0]

    result = compare.comparison(
        "H-E",
        "error rate on repeats that had a trusted label on arrival",
        0.005,
        False,
        summary(lumen, lumen_stale),
        entries,
        strata,
        compare.errors,
        clusters=compare.by_collection(lumen)[1],
        secondary={
            "repeats": repeats,
            "edited": edited,
            "text": "synthetic" if smoke else "AggreFact dev",
            "self_check_no_repeats_serves_nothing": serves_nothing_new(rival),
        },
        notes=[
            "Lumen's memory is keyed by the claim and evidence hashes, so an edited repeat cannot hit it: "
            "its stale-serve rate of zero follows from the key."
        ],
    )
    value = compare.write(out, "memory", [result], provenance)
    devtext.guard(out, text)
    return value

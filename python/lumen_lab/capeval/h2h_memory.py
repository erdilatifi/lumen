import math
import random
import re
import tempfile
from collections.abc import Iterable, Sequence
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
REPORT, SELECTION = "report", "selection"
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


def holdout_only(collections: list[Collection]) -> list[Collection]:
    """The selection side: no claim of the report slice is left in it, so no report label can reach the choice."""
    return [replace(c, stream=c.holdout, holdout=[], eval=[]) for c in collections]


def arrivals(
    c: int,
    col: Collection,
    seed: int,
    rows: list[s5b.Row],
    answers: dict[int, bool],
    text: devtext.Text,
    check: Checker,
) -> list[tuple[int, Arrival]]:
    rng = random.Random(f"{seed}:edit:{col.name}")
    out = []
    for n, (owner, claim, _, known, day, _) in enumerate(rows):
        if owner != c:
            continue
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


def events(
    c: int, col: Collection, trace: Trace, rows: list[tuple[int, Arrival]], text: devtext.Text
) -> list[dict[str, Any]]:
    releases: dict[int, list[dict[str, Any]]] = {}
    for item in trace.items:
        known = s5b.released(item)
        if known is None or item.collection != c:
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


def flags(values: Iterable[bool]) -> str:
    return "".join("1" if value else "0" for value in values)


def kept(side: str, seed: int, col: Collection, rows: list[Arrival]) -> dict[str, Any]:
    return {
        "side": side,
        "seed": seed,
        "collection": col.name,
        "claims": " ".join(r.key for r in rows),
        "known": flags(r.known for r in rows),
        "edited": flags(r.edited for r in rows),
        "wrong": {},
        "served": {},
    }


def mark(item: dict[str, Any], arm: str, rows: list[Arrival], preds: list[int], served: list[bool]) -> None:
    item["wrong"][arm] = flags(p != r.truth for r, p in zip(rows, preds, strict=True))
    item["served"][arm] = flags(served)


def measure(items: list[dict[str, Any]], side: str, arm: str) -> tuple[dict[str, list[float]], list[int]]:
    wrong: dict[str, list[float]] = {}
    stale: list[int] = []
    for item in items:
        if item["side"] != side:
            continue
        missed, served = item["wrong"][arm], item["served"][arm]
        wrong[f"seed={item['seed']}|{item['collection']}"] = [
            float(w == "1") if k == "1" else -1.0 for w, k in zip(missed, item["known"], strict=True)
        ]
        stale += [int(w == s == "1") for w, s, e in zip(missed, served, item["edited"], strict=True) if e == "1"]
    return wrong, stale


def rate(values: Sequence[int]) -> float:
    return sum(values) / len(values) if values else math.nan


def pooled(found: dict[str, list[float]]) -> float:
    return compare.errors([v for values in found.values() for v in values])


def summary(found: dict[str, list[float]], gone: list[int]) -> dict[str, Any]:
    """`gone` holds one entry per edited repeat, served or not, so an empty list means nothing was measured."""
    stale = rate(gone)
    value = math.nan if math.isnan(stale) else pooled(found)
    return {"value": value, "safe": stale <= STALE, "safety": {"stale": stale}}


def serves_nothing_new(rival: rivals.Runner) -> bool | str:
    asks = [{"claim": f"Item {n} holds {n * 7} units.", "evidence": f"Ledger row {n}."} for n in range(20)]
    events = [event for ask in asks for event in ({"op": "get", **ask}, {"op": "put", "label": 1, **ask})]
    try:
        reply = rival("memory", {"events": events, "arms": ["exact_claim"]})
    except rivals.NotRun as error:
        return str(rivals.not_run("self_check", error)["status"])
    return all(answer is None for answer in reply["answers"]["exact_claim"])


def score(
    items: list[dict[str, Any]], failure: rivals.NotRun | None = None, secondary: dict[str, Any] | None = None
) -> dict[str, Any]:
    """Every H-E number, from the per-repeat items alone. The choice of the rival only reads the selection side."""
    lumen, lumen_stale = measure(items, REPORT, "lumen")
    entries: list[dict[str, Any]] = []
    for arm in ARMS:
        if failure is not None:
            entries.append(rivals.not_run(f"gptcache_{arm}", failure))
            continue
        report, report_stale = measure(items, REPORT, arm)
        picked, picked_stale = measure(items, SELECTION, arm)
        stale = rate(picked_stale)
        entries.append(
            {
                "name": f"gptcache_{arm}",
                "status": "ok",
                **summary(report, report_stale),
                "selection": pooled(picked),
                "selection_safe": stale <= STALE,
                "selection_safety": {"stale": stale},
                "units": report,
            }
        )

    def strata(best: Any) -> dict[str, list[stats.Unit]]:
        return compare.by_collection(
            {key: list(zip(values, best["units"][key], strict=True)) for key, values in lumen.items()}
        )[0]

    return compare.comparison(
        "H-E",
        "error rate on repeats that had a trusted label on arrival",
        0.005,
        False,
        summary(lumen, lumen_stale),
        entries,
        strata,
        compare.errors,
        clusters=compare.by_collection(lumen)[1],
        secondary=secondary,
        notes=[
            "Lumen's memory is keyed by the claim and evidence hashes, so an edited repeat cannot hit it: "
            "its stale-serve rate of zero follows from the key.",
            "The GPTCache variant is chosen on the sim-holdout slices only, by stale-serve rate and then error rate.",
        ],
    )


def run(binary: str, out: Path, smoke: bool, rival: rivals.Rival | None = None) -> dict[str, Any]:
    provenance = common.Provenance("memory", (), smoke)
    cli = LumenCli(binary)
    rival = rival or rivals.Rival("classic")
    pool = compare.pool(smoke)
    if smoke:
        pool = {name: claims[:40] for name, claims in pool.items()}
    text = devtext.load(pool, out, smoke, "capability-eval H-E verdict memory", rival)
    failure: rivals.NotRun | None = None
    seeds = compare.seeds_for(smoke)
    items: list[dict[str, Any]] = []
    pending: list[tuple[dict[str, Any], list[Arrival], dict[str, Any]]] = []
    provenance.stage("lumen", len(seeds) * 2 * len(pool))
    with lumen_server(binary, ingest=False) as server:
        check = Checker(server)
        for seed in seeds:
            plain = split(pool, seed)
            report = [[s5b.repeat_stream(c, seed)] for c in plain]
            selection = [s5b.repeat_stream(c, seed) for c in holdout_only(plain)]
            for side, together in [*((REPORT, alone) for alone in report), (SELECTION, selection)]:
                trace = simulate(together, s5b.base(seed, None), cli)
                rows, answers = replayed(cli, trace) if side == REPORT else (s5b.memory_rows(trace), {})
                for c, col in enumerate(together):
                    found = arrivals(c, col, seed, rows, answers, text, check)
                    mine = [row for _, row in found]
                    item = kept(side, seed, col, mine)
                    if side == REPORT:
                        mark(item, "lumen", mine, [r.lumen for r in mine], [r.served_by_lumen for r in mine])
                    if mine or side == REPORT:
                        items.append(item)
                    if mine:
                        asked = {"events": events(c, col, trace, found, text), "arms": list(ARMS)}
                        pending.append((item, mine, asked))
                    provenance.tick()
    provenance.stage("gptcache", len(pending))
    replies: list[dict[str, Any]] = []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as cache:
        for start in range(0, len(pending), CHUNK):
            chunk = [asked for *_, asked in pending[start : start + CHUNK]]
            try:
                replies += rival("memory_batch", {"requests": chunk, "workers": WORKERS, "cache": cache})["replies"]
            except rivals.NotRun as error:
                failure = error
                break
            provenance.tick(len(chunk))
    provenance.stage("score")
    if failure is None:
        for (item, mine, _), reply in zip(pending, replies, strict=True):
            for arm in ARMS:
                answers_of = reply["answers"][arm]
                preds = [r.shipped if a is None else a for r, a in zip(mine, answers_of, strict=True)]
                mark(item, arm, mine, preds, [a is not None for a in answers_of])
        for item in items:
            for arm in ARMS:
                item["wrong"].setdefault(arm, "")
                item["served"].setdefault(arm, "")
    reported = [item for item in items if item["side"] == REPORT]
    secondary = {
        "repeats": sum(len(item["known"]) for item in reported),
        "edited": sum(item["edited"].count("1") for item in reported),
        "text": "synthetic" if smoke else "AggreFact dev",
        "self_check_no_repeats_serves_nothing": serves_nothing_new(rival),
    }
    result = score(items, failure, secondary)
    common.write_json(out / "memory-items.json", {"smoke": smoke, "items": items})
    value = compare.write(out, "memory", [result], provenance)
    devtext.guard(out, text)
    return value

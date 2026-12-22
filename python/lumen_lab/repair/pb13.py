import argparse
import hashlib
import json
import re
import subprocess
import tempfile
from collections import Counter
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any

from lumen_lab.repair import live, ragtruth, units
from lumen_lab.repair.arms import Launch, Question, Setup, environment, write_configs
from lumen_lab.repair.controlled import plain
from lumen_lab.repair.proxy import ReplayProxy
from lumen_lab.repair.records import cited
from lumen_lab.repair.store import outside_repository

TARGET = 200
BATCH = 40
SKIPPED_LIMIT = (2, 100)
SUPPORTED_BAR = 0.90
NOTHING_NEW_BAR = 0.95
ACCEPTED_ABOVE = 0.5
PROBE_DRAFT = "x."
ARM = "rewrite"
CLAUSE = re.compile(r"(?i);\s+|,\s+(?:and|but|while|whereas|although|so)\s+")
END = re.compile(r"[.!?\n]")
CLOSING = ".!?\"')\u2019\u201d*_ "

Prepare = Callable[[dict[str, str], Path], None]


def clauses(claim: str) -> list[str]:
    parts = [p.strip() for p in CLAUSE.split(claim.rstrip(".!?"))]
    kept = [p for p in parts if len(p.split()) >= 4]
    return kept if len(kept) > 1 else []


def order(responses: dict[str, str]) -> list[tuple[str, int]]:
    keys = [(rid, i) for rid, text in responses.items() for i in range(len(END.findall(text)) + 1)]
    return sorted(keys, key=lambda k: hashlib.sha256(f"13:{k[0]}:{k[1]}".encode()).hexdigest())


def tagged(response: str, sentences: Sequence[str], tags: Sequence[str]) -> str:
    marks = "".join(f" [{t}]" for t in tags)
    out, at = [], 0
    for sentence in sentences:
        found = response.find(sentence, at)
        if found < 0:
            raise ValueError("a checked sentence is not in its response")
        end = found + len(sentence.rstrip(CLOSING))
        out.append(response[at:end] + marks)
        at = end
    return "".join(out) + response[at:]


def collection(source_id: str) -> str:
    return f"pb13-{source_id}"


def preparer(setup: Setup, proxy: str) -> Prepare:
    def prepare(sources: dict[str, str], data: Path) -> None:
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
            home = Path(tmp)
            write_configs(setup.configs, home / "configs", None, proxy, setup.generator)
            env = environment(home / "configs", setup.models)
            for source_id, text in sources.items():
                folder = home / collection(source_id)
                folder.mkdir()
                (folder / "source.txt").write_text(text, encoding="utf-8", newline="\n")
                command = [str(setup.binary.resolve()), "--data-dir", str(data.resolve())]
                command += ["ingest", str(folder), "--collection", collection(source_id)]
                done = subprocess.run(command, env=env, cwd=home, capture_output=True, check=False)
                if done.returncode:
                    raise RuntimeError(f"ingest of a source failed with exit code {done.returncode}")

    return prepare


def _append(path: Path, row: dict[str, Any]) -> None:
    with path.open("a", encoding="utf-8", newline="\n") as out:
        out.write(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n")


def _stored(path: Path) -> dict[str, dict[str, Any]]:
    return {r["id"]: r for r in units.read_lines(path)} if path.is_file() else {}


def _question(row: dict[str, str]) -> Question:
    relevance = None if row["task"] == ragtruth.QA else False
    return Question(row["id"], collection(row["source_id"]), row["question"], relevance)


def run_batch(
    rows: Sequence[dict[str, str]],
    checks: dict[str, dict[str, Any]],
    launch_of: Callable[[Path], Launch],
    prepare: Prepare,
    proxy: ReplayProxy,
) -> list[dict[str, Any]]:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        data = Path(tmp)
        prepare({r["source_id"]: r["source"] for r in rows}, data)
        launch = launch_of(data)
        probes = [(r["id"], _question(r), {"draft": PROBE_DRAFT}) for r in rows]
        probed, errors = live.run_scripted(probes, units.DROP, launch, proxy)
        items = []
        for row in rows:
            if row["id"] not in probed:
                continue
            record, texts = probed[row["id"]]
            if record["abstained"] is None or record["abstained"]["stage"] != "retrieval":
                sentences = [s["text"] for s in checks[row["id"]]["sentences"]]
                try:
                    draft = tagged(row["response"], sentences, list(texts["sources"]))
                except ValueError as error:
                    errors[row["id"]] = str(error)
                    continue
                items.append((row["id"], _question(row), {"draft": draft}))
        ran, failed = live.run_scripted(items, ARM, launch, proxy) if items else ({}, {})
    errors |= failed
    out: list[dict[str, Any]] = []
    for row in rows:
        rid = row["id"]
        if rid in errors:
            out.append({"id": rid, "error": errors[rid]})
            continue
        if rid not in ran:
            out.append({"id": rid, "stage": "retrieval", "repairs": {}})
            continue
        record, texts = ran[rid]
        repairs = {}
        for repair in record["repairs"]:
            key = str(repair["sentence"])
            attempts = repair["attempts"]
            found: dict[str, Any] = {
                "outcome": repair["outcome"],
                "rejected": attempts[-1]["rejected"] if attempts else None,
                "calls": repair["generator_calls"],
            }
            if repair["outcome"] == "repaired":
                text = texts["repairs"][key]
                found["rewrite"] = text
                found["passages"] = [[t, texts["sources"][t]] for t in cited(text) if t in texts["sources"]]
            repairs[plain(texts["sentences"][key])] = found
        abstained = record["abstained"]
        out.append({"id": rid, "stage": abstained["stage"] if abstained else None, "repairs": repairs})
    return out


def sample(
    responses: dict[str, dict[str, str]],
    allowed: ragtruth.Allowed,
    work: Path,
    launch_of: Callable[[Path], Launch],
    prepare: Prepare,
    proxy: ReplayProxy,
    target: int = TARGET,
    batch: int = BATCH,
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    work.mkdir(parents=True, exist_ok=True)
    checks, runs = _stored(work / "checks.jsonl"), _stored(work / "runs.jsonl")
    keys = order({rid: row["response"] for rid, row in responses.items()})
    accepted: list[dict[str, Any]] = []
    counts: Counter[str] = Counter()
    at = 0

    def unsupported(rid: str, index: int) -> dict[str, Any] | None:
        found = [s for s in checks[rid]["sentences"] if s["index"] == index and not s["supported"]]
        return found[0] if found else None

    while at < len(keys) and len(accepted) < target:
        ahead, wanted = at, dict[str, None]()
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp, launch_of(Path(tmp))(units.DROP) as client:
            while ahead < len(keys) and len(wanted) < batch:
                rid, index = keys[ahead]
                ahead += 1
                if rid not in checks:
                    allowed.check([rid])
                    body = {"format": "lumen-verify/0.1", "answer": responses[rid]["response"]}
                    report = client.post("/v1/verify", body | {"passages": [responses[rid]["source"]]})
                    sentences = [
                        {"index": s["index"], "text": s["text"], "supported": s["verdict"] == "supported"}
                        for s in report["sentences"]
                    ]
                    checks[rid] = {"id": rid, "sentences": sentences}
                    _append(work / "checks.jsonl", checks[rid])
                if rid not in runs and unsupported(rid, index):
                    wanted[rid] = None
        if wanted:
            allowed.check(wanted)
            for row in run_batch([responses[r] for r in wanted], checks, launch_of, prepare, proxy):
                runs[row["id"]] = row
                _append(work / "runs.jsonl", row)
        for rid, index in keys[at:ahead]:
            sentence = unsupported(rid, index)
            if sentence is None:
                continue
            run = runs[rid]
            if "error" in run:
                counts["skipped"] += 1
                continue
            repair = run["repairs"].get(plain(sentence["text"]))
            if repair is None or not repair["calls"]:
                counts[f"no_request_{run['stage'] or 'released'}"] += 1
                continue
            if repair["outcome"] != "repaired":
                counts[f"rejected_{repair['rejected']}"] += 1
                continue
            row = responses[rid]
            accepted.append(
                {
                    "id": f"{rid}:{index}",
                    "response": rid,
                    "source_id": row["source_id"],
                    "task": row["task"],
                    "original": sentence["text"],
                    "rewrite": repair["rewrite"],
                    "passages": repair["passages"],
                }
            )
            if len(accepted) == target:
                break
        at = ahead
    allowed.check({r["response"] for r in accepted})
    tried = len(accepted) + counts["skipped"] + sum(n for k, n in counts.items() if k.startswith("rejected_"))
    share, whole = SKIPPED_LIMIT
    summary = {
        "accepted": len(accepted),
        "target": target,
        "skipped": counts["skipped"],
        "too_many_skipped": counts["skipped"] * whole > share * tried,
        "sentences": dict(sorted(counts.items())),
    }
    return accepted, summary


def judge_rows(rewrites: Sequence[dict[str, Any]]) -> list[dict[str, Any]]:
    rows = []
    for item in rewrites:
        whole = plain(item["rewrite"])
        for n, unit in enumerate([whole, *clauses(whole)]):
            rows.append({"id": f"{item['id']}|{n}|evidence", "passages": item["passages"], "sentence": unit})
            original = [["original", plain(item["original"])]]
            rows.append({"id": f"{item['id']}|{n}|original", "passages": original, "sentence": unit})
    return rows


def shares(rewrites: Sequence[dict[str, Any]], scores: dict[str, float]) -> dict[str, Any]:
    supported = nothing_new = unscored = 0
    for item in rewrites:
        ids = [r["id"] for r in judge_rows([item])]
        if any(i not in scores for i in ids):
            unscored += 1
            continue
        accepted = [scores[i] > ACCEPTED_ABOVE for i in ids]
        supported += accepted[0]
        pairs = zip(accepted[::2], accepted[1::2], strict=True)
        nothing_new += all(evidence or original for evidence, original in pairs)
    n = len(rewrites)
    return {
        "rewrites": n,
        "sources": len({r["source_id"] for r in rewrites}),
        "unscored": unscored,
        "supported": supported / n if n else None,
        "no_new_unsupported_claim": nothing_new / n if n else None,
    }


def report(rewrites: Sequence[dict[str, Any]], summary: dict[str, Any], scores: dict[str, float]) -> dict[str, Any]:
    out: dict[str, Any] = {
        "sample": summary,
        "bars": {"supported": SUPPORTED_BAR, "no_new_unsupported_claim": NOTHING_NEW_BAR},
        "p_b13": "not satisfied: the judge is not B11, so rewrite stays off",
    }
    if summary["too_many_skipped"]:
        return out | {"all": None, "tasks": None}
    tasks = sorted({r["task"] for r in rewrites})
    return out | {
        "all": shares(rewrites, scores),
        "tasks": {t: shares([r for r in rewrites if r["task"] == t], scores) for t in tasks},
    }


def _write(path: Path, rows: Sequence[dict[str, Any]]) -> None:
    text = "".join(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n" for row in rows)
    path.write_text(text, encoding="utf-8", newline="\n")


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="the P-B13 sample of rewrites on RAGTruth's train split")
    steps = parser.add_subparsers(dest="step", required=True)
    running = steps.add_parser("run", help="collect the rewrites and write what the judge has to score")
    live.add_setup(running)
    reporting = steps.add_parser("report", help="the two shares from the judge's scores")
    reporting.add_argument("--work", required=True, type=Path)
    reporting.add_argument("--scores", required=True, type=Path)
    reporting.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    work = outside_repository(args.work)
    if args.step == "run":
        answers, info, splits = ragtruth.published()
        allowed = ragtruth.allow(answers, info, splits)
        responses = {r["id"]: r for r in ragtruth.texts(answers, info, allowed, allowed.part(ragtruth.B))}
        with live.proxy_of(args) as proxy:
            setup = live.setup_of(args, work)

            def launch_of(data: Path) -> Launch:
                return live.launch_of(live.setup_of(args, data), proxy)

            rewrites, summary = sample(responses, allowed, work, launch_of, preparer(setup, proxy.url), proxy)
        _write(work / "rewrites.jsonl", rewrites)
        _write(work / "pb13-judge.jsonl", judge_rows(rewrites))
        (work / "sample.json").write_text(json.dumps(summary), encoding="utf-8")
        print(json.dumps(summary))
    else:
        summary = json.loads((work / "sample.json").read_text(encoding="utf-8"))
        scores = {r["id"]: r["score"] for r in units.read_lines(args.scores)}
        result = report(units.read_lines(work / "rewrites.jsonl"), summary, scores)
        args.out.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8", newline="\n")
        print(json.dumps(result["all"]))


if __name__ == "__main__":
    main()

import json
import os
import shutil
import subprocess
import tempfile
from collections import Counter, deque
from collections.abc import Callable, Iterator, Mapping, Sequence
from contextlib import AbstractContextManager, contextmanager
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Protocol

import httpx
import yaml

from lumen_lab.capeval.server import free_port, wait
from lumen_lab.client import Lumen
from lumen_lab.paths import ROOT
from lumen_lab.repair import records
from lumen_lab.repair.proxy import ReplayProxy
from lumen_lab.repair.records import StepFailed
from lumen_lab.repair.store import outside_repository

COMMON = {"max_rewrites": 1, "max_sentences": 8, "budget_ms": 60_000}
ARMS: dict[str, dict[str, Any] | None] = {
    "drop": None,
    "quote": {"quote": True, "rewrite": False, **COMMON},
    "both": {"quote": True, "rewrite": True, **COMMON},
    "rewrite": {"quote": False, "rewrite": True, **COMMON},
}
DRAFT = "draft"
TRIES = 3
REMOVED_LIMIT = (2, 100)
ANSWER_SECONDS = 1800
PROVIDER = "replay"
PROBE = {
    "format": "lumen-verify/0.1",
    "answer": "At most 64 connections are accepted by the server.",
    "passages": ["The server listens on port 7700 and accepts at most 64 connections."],
}


class ServerUnusable(RuntimeError):
    pass


@dataclass(frozen=True)
class Question:
    id: str
    collection: str
    text: str
    relevance: bool | None = None


class Client(Protocol):
    def post(self, path: str, body: Any) -> Any: ...


Launch = Callable[[str], AbstractContextManager[Client]]


@dataclass(frozen=True)
class Setup:
    binary: Path
    data: Path
    models: Path
    generator: str
    configs: Path = ROOT / "configs"


def write_configs(source: Path, target: Path, repair: dict[str, Any] | None, proxy: str, generator: str) -> None:
    shutil.copytree(source, target)
    path = target / "pipelines" / "default.yaml"
    pipeline = yaml.safe_load(path.read_text(encoding="utf-8"))
    verify = pipeline["verify"]
    if not verify.get("enabled", True) or not verify.get("strict", True) or "repair" in verify:
        raise ValueError("the default pipeline must check answers strictly and leave repair unset")
    if repair is not None:
        verify["repair"] = repair
    path.write_text(yaml.safe_dump(pipeline, sort_keys=False), encoding="utf-8")
    provider = {
        "name": PROVIDER,
        "base_url": proxy,
        "model": generator,
        "local": True,
        "max_concurrency": 1,
        "timeout_secs": ANSWER_SECONDS,
    }
    (target / "providers.yaml").write_text(yaml.safe_dump({"providers": [provider]}), encoding="utf-8")


def environment(configs: Path, models: Path) -> dict[str, str]:
    kept = {k: v for k, v in os.environ.items() if not k.startswith("LUMEN_")}
    return kept | {
        "LUMEN_CONFIGS_DIR": str(configs),
        "LUMEN_MODELS_DIR": str(models.resolve()),
        "LUMEN_LLM_PROVIDER": PROVIDER,
        "LUMEN_VERIFY_OPEN": "1",
        "LUMEN_LEARNING_CONSOLIDATE": "0",
        "LUMEN_LEARNING_MEMORY": "0",
        "LUMEN_RATE_PER_MINUTE": "1000000",
        "LUMEN_LATENCY_BUDGET_MS": str(ANSWER_SECONDS * 1000),
    }


def confirm_checker(client: Client, configs: Path) -> None:
    pipeline = yaml.safe_load((configs / "pipelines" / "default.yaml").read_text(encoding="utf-8"))
    try:
        report = client.post("/v1/verify", PROBE)
        served, scores = report["verifier"]["backend"], [s["score"] for s in report["sentences"]]
    except (httpx.HTTPError, RuntimeError, ValueError, KeyError, TypeError):
        raise ServerUnusable("the configured checker did not load") from None
    if served != pipeline["verify"]["model"]:
        raise ServerUnusable("the server does not use the configured checker")
    if len(scores) != 1 or not scores[0] > 0:
        raise ServerUnusable("the checker loads but gives no score")


def launcher(setup: Setup, proxy: str) -> Launch:
    @contextmanager
    def launch(arm: str) -> Iterator[Client]:
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
            home = Path(tmp)
            shutil.copytree(setup.data, home / "data")
            repair = None if arm == DRAFT else ARMS[arm]
            write_configs(setup.configs, home / "configs", repair, proxy, setup.generator)
            port, log = free_port(), home / "serve.log"
            args = [str(setup.binary.resolve()), "--data-dir", str(home / "data"), "serve", "--port", str(port)]
            with log.open("wb") as out:
                process = subprocess.Popen(
                    args, stdout=out, stderr=out, env=environment(home / "configs", setup.models), cwd=home
                )
            client = Lumen(f"http://127.0.0.1:{port}", timeout=ANSWER_SECONDS)
            try:
                try:
                    wait(f"http://127.0.0.1:{port}/health", process, log)
                except RuntimeError:
                    raise ServerUnusable(f"the server did not start, exit code {process.poll()}") from None
                confirm_checker(client, home / "configs")
                yield client
            finally:
                client.http.close()
                process.terminate()
                try:
                    process.wait(timeout=20)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()

    return launch


@dataclass(frozen=True)
class Failure:
    question: str
    step: str
    reason: str


def ask(
    client: Client, proxy: ReplayProxy, question: Question, step: str
) -> tuple[dict[str, Any], dict[str, Any]] | None:
    proxy.take()
    body: dict[str, Any] = {"collection": question.collection, "query": question.text, "stream": False}
    if step == DRAFT:
        body["verify"] = False
    if question.relevance is not None:
        body["relevance"] = question.relevance
    try:
        events = client.post("/v1/query", body)
    except (httpx.HTTPError, RuntimeError, ValueError) as error:
        _, failures = proxy.take()
        raise StepFailed(failures[0] if failures else "server_failed") from error
    calls, failures = proxy.take()
    if step == DRAFT:
        records.check_draft(events, failures)
        return None
    return records.split(question.id, step, events, calls, failures)


def sweep(
    step: str,
    questions: Sequence[Question],
    launch: Launch,
    proxy: ReplayProxy,
    note: Callable[[Failure], None],
    expected: Mapping[str, list[tuple[int, str]]] | None = None,
) -> tuple[list[tuple[dict[str, Any], dict[str, Any]]], list[Failure]]:
    rows: list[tuple[dict[str, Any], dict[str, Any]]] = []
    failures: list[Failure] = []
    tries: Counter[str] = Counter()
    pending = deque(questions)
    proxy.record_drafts = step == DRAFT
    while pending:
        with launch(step) as client:
            while pending:
                question = pending[0]
                tries[question.id] += 1
                try:
                    row = ask(client, proxy, question, step)
                    if row and expected is not None and records.first_verdicts(row[0]) != expected[question.id]:
                        raise StepFailed("verdicts_differ")
                except StepFailed as error:
                    failure = Failure(question.id, step, str(error))
                    note(failure)
                    if tries[question.id] == TRIES:
                        failures.append(failure)
                        pending.popleft()
                    break
                pending.popleft()
                if row is not None:
                    rows.append(row)
    return rows, failures


def _lines(path: Path, rows: Sequence[dict[str, Any]]) -> None:
    text = "".join(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n" for row in rows)
    path.write_text(text, encoding="utf-8", newline="\n")


def run_shard(questions: Sequence[Question], work: Path, launch: Launch, proxy: ReplayProxy) -> None:
    work = outside_repository(work)
    if len({q.id for q in questions}) != len(questions):
        raise ValueError("a question id appears twice")
    (work / "shard.json").unlink(missing_ok=True)
    work.mkdir(parents=True, exist_ok=True)
    tries = work / "tries.jsonl"
    tries.touch()

    def note(failure: Failure) -> None:
        with tries.open("a", encoding="utf-8", newline="\n") as out:
            out.write(json.dumps(vars(failure)) + "\n")

    left = list(questions)
    failures: list[Failure] = []
    expected: dict[str, list[tuple[int, str]]] | None = None
    for step in (DRAFT, *ARMS):
        rows, failed = sweep(step, left, launch, proxy, note, expected)
        if step != DRAFT and expected is None:
            expected = {record["question"]: records.first_verdicts(record) for record, _ in rows}
        failures += failed
        gone = {f.question for f in failed}
        left = [q for q in left if q.id not in gone]
        if step != DRAFT:
            _lines(work / f"records-{step}.jsonl", [record for record, _ in rows])
            _lines(work / f"texts-{step}.jsonl", [texts for _, texts in rows])
    shard = {
        "questions": [q.id for q in questions],
        "failures": [vars(f) for f in failures],
        "tries": [json.loads(line) for line in tries.read_text(encoding="utf-8").split("\n") if line],
    }
    (work / "shard.json").write_text(json.dumps(shard), encoding="utf-8")


def void(removed: int, questions: int) -> bool:
    share, whole = REMOVED_LIMIT
    return questions == 0 or removed * whole > share * questions


def settle(
    shards: Sequence[Path], later: Sequence[Failure] = ()
) -> tuple[dict[str, Any], dict[str, list[dict[str, Any]]]]:
    asked: list[str] = []
    first: dict[str, Failure] = {}
    tries: Counter[str] = Counter()
    for shard in shards:
        stored = json.loads((shard / "shard.json").read_text(encoding="utf-8"))
        asked += stored["questions"]
        tries.update(f"{row['step']}:{row['reason']}" for row in stored["tries"])
        for row in stored["failures"]:
            first.setdefault(row["question"], Failure(**row))
    if len(set(asked)) != len(asked):
        raise ValueError("a question appears in two shards")
    for failure in later:
        first.setdefault(failure.question, failure)
    if not set(first) <= set(asked):
        raise ValueError("a failure names a question that was not asked")
    reasons = Counter(f"{f.step}:{f.reason}" for f in first.values())
    summary = {
        "questions": len(asked),
        "removed": len(first),
        "void": void(len(first), len(asked)),
        "failures": dict(sorted(reasons.items())),
        "failed_tries": dict(sorted(tries.items())),
    }
    if summary["void"]:
        return summary, {}
    kept = [q for q in asked if q not in first]
    arms: dict[str, list[dict[str, Any]]] = {}
    for arm in ARMS:
        rows: dict[str, dict[str, Any]] = {}
        for shard in shards:
            for line in filter(None, (shard / f"records-{arm}.jsonl").read_text(encoding="utf-8").split("\n")):
                row = json.loads(line)
                if row["question"] in rows or row["arm"] != arm:
                    raise ValueError(f"{arm}: {row['question']} is recorded twice or under another arm")
                rows[row["question"]] = row
        missing = [q for q in kept if q not in rows]
        if missing:
            raise ValueError(f"{arm}: {len(missing)} questions have neither a record nor a failure")
        arms[arm] = [rows[q] for q in kept]
    for same in zip(*arms.values(), strict=True):
        if len({row["draft_sha256"] for row in same}) != 1:
            raise ValueError(f"{same[0]['question']}: the arms did not get the same draft")
        if any(records.first_verdicts(row) != records.first_verdicts(same[0]) for row in same):
            raise ValueError(f"{same[0]['question']}: the arms did not get the same first verdicts")
    return summary, arms

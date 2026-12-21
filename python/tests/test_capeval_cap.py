import os
import subprocess
import sys
import time
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

from lumen_lab import memcap
from lumen_lab.capeval import common, conformance, h2h_adapter, rivals

pytestmark = pytest.mark.skipif(not os.environ.get(memcap.CAPPED), reason="needs the memory cap of capped.sh")

SIZE = 7 * 1024**3
HOG = f"bytearray(b'\\x01') * {SIZE}"
POOL = """
import multiprocessing, operator, os, signal, sys
from concurrent.futures import ProcessPoolExecutor
task, args = {task}
if __name__ == "__main__":
    with ProcessPoolExecutor(1, mp_context=multiprocessing.get_context("spawn")) as pool:
        pool.submit(task, *args).result()
"""
HOG_TASK = f"operator.mul, (b'\\x01', {SIZE})"
TRAIN = [{"premise": "p", "claim": "c", "label": 1.0}]
CRASH_TASK = "signal.raise_signal, (signal.SIGSEGV,)"
RECLAIMED = 1024**3


@pytest.fixture(autouse=True)
def reclaimed() -> None:
    folder = memcap.scope()
    if folder is None:
        return
    deadline = time.monotonic() + 60
    while int((folder / "memory.current").read_text()) > RECLAIMED and time.monotonic() < deadline:
        time.sleep(0.1)


def worker(monkeypatch: pytest.MonkeyPatch, tmp_path: Path, body: str) -> rivals.Rival:
    script = tmp_path / "worker.py"
    script.write_text(body, encoding="utf-8")
    monkeypatch.setattr(rivals, "WORKER", script)
    monkeypatch.setenv("CAPEVAL_PY_CLASSIC", sys.executable)
    return rivals.Rival("classic")


def test_the_counter_sees_a_kill_in_this_scope() -> None:
    watch = memcap.Watch()
    assert watch.before is not None
    done = subprocess.run([sys.executable, "-c", HOG], check=False)
    assert done.returncode == -9
    assert watch.kills() == 1


def test_a_rival_whose_pool_child_is_killed_is_over_budget(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    rival = worker(monkeypatch, tmp_path, POOL.format(task=HOG_TASK))
    with pytest.raises(rivals.NotRun) as raised:
        rival("labels_batch", {})
    assert raised.value.reason == "budget"


def test_a_rival_whose_pool_child_crashes_below_the_cap_is_an_error(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    rival = worker(monkeypatch, tmp_path, POOL.format(task=CRASH_TASK))
    with pytest.raises(rivals.NotRun) as raised:
        rival("labels_batch", {})
    assert raised.value.reason == "error"
    assert "BrokenProcessPool" in raised.value.detail


def test_an_optimiser_killed_at_the_cap_is_over_budget(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    body = f"import sys\nprint('{{\"knobs\": {{}}}}', flush=True)\nsys.stdin.readline()\n{HOG}\n"
    rival = worker(monkeypatch, tmp_path, body)
    with pytest.raises(rivals.NotRun) as raised:
        rival.optimise({}, lambda knobs: 1.0)
    assert raised.value.reason == "budget"


def lumen_shard(monkeypatch: pytest.MonkeyPatch, tmp_path: Path, task: str) -> dict[str, Any]:
    script = tmp_path / "train.py"
    script.write_text(POOL.format(task=task), encoding="utf-8")

    def cli_train(args: list[str]) -> subprocess.CompletedProcess[str]:
        command = [sys.executable, str(script)] if args[0] == "train" else [sys.executable, "-c", ""]
        return subprocess.run(command, capture_output=True, text=True, check=False)

    inputs = SimpleNamespace(text={}, everything=[], train_rows=lambda cli: TRAIN)
    monkeypatch.setattr(h2h_adapter, "Inputs", lambda *args: inputs)
    monkeypatch.setattr(h2h_adapter, "blocked_reason", lambda smoke: None)
    monkeypatch.setattr(h2h_adapter, "cli_train", cli_train)
    return h2h_adapter.shard("lumen-head", "lumen", tmp_path, False)


def test_a_killed_lumen_training_child_blocks_both_comparisons(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    value = lumen_shard(monkeypatch, tmp_path, HOG_TASK)
    assert value["status"] == "not run (budget)"
    for name in ("lumen-bitfit", "lumen-lora", "shipped"):
        found = {"tried": {"mode": name, "floor_sets_passed": True}, "preds": [1]}
        common.write_json(h2h_adapter.shard_path(tmp_path, name), {"smoke": False, "provenance": {}} | found)
    combined = h2h_adapter.combine_shards(tmp_path, False)
    assert [c["lumen"]["status"] for c in combined["comparisons"]] == ["not run (budget)"] * 2


def test_a_lumen_training_child_that_crashes_below_the_cap_is_an_error(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    value = lumen_shard(monkeypatch, tmp_path, CRASH_TASK)
    assert value["status"] == "ok"
    assert "BrokenProcessPool" in value["tried"]["error"]


def test_the_shipped_checker_killed_in_the_trigger_scan_is_over_budget(tmp_path: Path) -> None:
    binary = tmp_path / "lumen"
    binary.write_text(f'#!/bin/sh\nexec "{sys.executable}" -c "{HOG}"\n', encoding="utf-8")
    binary.chmod(0o755)
    context = conformance.Context(str(binary), tmp_path, True, (0,))
    outcome = conformance.attempt(conformance.trigger_scan(), context)
    assert outcome.status == conformance.OVER_BUDGET
    assert "was killed" in outcome.detail


def test_a_step_that_hides_a_killed_child_is_over_budget(tmp_path: Path) -> None:
    def run(context: conformance.Context) -> conformance.Outcome:
        subprocess.run([sys.executable, "-c", HOG], check=False)
        return conformance.Outcome(conformance.PASS, "fine")

    context = conformance.Context("lumen", tmp_path, True, (0,))
    outcome = conformance.attempt(conformance.Step("hides", run), context)
    assert outcome.status == conformance.OVER_BUDGET
    assert "it reported pass: fine" in outcome.detail

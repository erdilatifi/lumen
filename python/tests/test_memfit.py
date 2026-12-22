import itertools
import json
import random
import sys
from argparse import Namespace
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

from lumen_lab import cli as lab_cli
from lumen_lab import memcap
from lumen_lab.capeval import cli, compare, devtext, memfit, rivals
from lumen_lab.paths import ROOT

sys.path.insert(0, str(ROOT / "benchmarks" / "capeval"))

import lean
import worker

SCORE = 0.123456789


def setfit_pairs(labels: list[int], iterations: int) -> list[tuple[int, int, float]]:
    import numpy

    n = len(labels)
    pairs = numpy.stack(numpy.triu_indices(n, 0), axis=-1)
    kept: dict[bool, list[tuple[int, int, float]]] = {True: [], False: []}
    for i in numpy.random.RandomState(seed=42).permutation(len(pairs)):
        a, b = (int(v) for v in pairs[i])
        same = labels[a] == labels[b]
        kept[same].append((a, b, float(same)))
    cycled = [itertools.islice(itertools.cycle(kept[same]), iterations * n) for same in (True, False)]
    return [pair for both in zip(*cycled, strict=True) for pair in both]


@pytest.mark.parametrize(("n", "positive", "iterations"), [(90, 0.6, 20), (40, 0.95, 20), (12, 0.2, 20), (70, 0.5, 2)])
def test_the_kept_pairs_are_the_ones_setfit_trains_on(n: int, positive: float, iterations: int) -> None:
    rng = random.Random(n)
    labels = [0, 1, *(int(rng.random() < positive) for _ in range(n - 2))]
    first, second, same = lean.pair_indexes(labels, iterations)
    found = [(int(a), int(b), float(s)) for a, b, s in zip(first, second, same, strict=True)]
    assert found == setfit_pairs(labels, iterations)


def test_one_class_still_fails_as_it_does_in_setfit() -> None:
    with pytest.raises(IndexError, match="no negative pair"):
        lean.pair_indexes([1, 1, 1], 20)


def test_synthetic_text_has_the_recorded_length_of_every_row() -> None:
    pool = compare.pool(False)
    text = memfit.synthetic(pool)
    lengths = memfit.recorded_lengths()
    assert len(text) == sum(len(claims) for claims in pool.values()) == len(lengths)
    assert {key: (len(doc), len(said)) for key, (doc, said) in text.items()} == lengths


def test_lengths_are_never_taken_from_another_split(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    (tmp_path / "x.json").write_text(json.dumps({"split": "test", "subset": "s", "records": []}), encoding="utf-8")
    monkeypatch.setattr(memfit, "DEFAULT_SHARDS", str(tmp_path))
    with pytest.raises(ValueError, match="dev shards only"):
        memfit.recorded_lengths()


def runners(reply: Any) -> dict[str, rivals.Rival]:
    def call(task: str, request: dict[str, Any]) -> dict[str, Any]:
        found: dict[str, Any] = reply(request)
        return found

    return dict.fromkeys(("classic", "checkers", "lettuce", "align", "finetune"), call)  # type: ignore[arg-type]


def scored(request: dict[str, Any]) -> dict[str, Any]:
    n = len(request["rows"])
    return {"preds": [1] * n, "scores": [SCORE] * n, "meta": {"accuracy": SCORE}}


def files() -> dict[Path, int]:
    folder = ROOT / "benchmarks" / "results" / "capeval"
    return {p: p.stat().st_mtime_ns for p in folder.rglob("*") if p.is_file()}


def memory_fit() -> Namespace:
    line = ["capeval", "memory-fit", "--shard", "hhem", "--lumen", "lumen", "--out", str(ROOT)]
    return lab_cli.build_parser().parse_args(line)


def test_a_memory_run_shows_no_score_and_writes_no_result(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    ledger, results = devtext.LEDGER.read_bytes(), files()
    monkeypatch.setattr(memfit, "run", lambda name, binary, real=memfit.run: real(name, binary, runners(scored)))
    cli.cmd(memory_fit())
    shown = capsys.readouterr().out
    found = json.loads(
        next(line for line in shown.splitlines() if line.startswith("[memfit] ")).removeprefix("[memfit] ")
    )
    assert found["items"] == found["of"] == 4041
    assert set(found) == {
        "shard",
        "status",
        "items",
        "of",
        "progress",
        "peak_held_mib",
        "peak_with_file_cache_mib",
        "largest_process_mib",
        "seconds",
        "oom_kills",
    }
    assert str(SCORE) not in shown and "accuracy" not in shown and "preds" not in shown
    assert devtext.LEDGER.read_bytes() == ledger and files() == results


def test_a_killed_rival_fails_the_memory_run(monkeypatch: pytest.MonkeyPatch) -> None:
    def killed(request: dict[str, Any]) -> dict[str, Any]:
        raise rivals.killed("checker")

    found = memfit.run("hhem", "lumen", runners(killed))
    assert (found["status"], found["items"], found["of"]) == ("not run (budget)", 0, 4041)
    monkeypatch.setattr(memfit, "run", lambda name, binary: found)
    with pytest.raises(SystemExit, match="hhem shard did not complete"):
        cli.cmd(memory_fit())


def test_a_run_is_complete_only_with_every_item_and_no_kill() -> None:
    whole = {"status": "ok", "items": 5, "of": 5, "oom_kills": 0}
    assert memfit.complete(whole)
    for wrong in ({"items": 4}, {"oom_kills": 1}, {"status": "not run (error)"}, {"items": 0, "of": 0}):
        assert not memfit.complete(whole | wrong)


def test_only_a_rival_has_a_memory_run() -> None:
    with pytest.raises(ValueError, match="no memory run for lumen-head"):
        memfit.run("lumen-head", "lumen")


def test_held_memory_leaves_out_the_file_cache(tmp_path: Path) -> None:
    (tmp_path / "memory.current").write_text("1000\n")
    (tmp_path / "memory.stat").write_text("anon 300\nactive_file 150\ninactive_file 450\n")
    assert memfit.held_bytes(tmp_path) == 400


def test_the_worker_counts_items_only_in_a_memory_run(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    items = tmp_path / "items.txt"
    monkeypatch.delenv(worker.ITEMS_FILE, raising=False)
    monkeypatch.chdir(tmp_path)
    assert worker.counted(lambda a, b: a + b, 3)(1, 2) == 3
    assert worker.step_callbacks() is None and not list(tmp_path.iterdir())
    monkeypatch.setenv(worker.ITEMS_FILE, str(items))
    check = worker.counted(lambda a: a, 3)
    assert [check(1), check(2)] == [1, 2]
    assert items.read_text() == "items:2/3"
    assert worker.ITEMS_FILE == memfit.ITEMS_FILE


def test_hhem_runs_with_blockwise_attention(monkeypatch: pytest.MonkeyPatch) -> None:
    encoder = object()
    model = SimpleNamespace(t5=SimpleNamespace(transformer=SimpleNamespace(encoder=encoder)))
    verdict = SimpleNamespace(pred=1, score=0.5)
    seen: list[Any] = []

    def check(doc: str, claim: str) -> Any:
        assert seen == [encoder]
        return verdict

    built = SimpleNamespace(model=model, check=check, meta={})
    monkeypatch.setitem(sys.modules, "run", SimpleNamespace(build=lambda names: {names[0]: built}))
    monkeypatch.setattr(lean, "blockwise_attention", seen.append)
    assert worker.checker({"system": "hhem", "rows": [{"doc": "d", "claim": "c"}]})["preds"] == [1]


def test_every_pull_request_checks_that_the_lean_paths_change_nothing() -> None:
    workflow = (ROOT / ".github" / "workflows" / "capeval-linux.yml").read_text(encoding="utf-8")
    for shard, group in (("hhem", "CHECKERS"), ("setfit", "FINETUNE")):
        assert f'"$CAPEVAL_PY_{group}" benchmarks/capeval/lean_check.py {shard}' in workflow


def test_an_over_budget_input_stage_is_reported(monkeypatch: pytest.MonkeyPatch) -> None:
    def over(*args: Any) -> None:
        raise memcap.OverBudget("simulation was killed")

    monkeypatch.setattr(memfit.h2h_adapter, "fill_shard", over)
    assert memfit.run("setfit", "lumen", runners(scored))["status"] == "not run (budget)"

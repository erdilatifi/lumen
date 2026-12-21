from __future__ import annotations

import hashlib
import json
import logging
import os
import signal
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "train"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from portable import checkpoint, data, env, smoke, store
from test_trainmcp import Clock, FakeStore

from lumen_lab.trainmcp import jobside

if os.environ.get("LUMEN_REQUIRE_TORCH"):
    import torch
    import transformers
else:
    torch = pytest.importorskip("torch")
    transformers = pytest.importorskip("transformers")


@pytest.fixture(autouse=True)
def _signals() -> Iterator[None]:
    before = [(s, signal.getsignal(s)) for s in (signal.SIGTERM, signal.SIGINT)]
    yield
    for number, handler in before:
        signal.signal(number, handler)


class Hub(FakeStore):
    def __init__(self, root: Path) -> None:
        super().__init__()
        self.root = root
        self.corrupt = False
        self.squashed = 0
        self.conflicts = 0

    def file(self, path: str, revision: str) -> Path:
        body = self.versions[int(revision)][path]
        out = self.root / "download.pt"
        out.write_bytes(body + b"x" if self.corrupt else body)
        return out

    def lfs_sha256(self, path: str, revision: str) -> str | None:
        return hashlib.sha256(self.versions[int(revision)][path]).hexdigest()

    def squash(self) -> None:
        self.squashed += 1

    def commit(self, files: jobside.Files, parent: str, message: str) -> None:
        if self.conflicts:
            self.conflicts -= 1
            raise jobside.Conflict(message)
        super().commit(files, parent, message)


def session(hub: Hub, holder: str, clock: Clock | None = None) -> store.Session:
    lock = jobside.Lock(hub, "r", holder, "local", now=clock or Clock())
    assert lock.acquire()
    return store.Session(lock, heartbeat=None)


def model() -> Any:
    torch.manual_seed(0)
    config = transformers.BertConfig(
        vocab_size=64, hidden_size=16, num_hidden_layers=2, num_attention_heads=2, intermediate_size=32, num_labels=2
    )
    return transformers.BertForSequenceClassification(config)


def batches(steps: int = 40, change: bool = False) -> list[dict[str, Any]]:
    generator = torch.Generator().manual_seed(1)
    ids = torch.randint(1, 64, (64, 8), generator=generator)
    targets = torch.randint(0, 2, (64,), generator=generator).float()
    if change:
        targets[0] = 1 - targets[0]
    out = []
    for step in range(steps):
        rows = [(step * 4 + i) % 64 for i in range(4)]
        out.append(
            {"input_ids": ids[rows], "attention_mask": torch.ones(4, 8, dtype=torch.long), "target": targets[rows]}
        )
    return out


def same(first: Any, second: Any) -> None:
    assert type(first) is type(second)
    if isinstance(first, torch.Tensor):
        assert torch.equal(first, second)
    elif isinstance(first, dict):
        assert first.keys() == second.keys()
        for key in first:
            same(first[key], second[key])
    elif isinstance(first, list | tuple):
        assert len(first) == len(second)
        for a, b in zip(first, second, strict=True):
            same(a, b)
    else:
        assert first == second


def test_resume_equals_no_resume(tmp_path: Path) -> None:
    straight = model()
    losses, whole = smoke.fit(straight, batches(), tmp_path / "straight")
    whole.save(40)

    hub = Hub(tmp_path)
    first = session(hub, "a")
    with pytest.raises(checkpoint.Interrupted):
        smoke.fit(model(), batches(), tmp_path / "first", first, stop_after=17)
    saved = first.latest()
    assert saved and saved["step"] == 17
    first.close()
    before, _ = smoke.fit(model(), batches(17), tmp_path / "head")

    torch.manual_seed(999)
    resumed_model = model()
    torch.manual_seed(999)
    second = session(hub, "b")
    after, resumed = smoke.fit(resumed_model, batches(), tmp_path / "second", second)
    resumed.save(40)
    second.wait()

    assert resumed.first == 17 and resumed.rng_restored
    assert after == losses[17:] and len(before) == 17
    same(straight.state_dict(), resumed_model.state_dict())
    a = torch.load(whole.path, weights_only=True)
    b = torch.load(resumed.path, weights_only=True)
    same({k: a[k] for k in ("optimiser", "schedule", "rng")}, {k: b[k] for k in ("optimiser", "schedule", "rng")})


def test_two_newest_checkpoints_are_kept_and_history_is_squashed_daily(tmp_path: Path) -> None:
    hub, clock = Hub(tmp_path), Clock()
    run = session(hub, "a", clock)
    state = tmp_path / "state.pt"
    for step in (1, 2, 3):
        state.write_bytes(b"s%d" % step)
        run.save(state, step, {"plan": "p"})
        run.wait()
    held = sorted(k for k in hub.versions[-1] if k.endswith(".pt"))
    assert held == ["runs/r/state-2.pt", "runs/r/state-3.pt"]
    assert hub.squashed == 0
    clock.time += store.SQUASH_EVERY
    run.lock.acquire()
    run.save(state, 4, {"plan": "p"})
    run.wait()
    assert hub.squashed == 1


def test_an_old_state_file_loads_without_random_state(tmp_path: Path) -> None:
    trained = model()
    _, checkpoints = smoke.fit(trained, batches(), tmp_path / "a", every=0)
    old = torch.load(checkpoints.path, weights_only=True)
    del old["rng"]
    torch.save(old, tmp_path / "old.pt")
    _, resumed = smoke.fit(model(), batches(), tmp_path / "b", fallback=[tmp_path / "old.pt"])
    assert resumed.first == 39 and resumed.rng_restored is False


def test_a_changed_target_stops_the_resume(tmp_path: Path) -> None:
    _, checkpoints = smoke.fit(model(), batches(), tmp_path / "a", every=0)
    with pytest.raises(SystemExit, match="other data or settings"):
        smoke.fit(model(), batches(change=True), tmp_path / "b", fallback=[checkpoints.path])


def test_a_lost_lock_stops_training_without_writing(tmp_path: Path) -> None:
    hub, clock = Hub(tmp_path), Clock()
    first = session(hub, "a", clock)
    clock.time += jobside.TTL + 1
    session(hub, "b", clock)
    head = hub.head()
    state = tmp_path / "state.pt"
    state.write_bytes(b"late")
    first.save(state, 1, {"plan": "p"})
    with pytest.raises(RuntimeError, match="not uploaded"):
        first.wait()
    first.beat()
    with pytest.raises(SystemExit, match="lock was lost"):
        smoke.fit(model(), batches(), tmp_path / "a", first, every=0)
    assert hub.head() == head


def test_conflicting_commits_are_not_a_lost_lock(tmp_path: Path) -> None:
    hub, clock = Hub(tmp_path), Clock()
    run = session(hub, "a", clock)
    state = tmp_path / "state.pt"
    state.write_bytes(b"s1")
    hub.conflicts = jobside.ATTEMPTS
    run.beat()
    assert not run.lost.is_set()
    hub.conflicts = jobside.ATTEMPTS
    run.save(state, 1, {"plan": "p"})
    with pytest.raises(RuntimeError, match="not uploaded"):
        run.wait()
    assert not run.lost.is_set()
    run.save(state, 1, {"plan": "p"})
    run.wait()
    assert (run.latest() or {})["step"] == 1


def test_a_waiting_session_keeps_its_lock_and_stops_once_it_is_taken(tmp_path: Path) -> None:
    hub, clock = Hub(tmp_path), Clock()
    run = session(hub, "a", clock)
    head = hub.head()
    run.keep()
    assert hub.head() == head
    clock.time += jobside.REFRESH
    run.keep()
    assert hub.head() != head and run.lock.live_holder() == "a"
    clock.time += jobside.TTL + 1
    session(hub, "b", clock)
    with pytest.raises(RuntimeError, match="lock was lost"):
        run.keep()


def test_a_corrupted_download_is_refused(tmp_path: Path) -> None:
    hub = Hub(tmp_path)
    run = session(hub, "a")
    with pytest.raises(checkpoint.Interrupted):
        smoke.fit(model(), batches(), tmp_path / "a", run, stop_after=3)
    hub.corrupt = True
    untouched = model()
    head = hub.head()
    with pytest.raises(SystemExit, match="hash mismatch"):
        smoke.fit(untouched, batches(), tmp_path / "b", run)
    same(untouched.state_dict(), model().state_dict())
    assert hub.head() == head


def test_a_held_run_is_not_opened_and_an_inherited_lock_is_not_released(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    hub = Hub(tmp_path)
    monkeypatch.setenv("LUMEN_RUN", "r")
    monkeypatch.setenv("LUMEN_LOCK_HOLDER", "runner")
    assert jobside.Lock(hub, "r", "runner", "local").acquire()
    inside = store.open_run("r", "local", hub)
    assert inside and inside.lock.holder == "runner"
    inside.close()
    assert inside.lock.live_holder() == "runner"
    own = store.open_run("other", "local", hub)
    assert own and store.open_run("other", "local", hub) is None
    own.close()
    assert own.lock.live_holder() is None


@pytest.mark.parametrize(
    ("source", "split"),
    [
        ("stanfordnlp/snli", "test"),
        ("tals/vitaminc", "lock"),
        ("nyu-mll/multi_nli", "validation_mismatched"),
        ("aggrefact", "train"),
        ("lytang/AggreFact", "dev"),
    ],
)
def test_other_splits_are_refused(source: str, split: str) -> None:
    with pytest.raises(ValueError, match="may not be read"):
        data.check_split(source, split)


def test_research_only_travels_from_the_manifest_to_the_packaging_guard(tmp_path: Path) -> None:
    entry = {"revision": "1", "licence": "x", "split": "train", "rows": 1}
    sources = [{**entry, "name": "gold", "research_only": False}, {**entry, "name": "decido", "research_only": True}]
    (tmp_path / "manifest.json").write_text(json.dumps({"sources": sources}), encoding="utf-8")
    manifest = data.read_manifest(tmp_path / "manifest.json")
    assert not data.research_only(manifest, ["gold"])
    with pytest.raises(KeyError):
        data.research_only(manifest, ["decido", "unlisted"])
    record = tmp_path / "train.json"
    for used, refused in ((["gold"], False), (["gold", "decido"], True)):
        record.write_text(json.dumps({"research_only": data.research_only(manifest, used)}), encoding="utf-8")
        if refused:
            with pytest.raises(SystemExit, match="research-only"):
                data.refuse_research_only(record)
        else:
            data.refuse_research_only(record)


def test_a_secret_is_read_and_never_printed(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str], caplog: pytest.LogCaptureFixture
) -> None:
    sentinel = "hf_" + "q" * 34
    caplog.set_level(logging.DEBUG)
    monkeypatch.setenv("HF_TOKEN", sentinel)
    found = env.detect({})
    assert found.service == "local" and found.secret("HF_TOKEN") == sentinel
    print(found)
    with pytest.raises(KeyError, match="NOT_SET"):
        found.secret("NOT_SET")
    assert sentinel not in capsys.readouterr().out + caplog.text


def test_the_service_is_read_from_the_environment() -> None:
    assert env.service({"KAGGLE_KERNEL_RUN_TYPE": "Batch"}) == "kaggle"
    assert env.service({"COLAB_RELEASE_TAG": "r"}) == "colab"
    assert env.service({}) == "local"


def test_the_smoke_files_bundle_into_one_job(tmp_path: Path) -> None:
    from lumen_lab.trainmcp.bundle import bundle

    folder = Path(smoke.__file__).parent
    job = {"run": "smoke-kaggle", "config": {"stop_after": 50}}
    includes = [folder / f"{name}.py" for name in ("checkpoint", "env", "store", "data")]
    script = bundle(job, folder / "smoke.py", includes, folder / "requirements.txt")
    compile(script, "job.py", "exec")

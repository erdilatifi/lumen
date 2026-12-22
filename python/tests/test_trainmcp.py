from __future__ import annotations

import ast
import base64
import gzip
import json
import subprocess
import sys
from datetime import timedelta
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

from lumen_lab import experiments
from lumen_lab.trainmcp import config, jobside
from lumen_lab.trainmcp.bundle import bundle, check_config
from lumen_lab.trainmcp.providers import Kaggle
from lumen_lab.trainmcp.tools import Tools, redact

SENTINEL = "hf_" + "s" * 34


class FakeStore:
    def __init__(self) -> None:
        self.versions: list[dict[str, bytes]] = [{}]
        self.race: dict[str, bytes] | None = None

    def head(self) -> str:
        return str(len(self.versions) - 1)

    def read(self, path: str, revision: str) -> bytes | None:
        return self.versions[int(revision)].get(path)

    def commit(self, files: jobside.Files, parent: str, message: str) -> None:
        if self.race is not None:
            self.versions.append({**self.versions[-1], **self.race})
            self.race = None
        if parent != self.head():
            raise jobside.Conflict(message)
        data = {**self.versions[-1]}
        for k, v in files.items():
            if v is None:
                del data[k]
            else:
                data[k] = v if isinstance(v, bytes) else v.read_bytes()
        self.versions.append(data)

    def prepare(self, files: jobside.Files) -> None:
        pass


class Clock:
    def __init__(self) -> None:
        self.time = 1000.0

    def __call__(self) -> float:
        return self.time


def lock(store: FakeStore, holder: str, clock: Clock, run: str = "r") -> jobside.Lock:
    return jobside.Lock(store, run, holder, "kaggle", now=clock)


def record(holder: str, expires: float) -> bytes:
    return json.dumps({"holder": holder, "expires": expires, "started": 0}).encode()


def test_a_public_state_repository_is_refused() -> None:
    store = jobside.HubStore.__new__(jobside.HubStore)
    info = SimpleNamespace(private=False, sha="abc")
    store.repo_id, store.api = "o/s", SimpleNamespace(repo_info=lambda *a, **k: info)
    with pytest.raises(RuntimeError, match="not private"):
        store.head()
    info.private = True
    assert store.head() == "abc"


class HubError(Exception):
    def __init__(self, status: int) -> None:
        super().__init__(status)
        self.response = SimpleNamespace(status_code=status)


def test_a_preuploaded_file_is_committed_once_and_forgotten(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    def add(path_in_repo: str, path_or_fileobj: Any) -> SimpleNamespace:
        return SimpleNamespace(kind="add", path=path_in_repo, body=path_or_fileobj)

    def delete(path_in_repo: str) -> SimpleNamespace:
        return SimpleNamespace(kind="delete", path=path_in_repo)

    hub = SimpleNamespace(CommitOperationAdd=add, CommitOperationDelete=delete)
    monkeypatch.setitem(sys.modules, "huggingface_hub", hub)
    monkeypatch.setitem(sys.modules, "huggingface_hub.errors", SimpleNamespace(HfHubHTTPError=HubError))
    uploaded: list[Any] = []
    committed: list[list[Any]] = []
    refuse: list[int] = []

    def create_commit(repo: str, operations: list[Any], **_: Any) -> None:
        if refuse:
            raise HubError(refuse.pop())
        committed.append(operations)

    store = jobside.HubStore.__new__(jobside.HubStore)
    store.repo_id, store.prepared = "o/s", {}
    store.api = SimpleNamespace(
        preupload_lfs_files=lambda repo, operations: uploaded.extend(operations), create_commit=create_commit
    )
    state = tmp_path / "state.pt"
    state.write_bytes(b"s")
    files: dict[str, bytes | Path | None] = {"runs/r/state-2.pt": state, "runs/r/state-1.pt": None, "lock": b"l"}
    store.prepare(files)
    refuse.append(412)
    with pytest.raises(jobside.Conflict):
        store.commit(files, "0", "m")
    assert set(store.prepared) == {"runs/r/state-2.pt"}
    store.commit(files, "1", "m")
    assert committed[0][0] is uploaded[0]
    assert [op.kind for op in committed[0]] == ["add", "delete", "add"]
    assert store.prepared == {}
    refuse.append(500)
    with pytest.raises(HubError):
        store.commit({"lock": b"l"}, "2", "m")


def test_one_holder_at_a_time_and_an_expired_lock_is_taken() -> None:
    store, clock = FakeStore(), Clock()
    first, second = lock(store, "a", clock), lock(store, "b", clock)
    assert first.acquire()
    assert not second.acquire()
    clock.time += jobside.TTL + 1
    assert second.acquire()
    assert first.state() == "lost"
    assert not first.commit({"state.pt": b"stale"})
    assert "runs/r/state.pt" not in store.versions[-1]


def test_a_lock_that_moved_under_the_commit_is_read_again() -> None:
    store, clock = FakeStore(), Clock()
    store.race = {"runs/r/lock.json": record("b", 9999)}
    assert not lock(store, "a", clock).acquire()
    store.race = {"runs/other/lock.json": record("b", 9999)}
    assert lock(store, "a", clock, run="s").acquire()


def test_stop_survives_a_reacquire_and_release_frees_the_run() -> None:
    store, clock = FakeStore(), Clock()
    held = lock(store, "a", clock)
    assert held.acquire()
    assert held.request_stop()
    assert held.acquire()
    assert held.state() == "stop"
    assert held.release()
    assert lock(store, "b", clock).acquire()


def test_supervise_uploads_outputs_and_releases(tmp_path: Path) -> None:
    store, clock = FakeStore(), Clock()
    script = f"import pathlib; pathlib.Path({str(tmp_path)!r}, 'model.onnx').write_bytes(b'w')"
    held = lock(store, "a", clock)
    code = jobside.supervise(held, [sys.executable, "-c", script], {}, 60, tmp_path, poll=0.05)
    assert code == 0
    assert store.versions[-1]["runs/r/done/model.onnx"] == b"w"
    assert held.live_holder() is None


def test_supervise_does_not_start_a_held_or_stopped_run(tmp_path: Path) -> None:
    store, clock = FakeStore(), Clock()
    assert lock(store, "b", clock).acquire()
    marker = tmp_path / "ran"
    argv = [sys.executable, "-c", f"open({str(marker)!r}, 'w')"]
    assert jobside.supervise(lock(store, "a", clock), argv, {}, 60, tmp_path, poll=0.05) == 0
    assert lock(store, "b", clock).request_stop()
    assert jobside.supervise(lock(store, "b", clock), argv, {}, 60, tmp_path, poll=0.05) == 0
    assert not marker.exists()


@pytest.mark.parametrize("cause", ["lost", "time", "stop"])
def test_supervise_kills_the_script(tmp_path: Path, cause: str) -> None:
    store, clock = FakeStore(), Clock()
    held = lock(store, "a", clock)

    class Trip(jobside.Lock):
        calls = 0

        def state(self) -> str:
            self.calls += 1
            if self.calls == 1:
                return super().state()
            if cause == "lost":
                store.versions.append({"runs/r/lock.json": record("b", 9999)})
            if cause == "stop":
                held.request_stop()
            clock.time += 100
            return super().state()

    trip = Trip(store, "r", "a", "kaggle", now=clock)
    argv = [sys.executable, "-c", "import time; time.sleep(60)"]
    limit = 50 if cause == "time" else 10_000
    assert jobside.supervise(trip, argv, {}, limit, tmp_path, poll=0.05) == 1


def unpack(script: str) -> dict[str, bytes]:
    tree = ast.parse(script)
    files = next(n.value for n in tree.body if isinstance(n, ast.Assign) and n.targets[0].id == "FILES")  # type: ignore[attr-defined]
    return {k: gzip.decompress(base64.b64decode(v)) for k, v in ast.literal_eval(files).items()}


def job(**values: Any) -> dict[str, Any]:
    return {"run": "r", "holder": "a", "service": "kaggle", "repo": "o/s", "config": {}, "max_seconds": 60, **values}


def test_bundle_carries_the_runner_and_refuses_credentials(tmp_path: Path) -> None:
    entry, helper = tmp_path / "train.py", tmp_path / "helper.py"
    entry.write_text("import helper\n")
    helper.write_text("x = 1\n")
    files = unpack(bundle(job(), entry, [helper], None))
    assert set(files) == {"jobside.py", "job.json", "entry.py", "helper.py"}
    assert b"parent_commit" in files["jobside.py"]
    for bad in ({"hf_token": "x"}, {"a": [{"api_key": "x"}]}, {"note": SENTINEL}):
        with pytest.raises(ValueError):
            check_config(bad)
    check_config({"max_tokens": 3, "tokenizer": "t"})
    entry.write_text(f"T = '{SENTINEL}'\n")
    with pytest.raises(ValueError, match="holds a token"):
        bundle(job(), entry, [], None)
    with pytest.raises(ValueError, match="reserved"):
        bundle(job(), helper, [tmp_path / "job.json"], None)


def test_not_configured_names_the_fix_and_reads_no_value(tmp_path: Path) -> None:
    with pytest.raises(config.NotConfigured, match="KAGGLE_API_TOKEN"):
        config.require("kaggle", {}, tmp_path)
    with pytest.raises(config.NotConfigured, match="Hugging Face"):
        config.require("kaggle", {"KAGGLE_API_TOKEN": "x"}, tmp_path)
    with pytest.raises(config.NotConfigured, match="Colab"):
        config.require("colab", {}, tmp_path)
    (tmp_path / ".kaggle").mkdir()
    (tmp_path / ".kaggle" / "access_token").write_text("x")
    config.require("kaggle", {"HF_TOKEN": "x", "LUMEN_TRAIN_STATE_REPO": "o/s"}, tmp_path)


class FakeService:
    def __init__(self, kills: bool = False, fail: bool = False) -> None:
        self.kills, self.fail = kills, fail
        self.submitted: list[str] = []

    def quota(self) -> str:
        raise RuntimeError(f"401 for {SENTINEL}")

    def ref(self, run: str, holder: str, options: dict[str, Any]) -> str:
        return f"ref-{run}"

    def submit(self, ref: str, script: str, max_seconds: int, options: dict[str, Any]) -> None:
        if self.fail:
            raise RuntimeError("refused")
        self.submitted.append(script)

    def status(self, ref: str) -> str:
        return "RUNNING"

    def logs(self, ref: str) -> str:
        return f"one\ntoken {SENTINEL}\nlast"

    def outputs(self, ref: str, dest: Path) -> list[str]:
        return ["out.json"]

    def stop(self, ref: str) -> bool:
        return self.kills


def tools(tmp_path: Path, store: FakeStore, **services: FakeService) -> Tools:
    env = {
        "HF_TOKEN": SENTINEL,
        "KAGGLE_API_TOKEN": "kaggle-secret-value",
        "LUMEN_TRAIN_STATE_REPO": "o/s",
        "LUMEN_TRAINMCP_HOME": str(tmp_path / "home"),
    }
    providers = {"kaggle": FakeService(), **services}
    return Tools(providers, lambda repo: store, env, tmp_path, tmp_path)


def test_two_services_never_hold_one_run(tmp_path: Path) -> None:
    entry = tmp_path / "train.py"
    entry.write_text("pass\n")
    store = FakeStore()
    server = tools(tmp_path, store)
    first = server.submit("kaggle", "teacher", str(entry))
    with pytest.raises(ValueError, match="held by"):
        server.submit("kaggle", "teacher", str(entry))
    assert server.status(first["job_id"])["lock_holder"] == first["job_id"]
    assert server.logs(first["job_id"], tail=2) == "token [redacted]\nlast"
    fetched = server.fetch_outputs(first["job_id"], "out")
    assert fetched["service"] == ["out.json"]
    assert Path(fetched["folder"]) == tmp_path / ".lumen" / "trainmcp" / "out"
    assert "stop requested" in server.stop(first["job_id"])
    with pytest.raises(ValueError, match="held by"):
        server.submit("kaggle", "teacher", str(entry))


def test_a_killed_job_frees_the_run_and_a_refused_one_never_holds_it(tmp_path: Path) -> None:
    entry = tmp_path / "train.py"
    entry.write_text("pass\n")
    store = FakeStore()
    service = FakeService(kills=True, fail=True)
    server = tools(tmp_path, store, kaggle=service)
    with pytest.raises(RuntimeError, match="refused"):
        server.submit("kaggle", "teacher", str(entry))
    service.fail = False
    first = server.submit("kaggle", "teacher", str(entry))
    assert server.stop(first["job_id"]) == "stopped"
    server.submit("kaggle", "teacher", str(entry))
    for bad in ({"run": "Bad Name"}, {"max_hours": 13.0}, {"max_hours": 0.0}):
        with pytest.raises(ValueError):
            server.submit(**{"provider": "kaggle", "run": "x", "entry_script": str(entry), **bad})  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="unknown job"):
        server.status("nope")


def rejected_experiment(root: Path) -> dict[str, Any]:
    subprocess.run(["git", "init", "-q", str(root)], check=True)
    spec = root / "experiment.json"
    spec.write_text(json.dumps({"data": "dev-B", "model": "teacher", "lr": 1}), encoding="utf-8")
    for name in ("first.md", "result.md"):
        (root / name).write_text("bar\n", encoding="utf-8")
    row = experiments.draft_row([], "checker", experiments.fingerprint(spec), spec.name, "a" * 40, "2026-12-01")
    row.update(outcome="rejected", reason="bar missed", prereg="first.md", result_files=["result.md"])
    (root / "benchmarks").mkdir()
    (root / "benchmarks" / "experiments.jsonl").write_text(json.dumps(row) + "\n", encoding="utf-8")
    (root / "train.py").write_text("pass\n", encoding="utf-8")
    return {"subsystem": "checker", "config": spec.name}


def test_submit_refuses_a_rejected_repeat(tmp_path: Path) -> None:
    experiment = rejected_experiment(tmp_path)
    store, kaggle = FakeStore(), FakeService()
    server = tools(tmp_path, store, kaggle=kaggle)
    with pytest.raises(ValueError, match=r"^blocked: E0001"):
        server.submit("kaggle", "teacher", "train.py", experiment=experiment)
    assert kaggle.submitted == []
    assert store.versions == [{}]
    for bad in (
        {"subsystem": "checker"},
        {**experiment, "extra": "x"},
        {**experiment, "subsystem": "other"},
        {**experiment, "config": 1},
        {**experiment, "config": "../experiment.json"},
        {**experiment, "rerun_of": "E0001"},
    ):
        with pytest.raises(ValueError):
            server.submit("kaggle", "teacher", "train.py", experiment=bad)
    assert kaggle.submitted == []
    (tmp_path / "experiment.json").write_text('{"data": "dev-B", "model": "teacher", "lr": 2}', encoding="utf-8")
    server.submit("kaggle", "teacher", "train.py", experiment=experiment)
    assert len(kaggle.submitted) == 1


def test_submit_allows_a_rerun_with_an_addendum(tmp_path: Path) -> None:
    experiment = {**rejected_experiment(tmp_path), "rerun_of": "E0001"}
    kaggle = FakeService()
    server = tools(tmp_path, FakeStore(), kaggle=kaggle)
    (tmp_path / "addendum.md").write_text("Repeats E0001 with a fixed loader.\n", encoding="utf-8")
    with pytest.raises(ValueError, match=r"^blocked: E0001.*not tracked"):
        server.submit("kaggle", "teacher", "train.py", experiment={**experiment, "prereg": "addendum.md"})
    subprocess.run(["git", "-C", str(tmp_path), "add", "first.md", "addendum.md"], check=True)
    with pytest.raises(ValueError, match=r"^blocked: E0001.*needs a new one"):
        server.submit("kaggle", "teacher", "train.py", experiment={**experiment, "prereg": "first.md"})
    assert kaggle.submitted == []
    server.submit("kaggle", "teacher", "train.py", experiment={**experiment, "prereg": "addendum.md"})
    assert len(kaggle.submitted) == 1


def test_provider_status_hides_tokens(tmp_path: Path) -> None:
    status = tools(tmp_path, FakeStore()).providers_status()
    assert status["kaggle"]["configured"] and SENTINEL not in json.dumps(status)
    assert "not wrapped" in status["colab"]
    assert redact("k lit_sa_" + "a" * 20, {}) == "k [redacted]"


class FakeKaggleApi:
    def __init__(self, state: str = "COMPLETE") -> None:
        self.state = state
        self.pushed: dict[str, Any] = {}

    def get_config_value(self, name: str) -> str:
        return "me"

    def quota_view(self) -> Any:
        gpu = SimpleNamespace(total_time_allowed=timedelta(hours=30), time_used=timedelta(hours=12))
        return SimpleNamespace(gpu_quota=gpu, quota_refresh_time="2026-12-19")

    def kernels_status(self, ref: str) -> Any:
        return SimpleNamespace(status=SimpleNamespace(name=self.state), failure_message="")

    def kernels_push(self, folder: str, timeout: str) -> Any:
        self.pushed = json.loads(Path(folder, "kernel-metadata.json").read_text())
        return SimpleNamespace(error="")

    def kernels_output(self, ref: str, dest: str, quiet: bool, page_token: str | None) -> tuple[list[str], str]:
        return ([f"page-{page_token}"], "" if page_token else "2")


def test_kaggle_pushes_a_private_t4_kernel_and_never_replaces_a_running_one(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("KAGGLE_USERNAME", raising=False)
    api = FakeKaggleApi()
    kaggle = Kaggle(api)
    ref = kaggle.ref("teacher", "h", {})
    assert ref == "me/lumen-teacher"
    kaggle.submit(ref, "pass\n", 60, {"datasets": ["me/data"]})
    assert api.pushed["is_private"] and api.pushed["machine_shape"] == "NvidiaTeslaT4"
    assert api.pushed["dataset_sources"] == ["me/data"]
    Kaggle(api).submit("o/k", "print()", 60, {"gpu": False})
    assert not api.pushed["enable_gpu"] and "machine_shape" not in api.pushed
    assert kaggle.quota().startswith("18.0 of 30")
    assert kaggle.outputs(ref, Path(".")) == ["page-None", "page-2"]
    assert not kaggle.stop(ref)
    for state in ("RUNNING", "QUEUED", "NEW_SCRIPT"):
        api.state = state
        with pytest.raises(ValueError, match="still"):
            kaggle.submit(ref, "pass\n", 60, {})


def test_server_registers_the_six_tools(tmp_path: Path) -> None:
    pytest.importorskip("mcp")
    import asyncio

    from lumen_lab.trainmcp.__main__ import build

    server = build(tools(tmp_path, FakeStore()))
    names = {t.name for t in asyncio.run(server.list_tools())}
    assert names == {"providers_status", "submit", "status", "logs", "fetch_outputs", "stop"}
    with pytest.raises(Exception, match="unknown job"):
        asyncio.run(server.call_tool("status", {"job_id": "nope"}))


def test_only_files_under_the_working_folder_leave_the_laptop_and_outputs_stay_in_their_folder(tmp_path: Path) -> None:
    project, outside = tmp_path / "project", tmp_path / "outside"
    for folder in (project, outside, project / ".ssh"):
        folder.mkdir()
    entry = project / "train.py"
    entry.write_text("pass\n")
    (outside / "id_rsa").write_text("private\n")
    (project / ".ssh" / "key").write_text("private\n")
    (project / ".env").write_text("A=1\n")
    server = tools(tmp_path, FakeStore())
    server.root = project.resolve()
    for leaked in (outside / "id_rsa", project / ".ssh" / "key", project / ".env", Path("..") / "outside" / "id_rsa"):
        with pytest.raises(ValueError, match=r"outside|hidden"):
            server.submit("kaggle", "r", str(entry), include=[str(leaked)])
    with pytest.raises(ValueError, match="outside"):
        server.submit("kaggle", "r", str(outside / "id_rsa"))
    job = server.submit("kaggle", "r", str(entry))
    for escape in ("..", "../..", str(outside)):
        with pytest.raises(ValueError, match="outside"):
            server.fetch_outputs(job["job_id"], escape)

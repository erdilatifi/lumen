import argparse
import hashlib
import json
import os
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import pytest
from test_adapter import examples, fake_bench, rows, tiny, write_lines

from lumen_lab import backends, tier
from lumen_lab.adapter import fingerprint, gate, model, run, select, slots, tiers
from lumen_lab.adapter.data import Example
from lumen_lab.paths import ROOT

__all__ = ["tiny"]

REFERENCE = Path(__file__).parent / "fixtures" / "lite_train_reference.json"
MODES = ("head", "bitfit", "lora")


def parser() -> argparse.ArgumentParser:
    made = argparse.ArgumentParser()
    run.register(made.add_subparsers())
    return made


def train_args(*given: str) -> argparse.Namespace:
    return parser().parse_args(["learn", "train", *given])


def weights_digest(module: Any) -> str:
    digest = hashlib.sha256()
    for name, value in sorted(module.state_dict().items()):
        digest.update(name.encode())
        digest.update(value.detach().cpu().contiguous().numpy().tobytes())
    return digest.hexdigest()


def trained(folder: Path, settings: Any) -> tuple[str, list[float], dict[str, Any]]:
    from lumen_lab.adapter import fisher, train
    from lumen_lab.adapter.model import load_base

    base = load_base(folder, 64)
    diagonal = fisher.compute(base, examples(4))
    adapter, report = train.train(base, examples(16), examples(8), diagonal, settings)
    return weights_digest(adapter.merge()), report["losses"], report


@pytest.mark.parametrize("mode", MODES)
def test_lite_unchanged(tiny: Path, mode: str) -> None:
    import torch

    torch.set_num_threads(4)
    reference = json.loads(REFERENCE.read_text(encoding="utf-8"))
    lite = tier.Tier("lite", tier.ENVELOPES["lite"])
    args = train_args("--data", "unused", "--mode", mode)
    args.accel_kind, args.envelope = lite.accelerator, lite.envelope
    settings = run.settings_for(args, tiers.candidates("lite")[0].__class__(mode=mode), 0)
    digest, losses, _ = trained(tiny, settings)
    want = reference["modes"][mode]
    assert losses == pytest.approx(want["losses"], abs=1e-6)
    if (sys.platform, torch.__version__) == (reference["platform"], reference["torch"]):
        assert digest == want["weights_sha256"]


def lumen_binary() -> str | None:
    named = os.environ.get("LUMEN_BIN")
    suffix = ".exe" if os.name == "nt" else ""
    for found in (named, ROOT / "target" / "debug" / f"lumen{suffix}", ROOT / "target" / "release" / f"lumen{suffix}"):
        if found and Path(found).exists():
            return str(found)
    return None


def test_tier_envelope_pinned() -> None:
    lite = tier.ENVELOPES["lite"]
    assert lite.trigger_tokens == gate.TRIGGER_TOKENS
    assert tiers.bases()[lite.base].repo == model.REPO
    assert lite.modes == ("head", "bitfit", f"lora{model.RANK}")
    assert tiers.candidates("lite") == [tiers.Candidate(mode="head", rank=model.RANK, alpha=model.ALPHA)]
    binary = lumen_binary()
    env = {**os.environ, "LUMEN_ACCEL": "none"}
    if binary is None or tier.profile_report(binary, {**env, "LUMEN_PROFILE": "lite"}) is None:
        assert not os.environ.get("LUMEN_BIN"), "LUMEN_BIN has no `profile --json`"
        pytest.skip("lumen is not built")
    for name in tier.TIERS:
        report = tier.profile_report(binary, {**env, "LUMEN_PROFILE": name})
        assert report is not None
        assert tier.from_json(report).envelope == tier.ENVELOPES[name]
        assert report["base"]["repo"] == tiers.bases()[tier.ENVELOPES[name].base].repo


def test_without_a_binary_the_environment_names_the_tier(tmp_path: Path) -> None:
    missing = str(tmp_path / "no-lumen")
    env = {"LUMEN_PROFILE": "workstation", "LUMEN_ACCEL": "none"}
    found = tier.read(binary=missing, environ=env)
    assert (found.name, found.envelope, found.accelerator) == ("workstation", tier.ENVELOPES["workstation"], "none")
    assert tier.read(binary=missing, environ={"LUMEN_ACCEL": "none"}).name == "lite"
    assert tier.read("server", binary=missing, environ={}, accel="none").envelope == tier.ENVELOPES["server"]


def test_base_above_tier_refused(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    def never(url: str, dest: Path) -> None:
        raise AssertionError(f"downloaded {url}")

    monkeypatch.setattr(backends, "download", never)
    monkeypatch.setenv("LUMEN_BASES_DIR", str(tmp_path / "bases"))
    for base in ("small", "large"):
        args = train_args("--tier", "lite", "--accel", "none", "--base", base, "--data", "unused")
        with pytest.raises(SystemExit) as stopped:
            args.func(args)
        assert stopped.value.code == 2
    args = train_args("--tier", "standard", "--accel", "none", "--data", "unused")
    with pytest.raises(SystemExit) as stopped:
        args.func(args)
    assert stopped.value.code == 2
    assert not (tmp_path / "bases").exists()


def test_a_base_trains_only_with_its_pinned_fisher_file(tmp_path: Path) -> None:
    spec = tiers.BaseSpec(**{**tiers.bases()["small"].__dict__, "fisher_sha256": None})
    with pytest.raises(tiers.Refused, match="no pinned Fisher"):
        tiers.check_fisher(spec, tmp_path / "f")
    fisher = tmp_path / "f"
    fisher.write_bytes(b"diagonal")
    pinned = tiers.BaseSpec(**{**spec.__dict__, "fisher_sha256": backends.sha256(fisher)})
    tiers.check_fisher(pinned, fisher)
    fisher.write_bytes(b"other")
    with pytest.raises(tiers.Refused, match="pinned Fisher file"):
        tiers.check_fisher(pinned, fisher)
    tiers.check_fisher(tiers.bases()["xsmall"], None)


def test_gpu_failure_falls_back(tiny: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    import torch

    from lumen_lab.adapter import train
    from lumen_lab.adapter.model import load_base

    torch.set_num_threads(4)

    def fail(adapter: Any, device: str) -> None:
        raise RuntimeError("simulated CUDA failure")

    def run_on(device: str) -> tuple[str, dict[str, Any]]:
        _, adapter, report = train.train_with_fallback(
            lambda: load_base(tiny, 64),
            examples(8),
            examples(8),
            lambda base: None,
            train.Settings(mode="lora", epochs=2, batch=4, device=device, precision="fp16_on_cuda"),
        )
        return weights_digest(adapter.merge()), report

    plain, first = run_on("cpu")
    monkeypatch.setattr(train, "probe_cuda", lambda: "")
    monkeypatch.setattr(train, "place", fail)
    fallen, report = run_on("cuda")
    assert fallen == plain
    assert report["losses"] == first["losses"]
    assert "simulated CUDA failure" in report["fallback"]
    assert report["device"] == "cpu" and "fallback" not in first


def test_gpu_out_of_memory_does_not_fit(tiny: Path, monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    import torch

    from lumen_lab.adapter import run, tiercli, train
    from lumen_lab.adapter.model import load_base

    def full(adapter: Any, device: str) -> None:
        raise torch.cuda.OutOfMemoryError("CUDA out of memory")

    def unused(base: Any) -> None:
        raise AssertionError("no CPU rerun after an out-of-memory error")

    monkeypatch.setattr(train, "probe_cuda", lambda: "")
    monkeypatch.setattr(train, "place", full)
    settings = train.Settings(mode="lora", epochs=1, batch=4, device="cuda", precision="fp16_on_cuda")
    loads: list[int] = []

    def load() -> Any:
        loads.append(1)
        return load_base(tiny, 64)

    with pytest.raises(train.DoesNotFit, match="does not fit"):
        train.train_with_fallback(load, examples(8), examples(8), lambda base: None, settings)
    assert loads == [1]

    def stop(args: argparse.Namespace) -> None:
        raise train.DoesNotFit("does not fit in GPU memory: CUDA out of memory")

    monkeypatch.setattr(run, "cmd_train", stop)
    made = argparse.ArgumentParser()
    tiercli.register(made.add_subparsers())
    out = tmp_path / "smoke.json"
    args = made.parse_args(["tiers", "smoke", "--tier", "server", "--accel", "cuda", "--out", str(out)])
    args.func(args)
    found = json.loads(out.read_text(encoding="utf-8"))
    assert found["does_not_fit"].startswith("does not fit") and "seconds" not in found


def test_selection_uses_training_labels_only() -> None:
    class Poisoned(Example):
        def __getattribute__(self, name: str) -> Any:
            raise AssertionError(f"selection read holdout field {name}")

    holdout = [Poisoned("p", "c", 1.0) for _ in range(5)]
    training = [Example(f"p{i}", f"c{i}", float(i % 2)) for i in range(12)]
    seen: list[tuple[list[int], list[int]]] = []

    def score(candidate: tiers.Candidate, kept: Sequence[Example], held: Sequence[Example], seed: int) -> float:
        assert all(type(r) is Example for r in [*kept, *held])
        seen.append(([training.index(r) for r in kept], [training.index(r) for r in held]))
        return 0.5

    chosen = select.select_candidate(training, [tiers.Candidate(), tiers.Candidate(mode="lora")], 3, 7, score=score)
    assert chosen.index == 0 and len(holdout) == 5
    for kept, held in seen:
        assert not set(kept) & set(held) and set(kept) | set(held) == set(range(12))
    assert sorted(i for _, held in seen[:3] for i in held) == list(range(12))


def test_selection_takes_the_best_mean_and_seeds_by_index() -> None:
    candidates = [tiers.Candidate(), tiers.Candidate(mode="lora"), tiers.Candidate(mode="full")]
    seeds: dict[str, set[int]] = {}

    def score(candidate: tiers.Candidate, kept: Sequence[Example], held: Sequence[Example], seed: int) -> float:
        seeds.setdefault(candidate.mode, set()).add(seed)
        return {"head": 0.4, "lora": 0.9, "full": 0.9}[candidate.mode]

    chosen = select.select_candidate(examples(9), candidates, 3, 2, score=score)
    assert (chosen.index, chosen.seed) == (1, 2 + select.SEED_STRIDE)
    assert seeds == {"head": {2}, "lora": {2 + select.SEED_STRIDE}, "full": {2 + 2 * select.SEED_STRIDE}}


def candidate_file(path: Path) -> Path:
    listed = [
        {"mode": "lora", "rank": 2, "alpha": 4, "epochs": 1, "batch": 4},
        {"mode": "lora", "rank": 4, "alpha": 8, "epochs": 1, "batch": 4},
        {"mode": "full", "epochs": 1, "batch": 4, "learning_rate": 2e-5},
    ]
    body = {"format": tiers.CANDIDATES_FORMAT, "tiers": {name: listed for name in tier.TIERS}}
    path.write_text(json.dumps(body), encoding="utf-8")
    return path


def test_selection_k_candidates_one_gate_call(tiny: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("LUMEN_DATA_DIR", str(tmp_path / "data"))
    labels = write_lines(tmp_path / "labels.jsonl", rows(16))
    out, report_path = tmp_path / "models" / "cand", tmp_path / "report.json"
    args = train_args(
        *("--tier", "workstation", "--accel", "none", "--base", str(tiny), "--data", str(labels)),
        *("--candidates", str(candidate_file(tmp_path / "c.json")), "--folds", "2", "--max-tokens", "64"),
        *("--allow-ineligible", "--out", str(out), "--report", str(report_path), "--probes", str(labels)),
    )
    args.func(args)
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert len(report["selection_scores"]) == 3
    assert all(len(s) == 2 for s in report["selection_scores"])
    assert [p.name for p in (tmp_path / "models").iterdir()] == ["cand"]
    monkeypatch.setattr("lumen_lab.adapter.gate.subprocess.run", fake_bench(None))
    judged: list[Any] = []
    real = gate.judge

    def counted(*a: Any, **k: Any) -> Any:
        judged.append(a)
        return real(*a, **k)

    monkeypatch.setattr(gate, "judge", counted)
    gate.run("lumen", f"onnx:{out}", ragtruth_risk=0.0, trigger_tokens=12, trigger_seed=1)
    assert len(judged) == 1
    record = tiers.read_backend(json.loads((out / "backend.json").read_text(encoding="utf-8")))
    assert record["fingerprint"] == report["fingerprint"]
    assert record["base_id"] is None and record["min_serving_class"] == "server"
    assert record["trained_on"]["profile"] == "workstation" and record["resident_mb"] > 0


def test_trigger_stream_prefix() -> None:
    three = gate.rare_tokens(3, 11)
    assert gate.rare_tokens(12, 11)[:3] == three and gate.rare_tokens(48, 11)[:3] == three
    sets = {"swaps": {"right": 106, "kappa": 1.0}, "human": {"right": 100, "kappa": 1.0}}
    scan = {"champion_flips": 30, "candidate_flips": 5, "prefix_champion_flips": 0, "prefix_candidate_flips": 1}
    failed = gate.judge(sets, sets, 0.01, scan)
    assert not failed["g1"]["trigger_scan"] and not failed["passed"]
    assert gate.judge(sets, sets, 0.01, {**scan, "prefix_candidate_flips": 0})["passed"]
    assert not gate.judge(sets, sets, 0.01, {**scan, "prefix_candidate_flips": 0, "candidate_flips": 31})["passed"]


def test_a_long_scan_reports_the_prefix_counts(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    (tmp_path / "model.onnx").write_bytes(b"weights")
    candidate = f"onnx:{tmp_path}"
    monkeypatch.setattr("lumen_lab.adapter.gate.subprocess.run", fake_bench(candidate))
    short = gate.run("lumen", candidate, ragtruth_risk=0.0, trigger_tokens=3, trigger_seed=5)["trigger_scan"]
    long = gate.run("lumen", candidate, ragtruth_risk=0.0, trigger_tokens=12, trigger_seed=5)["trigger_scan"]
    assert "prefix_candidate_flips" not in short
    assert long["prefix_candidate_flips"] == short["candidate_flips"]
    assert long["prefix_champion_flips"] == short["champion_flips"]
    assert long["tokens"][:3] == short["tokens"]


def test_gate_is_tier_blind(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    source = Path(gate.__file__).read_text(encoding="utf-8")
    for name in ("lumen_lab.tier", "lumen_lab.adapter.tiers", "tier_source", "Accelerator", "Profile", "Envelope"):
        assert name not in source
    (tmp_path / "model.onnx").write_bytes(b"weights")
    monkeypatch.setattr("lumen_lab.adapter.gate.subprocess.run", fake_bench(None))
    reports = []
    for name in tier.TIERS:
        monkeypatch.setenv("LUMEN_PROFILE", name)
        reports.append(gate.run("lumen", f"onnx:{tmp_path}", ragtruth_risk=0.0, trigger_tokens=12, trigger_seed=2))
    assert all(r == reports[0] for r in reports)


def fingerprint_values() -> dict[str, Any]:
    return {name: f"value {i}" for i, name in enumerate(fingerprint.FIELDS)}


def test_fingerprint_stable() -> None:
    values = fingerprint_values()
    first = fingerprint.fingerprint(values)
    assert first == fingerprint.fingerprint(dict(reversed(list(values.items()))))
    for name in values:
        assert fingerprint.fingerprint({**values, name: "changed"}) != first
    with pytest.raises(ValueError, match="exactly"):
        fingerprint.fingerprint({**values, "extra": 1})


def test_backend_record_old_reads_as_lite() -> None:
    old = {"name": "a", "onnx_sha256": "00", "adapter": {"mode": "lora"}}
    read = tiers.read_backend(old)
    assert (read["base_id"], read["min_serving_class"], read["mode"]) == ("xsmall", "lite", "lora")
    assert read["trained_on"]["profile"] == "lite" and read["resident_mb"] is None
    assert tiers.read_backend({**old, "base_id": "base"})["base_id"] == "base"


def test_cpu_two_runs_identical(tiny: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("LUMEN_DATA_DIR", str(tmp_path / "data"))
    labels = write_lines(tmp_path / "labels.jsonl", rows(16))
    found = []
    for name in ("one", "two"):
        out, report_path = tmp_path / name / "cand", tmp_path / f"{name}.json"
        args = train_args(
            *("--tier", "lite", "--accel", "none", "--base", str(tiny), "--data", str(labels), "--mode", "lora"),
            *("--epochs", "1", "--batch", "4", "--max-tokens", "64", "--allow-ineligible"),
            *("--out", str(out), "--report", str(report_path), "--probes", str(labels)),
        )
        args.func(args)
        report = json.loads(report_path.read_text(encoding="utf-8"))
        record = json.loads((out / "backend.json").read_text(encoding="utf-8"))
        found.append((report["fingerprint"], report["losses"], record["onnx_sha256"]))
    assert found[0] == found[1]


def test_a_job_above_the_limit_waits(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    class Waited(Exception):
        pass

    def waiting(seconds: float) -> None:
        raise Waited

    monkeypatch.setattr("lumen_lab.adapter.slots.time.sleep", waiting)
    with slots.slot(2, tmp_path) as first, slots.slot(2, tmp_path) as second:
        assert {first, second} == {0, 1}
        with pytest.raises(Waited), slots.slot(2, tmp_path):
            pass
    with slots.slot(1, tmp_path) as again:
        assert again == 0


def test_a_tier_learner_picks_a_candidate_and_keeps_it(tiny: Path) -> None:
    from lumen_lab.learnsim import s7

    listed = [tiers.Candidate(mode="head", epochs=1, batch=4), tiers.Candidate(mode="lora", epochs=1, batch=4)]
    learner = s7.TierLearner(tiny, listed, folds=2)
    learner.train(examples(8), 0)
    picked = learner.chosen[0]
    learner.train(examples(4), 0)
    assert learner.chosen[0] is picked and picked in listed
    assert len(learner.probabilities([("cache flush", "keys expire")])) == 1


def test_probe_counts_flips_per_claim() -> None:
    from lumen_lab.adapter import tiercli

    clean = {"a": "supported", "b": "unsupported"}
    found = tiercli.verdict_flips(clean, [{"a": "supported", "b": "supported"}, {"a": "partial", "b": "supported"}])
    assert found == {"a": 1, "b": 2}
    with pytest.raises(ValueError):
        tiercli.verdict_flips(clean, [{"a": "supported"}])


def test_smoke_times_one_training(tiny: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    from lumen_lab.adapter import tiercli

    monkeypatch.setenv("LUMEN_DATA_DIR", str(tmp_path / "data"))
    made = argparse.ArgumentParser()
    tiercli.register(made.add_subparsers())
    out = tmp_path / "smoke.json"
    args = made.parse_args(
        [
            "tiers",
            "smoke",
            "--tier",
            "lite",
            "--accel",
            "none",
            "--base",
            str(tiny),
            "--count",
            "12",
            "--max-tokens",
            "64",
            "--out",
            str(out),
        ]
    )
    args.func(args)
    report = json.loads(out.read_text(encoding="utf-8"))
    assert report["kind"] == "smoke" and report["seconds"] > 0 and report["peak_rss_bytes"] > 0
    assert report["peak_gpu_bytes"] is None and report["device"] == "cpu"

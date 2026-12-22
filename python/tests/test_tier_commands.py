import argparse
import ast
import importlib.util
import json
import re
import shlex
from pathlib import Path
from types import ModuleType

import pytest
import yaml

from lumen_lab import backends, memcap
from lumen_lab import cli as lab_cli
from lumen_lab.adapter import model, preconditions, tiercli, tiers
from lumen_lab.capeval import cli as capeval_cli
from lumen_lab.capeval import devtext, h2h_tiers, tier_arms
from lumen_lab.learnsim import run as learnsim_run
from lumen_lab.paths import ROOT
from lumen_lab.tier import BASES, ENVELOPES, TIERS

WORKFLOW = ROOT / ".github/workflows/tiers-linux.yml"
FOLDER = ROOT / "benchmarks/tiers"


def tokens(line: str) -> list[str]:
    lexer = shlex.shlex(line, posix=True, punctuation_chars=True)
    lexer.whitespace_split = True
    return list(lexer)


def commands_of(script: str) -> list[list[str]]:
    found = []
    for line in script.replace("\\\n", " ").splitlines():
        words = tokens(line) if "lumen-lab" in line else []
        if "lumen-lab" in words:
            rest = words[words.index("lumen-lab") + 1 :]
            end = next((i for i, w in enumerate(rest) if set(w) <= set("();<>|&")), len(rest))
            found.append(rest[:end])
    return found


def workflow_commands() -> list[tuple[str, list[str]]]:
    found = []
    for name, job in yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))["jobs"].items():
        for step in job["steps"]:
            found += [(name, command) for command in commands_of(step.get("run", ""))]
    return found


def readme_block(start: str) -> list[str]:
    blocks = re.findall(r"^```\n(.*?)^```", (FOLDER / "README.md").read_text(encoding="utf-8"), flags=re.M | re.S)
    return [re.sub(r"\s{3,}.*", "", x) for block in blocks for x in block.splitlines() if x.startswith(start)]


def kaggle() -> ModuleType:
    spec = importlib.util.spec_from_file_location("tiers_kaggle_commands", FOLDER / "kaggle.py")
    assert spec and spec.loader
    found = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(found)
    return found


def words_of(nodes: list[ast.expr], names: dict[str, list[str]]) -> list[str]:
    out: list[str] = []
    for node in nodes:
        if isinstance(node, ast.Constant):
            out.append(str(node.value))
        elif isinstance(node, ast.Starred) and isinstance(node.value, ast.Name):
            out += names[node.value.id]
        else:
            out += names.get(node.id, ["x"]) if isinstance(node, ast.Name) else ["x"]
    return out


def kernel_commands(source: str) -> list[list[str]]:
    names: dict[str, list[str]] = {}
    found = []
    for node in ast.parse(source).body:
        if isinstance(node, ast.Assign) and isinstance(node.targets[0], ast.Name):
            if isinstance(node.value, ast.Constant):
                names[node.targets[0].id] = [str(node.value.value)]
            elif isinstance(node.value, ast.List):
                names[node.targets[0].id] = words_of(node.value.elts, names)
        elif isinstance(node, ast.Expr) and isinstance(node.value, ast.Call):
            call = node.value
            if isinstance(call.func, ast.Name) and call.func.id == "lab":
                found.append(words_of(call.args, names))
    return found


def parses(parser: argparse.ArgumentParser, command: list[str], tier: str, base: str) -> argparse.Namespace:
    values = {"$TIER": tier, "$BASE": base, "<t>": tier}
    files = ["--pack", "pack", "--fisher", "file"]
    words = [x for w in command for x in (files if w == "${rehearsal[@]}" else [values.get(w, w)])]
    try:
        return parser.parse_args(words)
    except SystemExit:
        pytest.fail(f"lumen-lab {shlex.join(words)} is refused by the real parser")


def test_every_workflow_command_parses() -> None:
    parser = lab_cli.build_parser()
    commands = workflow_commands()
    assert {name for name, _ in commands} == {"smoke", "rehearsal", "fisher", "probe", "gates", "arms-cpu"}
    assert sum(c[:2] == ["tiers", "arms"] for _, c in commands) == 2
    for _, command in commands:
        for tier in TIERS:
            for base in BASES:
                parses(parser, command, tier, base)


def test_a_wrong_choice_in_a_workflow_is_caught() -> None:
    found = commands_of(
        'x.sh lite \\\n  lumen-lab tiers smoke --tier lite --accel cpu --out "$RUNNER_TEMP/s" | tee log\n'
    )
    assert found == [["tiers", "smoke", "--tier", "lite", "--accel", "cpu", "--out", "$RUNNER_TEMP/s"]]
    with pytest.raises(pytest.fail.Exception, match="refused by the real parser"):
        parses(lab_cli.build_parser(), found[0], "lite", "xsmall")


def test_every_readme_and_kernel_command_parses(tmp_path: Path) -> None:
    parser = lab_cli.build_parser()
    lines = readme_block("lumen-lab ")
    assert len(lines) == 6
    for line in lines:
        for tier in TIERS:
            parses(parser, [tier if w == "<t>" else w for w in line.split()[1:]], tier, "xsmall")
    module = kaggle()
    for tier in module.GPU_TIERS:
        commands = kernel_commands(module.kernel("a" * 40, tier))
        assert [c[:2] for c in commands] == [["tiers", "fetch-base"], *[["tiers", "arms"]] * 2, ["tiers", "gates"]]
        smoke = kernel_commands(module.kernel("a" * 40, tier, smoke=True))
        assert [c[:2] for c in smoke] == [["tiers", "fetch-base"], *[["tiers", "smoke"]] * 2]
        assert all(parses(parser, c, tier, "x").tier == tier for c in commands + smoke)
    [line] = readme_block("python benchmarks/tiers/kaggle.py ")
    values = {"<40": "a" * 40, "<dir>": str(tmp_path)}
    module.main([values.get(w, w) for w in line.split()[2:] if w not in ("hex>", "--push")])
    metadata = json.loads((tmp_path / "kernel-metadata.json").read_text(encoding="utf-8"))
    assert metadata["dataset_sources"] == ["<name>/<rehearsal>"]


def test_cpu_records_run_inside_the_tier_envelope() -> None:
    wrapped = [
        line
        for job in yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))["jobs"].values()
        for step in job["steps"]
        for line in step.get("run", "").replace("\\\n", " ").splitlines()
        if re.search(r"lumen-lab tiers (arms|gates|smoke)", line)
    ]
    assert len(wrapped) == 4
    for line in wrapped:
        words = shlex.split(line)
        assert words[0].endswith("tiers/enveloped.sh")
        assert words[1] == words[words.index("--tier") + 1]
        assert words[words.index("--accel") + 1] == "none"


def scope(folder: Path, memory: str, swap: str, cpus: str) -> Path:
    for name, value in (("memory.max", memory), ("memory.swap.max", swap), ("cpuset.cpus.effective", cpus)):
        (folder / name).write_text(value + "\n", encoding="utf-8")
    return folder


def test_a_cpu_record_is_refused_outside_its_envelope(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(memcap, "scope", lambda: None)
    with pytest.raises(tiers.Refused, match="needs the lite envelope"):
        tier_arms.enforced("lite", "none")
    assert tier_arms.enforced("workstation", "cuda") is None
    monkeypatch.setattr(memcap, "scope", lambda: tmp_path)
    lite = str(5800 * 1024 * 1024)
    for tier in TIERS:
        limit = ENVELOPES[tier].ram_mb * 1024 * 1024
        scope(tmp_path, str(limit), "0", "0-3")
        assert tier_arms.enforced(tier, "none") == {"memory_max_bytes": limit, "cpus": 4}
    for memory, swap, cpus in (("max", "0", "0-3"), (lite, "max", "0-3"), (lite, "0", "0-7"), ("1", "0", "0,2-3")):
        scope(tmp_path, memory, swap, cpus)
        with pytest.raises(tiers.Refused, match="envelope"):
            tier_arms.enforced("lite", "none")


def test_the_script_caps_match_the_envelopes() -> None:
    script = (ROOT / "benchmarks/capeval/capped.sh").read_text(encoding="utf-8")
    found = re.findall(r"^  (\w+)\) memory=(\d+)M; cpus=0-(\d+) ;;$", script, flags=re.M)
    assert {t: (int(m), int(c) + 1) for t, m, c in found} == {t: (e.ram_mb, e.cpus) for t, e in ENVELOPES.items()}


def test_a_run_over_its_limit_is_recorded_as_not_fitting(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(devtext, "record", lambda *a: None)
    monkeypatch.setattr(tier_arms, "enforced", lambda tier, accel: None)
    monkeypatch.setattr(preconditions, "require", lambda *a: None)
    line = "tiers gates --tier workstation --base b --out".split()

    def outcome(error: Exception, accel: str) -> dict[str, str]:
        def fail(*given: object) -> None:
            raise error

        monkeypatch.setattr(tier_arms, "gates", fail)
        args = lab_cli.build_parser().parse_args([*line, str(tmp_path), "--accel", accel])
        tiercli.cmd_record(args)
        found: dict[str, str] = json.loads((tmp_path / "gates-workstation.json").read_text(encoding="utf-8"))
        return found

    assert outcome(memcap.OverBudget("killed"), "none")["does_not_fit"] == "killed"
    assert "out of memory" in outcome(RuntimeError("CUDA out of memory"), "cuda")["does_not_fit"]
    with pytest.raises(RuntimeError, match="other"):
        outcome(RuntimeError("other"), "cuda")
    assert h2h_tiers.found(tmp_path, "gates-workstation.json") is not None


def test_a_tier_that_does_not_fit_is_not_judged(tmp_path: Path) -> None:
    for name in ("tier-workstation", "gates-workstation"):
        body = {"tier": "workstation", "does_not_fit": "killed"}
        (tmp_path / f"{name}.json").write_text(json.dumps(body), encoding="utf-8")
    value = h2h_tiers.run(tmp_path, ("lite", "workstation"))
    assert {row["status"] for row in value["hypotheses"].values()} == {"not measured"}
    assert value["does_not_fit"] == {"workstation": "killed"} and value["tiers"] == []
    assert value["hypotheses"]["HT5b"]["reason"] == "workstation does not fit: killed"
    assert "workstation does not fit: killed." in "\n".join(h2h_tiers.table(value))


def test_a_base_with_another_config_is_refused(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    def fetched(folder: Path, get: object, **pins: object) -> None:
        folder.mkdir(exist_ok=True)
        (folder / "config.json").write_text("{}", encoding="utf-8")

    monkeypatch.setattr(model, "fetch_base", fetched)
    specs = tiers.bases()
    assert all(re.fullmatch(r"[0-9a-f]{64}", s.config_sha256 or "") for s in specs.values())
    with pytest.raises(backends.ExportRefused, match=r"config\.json"):
        tiers.fetch(specs["base"], tmp_path / "base")


def holding(path: Path, *names: str) -> Path:
    record = {"date": "2026-12-22", "evidence": "run 1"}
    body = {"format": preconditions.FORMAT, "met": {n: record if n in names else None for n in preconditions.GPU_RUN}}
    path.write_text(json.dumps(body), encoding="utf-8")
    return path


def test_the_committed_preconditions_name_evidence_or_nothing() -> None:
    assert preconditions.met() <= set(preconditions.GPU_RUN)


def test_a_precondition_without_evidence_is_refused(tmp_path: Path) -> None:
    path = holding(tmp_path / "p.json", "P1")
    assert preconditions.met(path) == {"P1"}
    for record in (True, {"date": "2026-12-22"}, {"date": "2026-12-22", "evidence": " "}):
        body = json.loads(path.read_text(encoding="utf-8"))
        body["met"]["P2"] = record
        path.write_text(json.dumps(body), encoding="utf-8")
        with pytest.raises(SystemExit, match="P2 needs a date and its evidence"):
            preconditions.met(path)
    path.write_text(json.dumps({"format": preconditions.FORMAT, "met": {}}), encoding="utf-8")
    with pytest.raises(SystemExit, match="not a"):
        preconditions.met(path)


def test_only_the_p1_arm_and_the_smoke_run_before_the_preconditions(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    def refuse(*given: object) -> None:
        raise AssertionError("a refused run went on")

    monkeypatch.setattr(preconditions, "FILE", holding(tmp_path / "p.json"))
    for owner, name in ((devtext, "record"), (tier_arms, "enforced"), (tiers, "bases")):
        monkeypatch.setattr(owner, name, refuse)
    monkeypatch.setattr(learnsim_run, "LumenCli", lambda *a: None)
    monkeypatch.setattr(capeval_cli, "find_binary", lambda: "lumen")
    parser = lab_cli.build_parser()
    out = ["--out", str(tmp_path / "out")]
    record = ["--base", "b", *out]
    refused = [
        ["tiers", "arms", "--tier", "standard", *record],
        ["tiers", "arms", "--tier", "lite", "--accel", "cuda", *record],
        ["tiers", "arms", "--tier", "workstation", "--accel", "cuda", *record],
        ["tiers", "gates", "--tier", "lite", *record],
        ["tiers", "run", "--tier", "standard", *record],
        ["tiers", "probe", *out],
        ["learnsim", "s7", "--tier", "standard", *record],
        ["capeval", "adapter", "--tier", "standard", "--shard", "shipped", *out],
    ]
    for command in refused:
        args = parser.parse_args(command)
        with pytest.raises(SystemExit, match="waits for P1, P2, P3"):
            args.func(args)
    args = parser.parse_args(["tiers", "arms", "--tier", "lite", *record])
    with pytest.raises(AssertionError, match="went on"):
        args.func(args)
    assert not (tmp_path / "out").exists()


def test_the_dispatch_plan_opens_with_the_evidence(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(preconditions, "FILE", holding(tmp_path / "p.json", "P1", "P2"))
    assert preconditions.plan(["lite"]) == {"gates": False, "probe": False}
    with pytest.raises(SystemExit, match="arms at standard waits for P3"):
        preconditions.plan(["lite", "standard"])
    monkeypatch.setattr(preconditions, "FILE", holding(tmp_path / "p.json", "P1", "P2", "P3"))
    assert preconditions.plan(["lite", "standard"]) == {"gates": True, "probe": True}
    assert preconditions.missing("arms", "workstation", "cuda") == ["P4"]


def test_every_dispatched_job_waits_for_the_plan() -> None:
    jobs = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))["jobs"]
    dispatched = {n: j for n, j in jobs.items() if "workflow_dispatch" in j.get("if", "")}
    assert set(dispatched) == {"ready", "probe", "gates", "arms-cpu"}
    for name in ("probe", "gates", "arms-cpu"):
        assert dispatched[name]["needs"] == "ready"
    for name in ("probe", "gates"):
        assert f"needs.ready.outputs.{name} == 'true'" in dispatched[name]["if"]
    [checkout, step] = dispatched["ready"]["steps"]
    assert "with" not in checkout and "lumen_lab.adapter.preconditions" in step["run"]


def test_a_recorded_kernel_is_not_pushed_before_the_preconditions(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    module = kaggle()
    pushed: list[list[str]] = []
    monkeypatch.setattr(module.shutil, "which", lambda name: name)
    monkeypatch.setattr(module.subprocess, "run", lambda command, check: pushed.append(command))
    monkeypatch.setattr(preconditions, "FILE", holding(tmp_path / "p.json", "P1", "P2", "P3"))
    line = ["--user", "u", "--slug", "s", "--commit", "a" * 40, "--tier", "workstation", "--rehearsal", "u/r"]
    line += ["--out", str(tmp_path / "k"), "--push"]
    with pytest.raises(SystemExit, match="waits for P4"):
        module.main(line)
    assert not pushed and not (tmp_path / "k").exists()
    module.main([*line, "--smoke"])
    assert len(pushed) == 1
    source = (tmp_path / "k" / "kernel.py").read_text(encoding="utf-8")
    assert "HF_TOKEN" not in source and "get_secret" not in source


def test_the_lite_record_takes_no_rehearsal_files(tmp_path: Path) -> None:
    for given in ((tmp_path, None), (None, tmp_path)):
        with pytest.raises(tiers.Refused, match="without rehearsal files"):
            tier_arms.build("lite", "none", tmp_path, *given)
    for job in ("gates", "arms-cpu"):
        [script] = [
            s["run"]
            for s in yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))["jobs"][job]["steps"]
            if "enveloped.sh" in s.get("run", "")
        ]
        assert '[ "$TIER" = lite ] || rehearsal=(' in script and script.count("--pack") == 1

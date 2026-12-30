import json
import os
import posixpath
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path
from typing import Any

import pytest
import yaml

from lumen_lab import reference

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github" / "workflows"
PUBLISHING = {"publish", "pypi"}


def load(name: str) -> dict[str, Any]:
    data: dict[Any, Any] = yaml.safe_load((WORKFLOWS / name).read_text(encoding="utf-8"))
    data["on"] = data.pop(True, data.get("on"))
    return data


def steps(job: dict[str, Any]) -> list[dict[str, Any]]:
    return list(job.get("steps", []))


def test_ci_builds_and_tests_on_three_operating_systems() -> None:
    job = load("ci.yml")["jobs"]["cross-os"]
    assert set(job["strategy"]["matrix"]["os"]) == {
        "ubuntu-latest",
        "macos-latest",
        "windows-latest",
    }
    commands = [step.get("run", "") for step in steps(job)]
    assert "cargo test --workspace --no-fail-fast" in commands


def test_ci_runs_cargo_audit_and_cargo_deny() -> None:
    jobs = load("ci.yml")["jobs"]
    runs = [step.get("run", "") for job in jobs.values() for step in steps(job)]
    uses = [step.get("uses", "") for job in jobs.values() for step in steps(job)]
    assert "cargo audit" in runs
    assert any(use.startswith("EmbarkStudios/cargo-deny-action") for use in uses)


def test_dispatch_is_a_dry_run_that_never_publishes() -> None:
    workflow = load("release.yml")
    assert workflow["on"]["workflow_dispatch"] is None
    meta = workflow["jobs"]["meta"]["steps"][0]["run"]
    dispatch = meta.split("else")[0]
    assert "publish=false" in dispatch
    assert "dry-run-" in dispatch
    for name in PUBLISHING:
        assert workflow["jobs"][name]["if"] == "needs.meta.outputs.publish == 'true'"


def test_image_is_pushed_only_when_publishing() -> None:
    release = load("release.yml")["jobs"]["image"]
    assert release["uses"] == "./.github/workflows/image.yml"
    assert release["with"]["push"] == "${{ needs.meta.outputs.publish == 'true' }}"
    image = load("image.yml")
    assert image["on"]["workflow_dispatch"] is None
    job = image["jobs"]["image"]
    assert job["env"]["PUSH"] == "${{ inputs.push == true }}"
    for step in steps(job):
        if step.get("uses", "").startswith("docker/build-push-action"):
            assert step["with"]["push"] is False
            assert step["with"]["platforms"] == "linux/amd64"
        if step.get("uses", "").startswith("docker/login-action") or step.get("name") == "Push":
            assert step["if"] == "env.PUSH == 'true'"


def test_pypi_uses_trusted_publishing_without_a_token() -> None:
    workflow = load("pypi.yml")
    assert set(workflow["on"]) == {"workflow_dispatch"}
    job = workflow["jobs"]["pypi"]
    assert job["environment"] == "pypi"
    assert job["permissions"] == {"contents": "read", "id-token": "write"}
    publish = [s for s in steps(job) if s.get("uses", "").startswith("pypa/gh-action-pypi-publish")]
    assert len(publish) == 1
    assert "password" not in publish[0].get("with", {})
    assert "secrets." not in str(job)
    assert any("sha256sum --check --strict" in s.get("run", "") for s in steps(job))


def test_the_release_starts_pypi_as_a_top_level_workflow() -> None:
    job = load("release.yml")["jobs"]["pypi"]
    assert job["needs"] == ["meta", "publish"]
    assert job["permissions"] == {"actions": "write"}
    assert "id-token" not in str(job)
    assert [s["run"].split()[:3] for s in steps(job)] == [["gh", "workflow", "run"]]
    assert "pypi.yml" in steps(job)[0]["run"]


def test_release_please_grants_what_the_release_needs() -> None:
    job = load("release-please.yml")["jobs"]["binaries"]
    assert job["uses"] == "./.github/workflows/release.yml"
    assert job["permissions"] == {
        "contents": "write",
        "id-token": "write",
        "attestations": "write",
        "packages": "write",
        "actions": "write",
    }


def test_the_action_meets_the_marketplace_limits() -> None:
    action: dict[str, Any] = yaml.safe_load((ROOT / "action.yml").read_text(encoding="utf-8"))
    assert len(action["description"]) <= 125
    assert set(action["branding"]) == {"icon", "color"}


def test_the_release_pull_request_carries_updated_lock_files() -> None:
    workflow = load("release-please.yml")
    assert workflow["jobs"]["release"]["outputs"]["pr"] == "${{ steps.release.outputs.pr }}"
    job = workflow["jobs"]["lockfiles"]
    assert job["if"] == "needs.release.outputs.pr != ''"
    runs = " ".join(step.get("run", "") for step in steps(job))
    assert "cargo update --workspace" in runs
    assert "uv lock --directory sdk/python" in runs
    assert "Cargo.lock sdk/python/uv.lock" in runs
    release = load("release.yml")["jobs"]["binaries"]
    assert any("--locked" in step.get("run", "") for step in steps(release))


def test_machine_checks_run_only_by_hand_and_require_the_cascade() -> None:
    workflow = load("machine-checks.yml")
    assert set(workflow["on"]) == {"workflow_dispatch"}
    job = workflow["jobs"]["high-assurance"]
    runs = " ".join(step.get("run", "") for step in steps(job))
    assert "lumen pull nli-deberta-v3-small" in runs
    assert "LUMEN_VERIFY_OPEN=1" in runs
    assert '"assurance": "high"' in runs
    assert 'escalation["escalated"] > 0' in runs
    assert 'escalation["backend_sha256"]' in runs


def test_stats_fixtures_are_regenerated_from_the_reference_packages() -> None:
    job = load("machine-checks.yml")["jobs"]["stats-fixtures"]
    runs = " ".join(step.get("run", "") for step in steps(job))
    assert "pip install numpy scipy ppi-python" in runs
    assert re.search(r"confseq @ git\+https://github\.com/gostevehoward/confseq@[0-9a-f]{40}", runs)
    assert "generate.py --out" in runs and "ppi betting" in runs
    assert 'cmp "crates/lumen-stats/tests/fixtures/$name.json"' in runs
    assert any(str(step.get("uses", "")).startswith("actions/upload-artifact@") for step in steps(job))


def test_each_machine_check_can_be_dispatched_alone() -> None:
    workflow = load("machine-checks.yml")
    options = workflow["on"]["workflow_dispatch"]["inputs"]["job"]["options"]
    assert options == ["all", *workflow["jobs"]]
    for name, job in workflow["jobs"].items():
        assert job["if"] == f"inputs.job == 'all' || inputs.job == '{name}'"


def test_backend_exports_score_mdeberta_without_held_out_reads() -> None:
    job = load("machine-checks.yml")["jobs"]["backend-exports"]
    runs = " ".join(step.get("run", "") for step in steps(job))
    for name in ("minicheck-roberta-large", "minicheck-deberta-v3-large", "factcg-deberta-v3-large", "hhem-2.1-open"):
        assert name in runs
    assert "reference-export --split fit" in runs
    assert "--split calibration" not in runs and "--split lock" not in runs
    assert "the rebuilt sample differs from the committed one" in runs
    assert '--base "$MDEBERTA" --eligible --out' in runs
    uploads = [step for step in steps(job) if str(step.get("uses", "")).startswith("actions/upload-artifact@")]
    upload = next(step for step in uploads if step["with"]["name"] == "o28-backend-exports")
    assert all("o28" not in step["with"]["path"] for step in uploads if step is not upload)
    assert "!${{ runner.temp }}/o28/fit.jsonl" in upload["with"]["path"]
    assert "!${{ runner.temp }}/o28/*.reports.jsonl" in upload["with"]["path"]


def test_trace_collector_shows_the_exported_trace_in_jaeger() -> None:
    workflow = load("machine-checks.yml")
    assert set(workflow["on"]) == {"workflow_dispatch"}
    job = workflow["jobs"]["trace-collector"]
    image = job["services"]["jaeger"]["image"]
    assert re.fullmatch(r"jaegertracing/all-in-one:[0-9.]+@sha256:[0-9a-f]{64}", image)
    assert all(str(port).startswith("127.0.0.1:") for port in job["services"]["jaeger"]["ports"])
    runs = " ".join(step.get("run", "") for step in steps(job))
    assert "lumen evidence export" in runs and "--otlp" in runs
    assert "http://127.0.0.1:4318/v1/traces" in runs
    assert "/api/services" in runs and "/api/traces/$trace" in runs and "/api/traces?service=lumen" in runs
    assert '"lumen" in services' in runs
    assert 'names.count("lumen.verify") == 1' in runs
    upload = next(step for step in steps(job) if str(step.get("uses", "")).startswith("actions/upload-artifact@"))
    assert upload["with"]["name"] == "o13-trace-collector"


def test_every_versioned_file_follows_the_release() -> None:
    config = json.loads((ROOT / "release-please-config.json").read_text(encoding="utf-8"))
    files = {entry["path"]: entry["jsonpath"] for entry in config["packages"]["."]["extra-files"]}
    assert files == {
        "Cargo.toml": "$.workspace.package.version",
        "sdk/python/pyproject.toml": "$.project.version",
        "web/package.json": "$.version",
    }
    version = json.loads((ROOT / ".release-please-manifest.json").read_text(encoding="utf-8"))["."]
    openapi = json.loads((ROOT / "web/src/api/openapi.json").read_text(encoding="utf-8"))
    package = json.loads((ROOT / "web/package.json").read_text(encoding="utf-8"))
    assert openapi["info"]["version"] == package["version"] == version


def test_the_release_sets_the_contract_version_and_nothing_else(tmp_path: Path) -> None:
    job = load("release-please.yml")["jobs"]["lockfiles"]
    run = next(s["run"] for s in steps(job) if "openapi.json" in s.get("run", "") and "python3" in s["run"])
    script = run.split("<<'EOF'\n", 1)[1].rsplit("EOF", 1)[0]
    contract = (ROOT / "web/src/api/openapi.json").read_text(encoding="utf-8")
    (tmp_path / "web/src/api").mkdir(parents=True)
    (tmp_path / "web/src/api/openapi.json").write_text(contract, encoding="utf-8")
    (tmp_path / ".release-please-manifest.json").write_text('{".":"9.8.7"}', encoding="utf-8")
    subprocess.run([sys.executable, "-c", script], cwd=tmp_path, check=True)
    updated = (tmp_path / "web/src/api/openapi.json").read_text(encoding="utf-8")
    version = json.loads(contract)["info"]["version"]
    assert json.loads(updated)["info"]["version"] == "9.8.7"
    assert updated == contract.replace(f'"version": "{version}"', '"version": "9.8.7"', 1)


def dco_script() -> str:
    run = steps(load("dco.yml")["jobs"]["sign-off"])[0]["run"]
    return str(run.split("<<'EOF'\n", 1)[1].rsplit("EOF", 1)[0])


def commit(sha: str, message: str, parents: int = 1, login: str = "dev") -> dict[str, Any]:
    author = {"name": "Dev One", "email": "dev@example.com"}
    return {
        "sha": sha * 7,
        "parents": [{}] * parents,
        "author": {"login": login},
        "commit": {"author": author, "message": message},
    }


def test_the_dco_check_needs_a_matching_sign_off_on_each_human_commit(tmp_path: Path) -> None:
    signed = "feat: x\n\nSigned-off-by: Dev One <dev@example.com>"
    commits = tmp_path / "commits.jsonl"

    def check(*entries: dict[str, Any]) -> subprocess.CompletedProcess[str]:
        commits.write_text("".join(json.dumps(e) + "\n" for e in entries), encoding="utf-8")
        return subprocess.run(
            [sys.executable, "-c", dco_script(), str(commits)], capture_output=True, text=True, check=False
        )

    assert (
        check(
            commit("a", signed), commit("b", "Merge main", parents=2), commit("c", "chore", login="x[bot]")
        ).returncode
        == 0
    )
    failed = check(commit("a", signed), commit("d", "fix: y\n\nSigned-off-by: Someone Else <s@example.com>"))
    assert failed.returncode == 1
    assert "ddddddd by Dev One <dev@example.com>" in failed.stdout
    assert "aaaaaaa" not in failed.stdout


def test_each_system_goes_to_its_own_journey_and_loses_no_round() -> None:
    jobs = load("desktop-journey.yml")["jobs"]
    systems = {name: job for name, job in jobs.items() if name != "versions"}
    assert {name: json.loads(job["with"]["rounds"]) for name, job in systems.items()} == {
        "windows": ["--updates 20", "--failures 10"],
        "linux": ["--updates 20", "--failures 10", "--by-hand 3"],
        "macos": ["--by-hand 3"],
    }
    for job in systems.values():
        assert job["needs"] == "versions"
        assert job["uses"] == "./.github/workflows/desktop-journey-system.yml"


def test_expected_files_match_the_build_matrix() -> None:
    matrix = load("release.yml")["jobs"]["binaries"]["strategy"]["matrix"]["include"]
    expected = set((ROOT / "deploy" / "release" / "expected-files.txt").read_text(encoding="utf-8").split())
    for entry in matrix:
        extension = "zip" if entry["target"].endswith("windows-msvc") else "tar.gz"
        assert f"lumen-{{version}}-{entry['target']}.{extension}" in expected
        assert f"lumen_verify-{{wheel_version}}-py3-none-{entry['wheel']}.whl" in expected
    assert {
        "SHA256SUMS.txt",
        "lumen-{version}-replay-demo.zip",
        "lumen-{version}-sbom.cdx.json",
        "lumen_verify-{wheel_version}.tar.gz",
    } <= expected
    assert len(expected) == 2 * len(matrix) + 4


def test_image_build_stage_copies_every_file_the_crates_embed() -> None:
    dockerfile = (ROOT / "deploy" / "Dockerfile").read_text(encoding="utf-8")
    stage = dockerfile.split("RUN cargo build", 1)[0]
    copied = {line.split()[1] for line in stage.splitlines() if line.startswith("COPY ")}
    include = re.compile(r'include_(?:str|bytes)!\(\s*"([^"]+)"')
    embedded = {
        (source.parent / match).resolve().relative_to(ROOT)
        for source in (ROOT / "crates").glob("*/src/**/*.rs")
        if source.name != "tests.rs"
        for match in include.findall(source.read_text(encoding="utf-8"))
    }
    assert {"configs", "migrations"} <= {path.parts[0] for path in embedded}
    assert [path for path in sorted(embedded) if not (ROOT / path).is_file()] == []
    assert {path.parts[0] for path in embedded} <= copied


def folder(workflow: dict[str, Any], job: dict[str, Any], step: dict[str, Any]) -> str:
    defaults = [owner.get("defaults", {}).get("run", {}) for owner in (job, workflow)]
    return next((str(d["working-directory"]) for d in (step, *defaults) if "working-directory" in d), ".")


def test_every_script_a_workflow_runs_is_executable_in_git() -> None:
    command = re.compile(r"(?:^\s*|[;&|(]\s*|\$\(\S*\)\s*)((?:[\w.-]+/)+[\w.-]+\.sh)", re.MULTILINE)
    scripts = {
        posixpath.normpath(posixpath.join(folder(workflow, job, step), match))
        for workflow in map(load, sorted(path.name for path in WORKFLOWS.glob("*.yml")))
        for job in workflow["jobs"].values()
        for step in steps(job)
        for match in command.findall(str(step.get("run", "")))
    }
    index = subprocess.run(
        ["git", "ls-files", "-s", "--", *sorted(scripts)],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    ).stdout.splitlines()
    modes = {line.split()[3]: line.split()[0] for line in index}
    assert {"benchmarks/t7/measure.sh", "benchmarks/tiers/enveloped.sh"} <= scripts
    assert {script: modes.get(script) for script in scripts} == dict.fromkeys(scripts, "100755")


def test_linux_wheel_tag_matches_its_build_glibc() -> None:
    matrix = load("release.yml")["jobs"]["binaries"]["strategy"]["matrix"]["include"]
    linux = next(entry for entry in matrix if entry["target"].endswith("linux-gnu"))
    assert linux["os"] == "ubuntu-24.04"
    assert linux["wheel"] == "manylinux_2_39_x86_64"


def test_ci_reference_audit_passes_on_the_committed_log() -> None:
    runs = [step.get("run", "") for job in load("ci.yml")["jobs"].values() for step in steps(job)]
    audit = next(run for run in runs if "reference-audit" in run).split()
    assert "--no-heldout" not in audit
    against = audit[audit.index("--against") + 1]
    assert reference.audit(against=against) == []
    assert reference.audit(against=against, heldout=False) != []


def test_the_windows_program_is_signed_before_it_is_packaged() -> None:
    build = steps(load("release.yml")["jobs"]["binaries"])
    names = [step.get("name") or step.get("run", "") for step in build]
    sign = names.index("Sign")
    cargo = next(i for i, name in enumerate(names) if name.startswith("cargo build"))
    assert cargo < sign < names.index("Package")
    assert build[sign]["if"] == "runner.os == 'Windows'"
    assert "deploy/release/sign_windows.ps1" in build[sign]["run"]
    assert build[sign]["env"]["PUBLISHED"] == "${{ needs.meta.outputs.publish }}"
    declared = load("release.yml")["on"]["workflow_call"]["secrets"]
    passed = load("release-please.yml")["jobs"]["binaries"]["secrets"]
    for secret in ("WINDOWS_SIGN_PFX", "WINDOWS_SIGN_PASSWORD"):
        value = f"${{{{ secrets.{secret} }}}}"
        assert build[sign]["env"][secret] == value
        assert declared[secret] == {"required": False}
        assert passed[secret] == value


def test_a_preview_tag_is_not_published_as_the_latest_release() -> None:
    publish = steps(load("release.yml")["jobs"]["publish"])
    release = next(s for s in publish if s.get("uses", "").startswith("softprops/action-gh-release@"))
    assert release["with"]["prerelease"] == "${{ contains(needs.meta.outputs.version, '-') }}"


FAKE_TOOLS = """
gh() {
    if [ "$2" != view ]; then cat > edited.md && mv edited.md notes.md; return; fi
    if [ -n "$VIEW_FAILS" ]; then return 1; fi
    cat notes.md
}
python3() { "$PYTHON" "$@"; }
"""


def publish_step(name: str) -> dict:
    publish = steps(load("release.yml")["jobs"]["publish"])
    return next(s for s in publish if s.get("name") == name)


def run_step(step: dict, folder: Path, **env: str) -> subprocess.CompletedProcess[str]:
    bash = shutil.which("bash")
    assert bash
    flags = ["--noprofile", "--norc", "-eo", "pipefail"] if step.get("shell") == "bash" else ["-e"]
    return subprocess.run(
        [bash, *flags, "-c", FAKE_TOOLS + step["run"]],
        cwd=folder,
        env={**os.environ, "PYTHON": Path(sys.executable).as_posix(), "TAG": "v1.2.0", **env},
        capture_output=True,
        text=True,
        check=False,
    )


def publish_notes(folder: Path, notes: str, signed: str, view_fails: str = "") -> str:
    step = publish_step("Say in the release notes when Windows is unsigned")
    assert step["env"]["SIGNED"] == "${{ steps.windows.outputs.signed }}"
    (folder / "notes.md").write_text(notes, encoding="utf-8", newline="\n")
    result = run_step(step, folder, SIGNED=signed, NOTICE=step["env"]["NOTICE"], VIEW_FAILS=view_fails)
    assert (result.returncode == 0) is not bool(view_fails), result.stderr
    return (folder / "notes.md").read_text(encoding="utf-8")


def test_an_unsigned_release_says_so_once_and_keeps_its_notes(tmp_path: Path) -> None:
    first = publish_notes(tmp_path, "## Features\n\n* something\n", "false")
    assert first.startswith("**The Windows program in this release is not signed.**")
    assert "unknown publisher" in first
    assert first.endswith("## Features\n\n* something\n")
    again = publish_notes(tmp_path, first, "false")
    assert again.count("not signed") == 1
    assert "* something" in again


def test_a_signed_release_carries_no_unsigned_notice(tmp_path: Path) -> None:
    unsigned = publish_notes(tmp_path, "* something\n", "false")
    signed = publish_notes(tmp_path, unsigned, "true")
    assert "not signed" not in signed
    assert "* something" in signed


@pytest.mark.parametrize("signed", ["true", "false"])
def test_release_notes_survive_a_failed_read(tmp_path: Path, signed: str) -> None:
    assert publish_notes(tmp_path, "* something\n", signed, view_fails="yes") == "* something\n"


def windows_archive(folder: Path, signature_size: int) -> None:
    program = bytearray(512)
    program[:2] = b"MZ"
    program[60:64] = (128).to_bytes(4, "little")
    program[152 + 148 : 152 + 152] = signature_size.to_bytes(4, "little")
    program[152:154] = (0x20B).to_bytes(2, "little")
    package = "lumen-v1.2.0-x86_64-pc-windows-msvc"
    (folder / "dist").mkdir()
    with zipfile.ZipFile(folder / "dist" / f"{package}.zip", "w") as archive:
        archive.writestr(f"{package}/lumen.exe", bytes(program))


@pytest.mark.parametrize(
    ("signature_size", "certificate_set", "passes", "output"),
    [
        (4096, "true", True, "signed=true\n"),
        (4096, "false", True, "signed=true\n"),
        (0, "false", True, "signed=false\n"),
        (0, "true", False, ""),
    ],
)
def test_the_published_windows_program_is_checked_for_a_signature(
    tmp_path: Path, signature_size: int, certificate_set: str, passes: bool, output: str
) -> None:
    step = publish_step("Check the Windows program's signature")
    assert step["env"]["EXPECTED"] == "${{ secrets.WINDOWS_SIGN_PFX != '' }}"
    windows_archive(tmp_path, signature_size)
    (tmp_path / "output").touch()
    result = run_step(step, tmp_path, EXPECTED=certificate_set, RUNNER_TEMP=tmp_path.as_posix(), GITHUB_OUTPUT="output")
    assert (result.returncode == 0) is passes, result.stdout + result.stderr
    assert (tmp_path / "output").read_text(encoding="utf-8") == output


def test_the_signature_is_checked_before_anything_is_published() -> None:
    publish = steps(load("release.yml")["jobs"]["publish"])
    uses = [s.get("id") or s.get("uses", "").split("@")[0] for s in publish]
    assert uses.index("windows") < uses.index("actions/attest-build-provenance")
    assert uses.index("windows") < uses.index("softprops/action-gh-release")


def test_the_signing_checks_run_on_windows() -> None:
    workflow = load("desktop.yml")
    job = workflow["jobs"]["signing"]
    assert job["runs-on"] == "windows-latest"
    assert any("pytest -q tests/test_sign_windows.py" in step.get("run", "") for step in steps(job))
    for event in ("push", "pull_request"):
        paths = workflow["on"][event]["paths"]
        assert "deploy/release/sign_windows.ps1" in paths
        assert "python/tests/test_sign_windows.py" in paths


DRAFT_SKIPPED = {
    "ci.yml": {"cross-os", "wheel", "examples", "learn-sim"},
    "desktop-packages.yml": {"build"},
    "desktop.yml": {"signing", "dependencies", "window"},
    "verify-docker.yml": {"docker"},
    "tiers-linux.yml": {"ht0", "smoke", "rehearsal"},
    "eval-gate.yml": {"smoke"},
}


@pytest.mark.parametrize("name", sorted(DRAFT_SKIPPED))
def test_heavy_jobs_wait_until_a_pull_request_is_ready(name: str) -> None:
    workflow = load(name)
    assert workflow["on"]["pull_request"]["types"] == [
        "opened",
        "synchronize",
        "reopened",
        "ready_for_review",
    ]
    for job in DRAFT_SKIPPED[name]:
        assert "!github.event.pull_request.draft" in workflow["jobs"][job]["if"]


@pytest.mark.parametrize(
    ("broken", "expected"),
    [
        ("", []),
        ("3.9 3.11", ["3.9 extras", "3.11 extras"]),
        ("3.13", ["3.13 extras"]),
    ],
)
def test_the_wheel_is_tried_on_every_python_and_every_failure_is_named(
    tmp_path: Path, broken: str, expected: list[str]
) -> None:
    bash = shutil.which("bash")
    assert bash
    job = load("ci.yml")["jobs"]["wheel-test"]
    assert job["needs"] == "wheel"
    assert job["strategy"]["matrix"] == {"arch": ["x86_64", "aarch64"]}
    release = tmp_path / "deploy" / "release"
    release.mkdir(parents=True)
    (release / "wheel_download.py").write_text("")
    stub = release / "wheel_extras.sh"
    stub.write_bytes(b'#!/usr/bin/env bash\necho "$2 $HOME" >> ran\ncase " $BROKEN " in *" $2 "*) exit 1 ;; esac\n')
    stub.chmod(0o755)
    (tmp_path / "wheel").mkdir()
    (tmp_path / "wheel" / "lumen.whl").write_bytes(b"")
    (tmp_path / "temp").mkdir()
    done = subprocess.run(
        [bash, "-eo", "pipefail", "-c", "uv() { :; }\n" + steps(job)[-1]["run"]],
        cwd=tmp_path,
        env={**os.environ, "BROKEN": broken, "RUNNER_TEMP": "temp"},
        capture_output=True,
        text=True,
    )
    ran = [line.split(" ", 1) for line in (tmp_path / "ran").read_text().splitlines()]
    assert [python for python, _ in ran] == ["3.9", "3.10", "3.11", "3.13"]
    assert len({home for _, home in ran}) == 4
    named = [
        line.removeprefix("::error::failed on Python ")
        for line in done.stdout.splitlines()
        if line.startswith("::error::")
    ]
    assert named == expected
    assert done.returncode == (1 if expected else 0)

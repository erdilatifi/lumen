import argparse
import hashlib
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
from collections.abc import Iterator, Sequence
from contextlib import contextmanager
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "benchmarks" / "tiers" / "ht0"
REFERENCE = ROOT / "benchmarks" / "tiers" / "lite-reference.json"
FORMAT = "lumen-ht0/1"
STRIP_KEYS = ("elapsed_ms", "timings", "created_at", "version", "id", "trace_id")
STRIP_SUFFIXES = ("_id", "_ms")
HOST_KEYS = ("data_dir", "configs_dir")
LATER_DEFAULTS = (
    {"key": "learning.display", "variable": "LUMEN_LEARNING_DISPLAY", "value": None, "source": "default"},
    {"key": "learning.check_again", "variable": "LUMEN_LEARNING_CHECK_AGAIN", "value": None, "source": "default"},
    {"key": "learning.catch_up", "variable": "LUMEN_LEARNING_CATCH_UP", "value": None, "source": "default"},
    {
        "key": "learning.project_ranking",
        "variable": "LUMEN_LEARNING_PROJECT_RANKING",
        "value": None,
        "source": "default",
    },
)
QUESTIONS = ("how many mutable references", "when is a value dropped")
ANSWERED = "At any given time, can you have one mutable reference or any number of immutable references"
ANSWER = "The cache is flushed when the server stops. The moon is cheese."
PASSAGE = "The cache is flushed when the server stops."


def binary() -> Path:
    named = os.environ.get("LUMEN_BIN")
    if named:
        return Path(named)
    suffix = ".exe" if os.name == "nt" else ""
    return ROOT / "target" / "debug" / f"lumen{suffix}"


def strip(value: Any) -> Any:
    if isinstance(value, dict):
        return {k: strip(v) for k, v in value.items() if k not in STRIP_KEYS and not k.endswith(STRIP_SUFFIXES)}
    if isinstance(value, list):
        return [strip(v) for v in value]
    return value


def digest(value: Any) -> str:
    text = json.dumps(strip(value), sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return hashlib.sha256(text.encode()).hexdigest()


def run(
    args: Sequence[str],
    workdir: Path,
    env_extra: dict[str, str | None],
    accepted: Sequence[int] = (0,),
    configs: Path = FIXTURE / "configs",
) -> str:
    env: dict[str, str | None] = {k: v for k, v in os.environ.items() if not k.startswith("LUMEN_")}
    env.update(
        LUMEN_DATA_DIR=str(workdir / "data"),
        LUMEN_CONFIGS_DIR=str(configs),
        LUMEN_MODELS_DIR=str(workdir / "models"),
        LUMEN_PROFILE="lite",
    )
    env.update(env_extra)
    done = subprocess.run(
        [str(binary()), *args],
        cwd=workdir,
        env={k: v for k, v in env.items() if v is not None},
        capture_output=True,
        text=True,
        check=False,
        timeout=300,
    )
    if done.returncode not in accepted:
        raise RuntimeError(f"lumen {' '.join(args)} exited {done.returncode}: {done.stderr[-400:]}")
    return done.stdout


def free_port() -> int:
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return int(probe.getsockname()[1])


@contextmanager
def mock_provider(work: Path) -> Iterator[Path]:
    port = free_port()
    configs = work / "mock-configs"
    (configs / "pipelines").mkdir(parents=True)
    (configs / "pipelines" / "default.yaml").write_text(
        (FIXTURE / "configs" / "pipelines" / "default.yaml").read_text(encoding="utf-8"), encoding="utf-8"
    )
    (configs / "providers.yaml").write_text(
        f"providers:\n  - name: mock\n    base_url: http://127.0.0.1:{port}/v1\n"
        "    model: lumen-mock\n    local: true\n",
        encoding="utf-8",
    )
    server = subprocess.Popen(
        [str(binary()), "mock-llm", "--port", str(port), "--delay-ms", "0"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        deadline = time.monotonic() + 30
        while True:
            try:
                socket.create_connection(("127.0.0.1", port), timeout=1).close()
                break
            except OSError:
                if server.poll() is not None or time.monotonic() > deadline:
                    raise RuntimeError("the mock LLM did not start") from None
                time.sleep(0.1)
        yield configs
    finally:
        server.terminate()
        try:
            server.wait(timeout=10)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait()


def settings_digest(shown: dict[str, Any]) -> str:
    rows = [
        [row["key"], row["source"], row["variable"], None if row["key"] in HOST_KEYS else row["value"]]
        for row in shown["keys"]
        if row["key"] != "accel" and row not in LATER_DEFAULTS
    ]
    return digest({"file": shown["file"], "keys": rows, "secrets": shown["secrets"]})


def doctor_digest(report: dict[str, Any]) -> str:
    checks = [[c["name"], c["status"]] for c in report["checks"] if c["name"] != "memory"]
    profile = next(c["detail"] for c in report["checks"] if c["name"] == "profile")
    return digest({"ok": report["ok"], "checks": checks, "profile": profile.split(" ")[0]})


def outputs(
    env_extra: dict[str, str | None] | None = None,
    prefix: Sequence[str] = (),
    toml: str | None = None,
    surfaces: bool = True,
) -> dict[str, str]:
    env_extra = env_extra or {}
    result: dict[str, str] = {}
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        if toml is not None:
            (work / "lumen.toml").write_text(toml, encoding="utf-8")

        def go(args: Sequence[str], accepted: Sequence[int] = (0,), configs: Path = FIXTURE / "configs") -> Any:
            return json.loads(run([*prefix, *args], work, env_extra, accepted, configs))

        ingest = go(["ingest", str(FIXTURE / "docs"), "--collection", "docs"])
        result["tier-layer/ingest"] = digest({k: ingest.get(k) for k in ("chunks", "embedded", "documents", "skipped")})
        result["tier-layer/ingest-full"] = digest(ingest)
        result["tier-layer/ingest-unchanged"] = digest(go(["ingest", str(FIXTURE / "docs"), "--collection", "docs"]))
        for number, question in enumerate(QUESTIONS):
            query = go(["query", question, "--json"])
            result[f"tier-layer/query-{number}"] = digest({"index": query["index"], "hits": query["hits"]})
            result[f"tier-layer/query-full-{number}"] = digest(query)
            result[f"tier-layer/ask-{number}"] = digest(go(["ask", question, "--no-llm", "--json"], (0, 2)))
        result["tier-layer/ask-answered-extractive"] = digest(go(["ask", ANSWERED, "--no-llm", "--json"], (0, 2)))
        with mock_provider(work) as configs:
            result["tier-layer/ask-answered-mock"] = digest(
                go(["ask", ANSWERED, "--provider", "mock", "--json"], (0, 2), configs)
            )
        exact = ["verify", "--answer", ANSWER, "--passage", PASSAGE, "--json"]
        result["tier-layer/verify-exact"] = digest(go([*exact, "--assurance", "exact"]))
        result["tier-layer/verify-lexical"] = digest(go(exact))
        if surfaces:
            result["tier-layer/settings"] = settings_digest(go(["config", "show", "--json"]))
            result["tier-layer/doctor"] = doctor_digest(go(["doctor", "--json"], (0, 1)))
    return result


def load_reference(path: Path = REFERENCE) -> dict[str, Any]:
    loaded: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
    return loaded


def write_reference(
    entries: dict[str, str], commit: str, path: Path = REFERENCE, previous: dict[str, Any] | None = None
) -> None:
    commits = dict(previous.get("commits", {})) if previous else {}
    for key in entries:
        commits.setdefault(key, commit)
    body = {
        "format": FORMAT,
        "reference_commit": previous["reference_commit"] if previous else commit,
        "strip_keys": list(STRIP_KEYS),
        "strip_suffixes": list(STRIP_SUFFIXES),
        "commits": commits,
        "entries": entries,
    }
    path.write_text(json.dumps(body, indent=2, sort_keys=False) + "\n", encoding="utf-8", newline="\n")


def compare(reference: dict[str, Any], current: dict[str, str], partial: bool = False) -> list[str]:
    problems = []
    for key, want in reference["entries"].items():
        if key not in current:
            if not partial:
                problems.append(f"{key}: not produced")
        elif current[key] != want:
            problems.append(f"{key}: {current[key]} != {want}")
    return problems


def append_only(old: dict[str, Any], new: dict[str, Any]) -> list[str]:
    problems = []
    for key in ("format", "reference_commit", "strip_keys", "strip_suffixes"):
        if old.get(key) != new.get(key):
            problems.append(f"{key} changed")
    for field in ("entries", "commits"):
        for key, value in old.get(field, {}).items():
            if key not in new.get(field, {}):
                problems.append(f"{field} {key} removed")
            elif new[field][key] != value:
                problems.append(f"{field} {key} changed")
    return problems


def check_append_only(base: str, root: Path = ROOT, path: Path | None = None) -> list[str]:
    path = path or REFERENCE
    relative = path.relative_to(root).as_posix()
    known = subprocess.run(
        ["git", "rev-parse", "--verify", "--quiet", f"{base}^{{commit}}"],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
    )
    if known.returncode != 0:
        return [f"{base} is not a commit here"]
    present = subprocess.run(
        ["git", "cat-file", "-e", f"{base}:{relative}"], cwd=root, capture_output=True, check=False
    )
    if present.returncode != 0:
        return []
    shown = subprocess.run(["git", "show", f"{base}:{relative}"], cwd=root, capture_output=True, text=True, check=True)
    return append_only(json.loads(shown.stdout), load_reference(path))


def main() -> int:
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="command", required=True)
    record = sub.add_parser("record")
    record.add_argument("--commit", required=True)
    record.add_argument("--merge", action="store_true")
    sub.add_parser("check")
    only = sub.add_parser("append-only")
    only.add_argument("base", help="a git ref holding the earlier reference file")
    args = parser.parse_args()
    if args.command == "record":
        entries = outputs()
        previous = load_reference() if args.merge and REFERENCE.exists() else None
        if previous:
            entries = {**entries, **previous["entries"]}
        write_reference(entries, args.commit, previous=previous)
        return 0
    problems = compare(load_reference(), outputs()) if args.command == "check" else check_append_only(args.base)
    for line in problems:
        print(line, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())

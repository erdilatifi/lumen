import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "benchmarks" / "tiers" / "ht0"
REFERENCE = ROOT / "benchmarks" / "tiers" / "lite-reference.json"
FORMAT = "lumen-ht0/1"
STRIP_KEYS = ("elapsed_ms", "timings", "created_at", "version", "id", "trace_id")
STRIP_SUFFIXES = ("_id", "_ms")
QUESTIONS = ("how many mutable references", "when is a value dropped")
ANSWER = "The cache is flushed when the server stops. The moon is cheese."
PASSAGE = "The cache is flushed when the server stops."


def binary() -> Path:
    named = os.environ.get("LUMEN_BIN")
    if named:
        return Path(named)
    suffix = ".exe" if os.name == "nt" else ""
    return ROOT / "target" / "debug" / f"lumen{suffix}"


def strip(value):
    if isinstance(value, dict):
        return {k: strip(v) for k, v in value.items() if k not in STRIP_KEYS and not k.endswith(STRIP_SUFFIXES)}
    if isinstance(value, list):
        return [strip(v) for v in value]
    return value


def digest(value) -> str:
    text = json.dumps(strip(value), sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return hashlib.sha256(text.encode()).hexdigest()


def run(args, workdir: Path, env_extra: dict, accepted=(0,)) -> str:
    env = {k: v for k, v in os.environ.items() if not k.startswith("LUMEN_")}
    env.update(
        LUMEN_DATA_DIR=str(workdir / "data"),
        LUMEN_CONFIGS_DIR=str(FIXTURE / "configs"),
        LUMEN_MODELS_DIR=str(workdir / "models"),
        LUMEN_PROFILE="lite",
    )
    env.update(env_extra)
    done = subprocess.run(
        [str(binary()), *args],
        cwd=workdir,
        env=env,
        capture_output=True,
        text=True,
        check=False,
        timeout=300,
    )
    if done.returncode not in accepted:
        raise RuntimeError(f"lumen {' '.join(args)} exited {done.returncode}: {done.stderr[-400:]}")
    return done.stdout


def outputs(env_extra: dict | None = None) -> dict[str, str]:
    env_extra = env_extra or {}
    result: dict[str, str] = {}
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        ingest = json.loads(run(["ingest", str(FIXTURE / "docs"), "--collection", "docs"], work, env_extra))
        result["tier-layer/ingest"] = digest({k: ingest.get(k) for k in ("chunks", "embedded", "documents", "skipped")})
        for number, question in enumerate(QUESTIONS):
            query = json.loads(run(["query", question, "--json"], work, env_extra))
            result[f"tier-layer/query-{number}"] = digest({"index": query["index"], "hits": query["hits"]})
            events = json.loads(run(["ask", question, "--no-llm", "--json"], work, env_extra, (0, 2)))
            result[f"tier-layer/ask-{number}"] = digest(events)
        verdict = json.loads(
            run(
                ["verify", "--answer", ANSWER, "--passage", PASSAGE, "--assurance", "exact", "--json"],
                work,
                env_extra,
            )
        )
        result["tier-layer/verify-exact"] = digest(verdict)
    return result


def load_reference(path: Path = REFERENCE) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def write_reference(entries: dict[str, str], commit: str, path: Path = REFERENCE) -> None:
    body = {
        "format": FORMAT,
        "reference_commit": commit,
        "strip_keys": list(STRIP_KEYS),
        "strip_suffixes": list(STRIP_SUFFIXES),
        "entries": entries,
    }
    path.write_text(json.dumps(body, indent=2, sort_keys=False) + "\n", encoding="utf-8")


def compare(reference: dict, current: dict[str, str]) -> list[str]:
    problems = []
    for key, want in reference["entries"].items():
        if key not in current:
            continue
        if current[key] != want:
            problems.append(f"{key}: {current[key]} != {want}")
    return problems


def append_only(old: dict, new: dict) -> list[str]:
    problems = []
    for key in ("format", "reference_commit", "strip_keys", "strip_suffixes"):
        if old.get(key) != new.get(key):
            problems.append(f"{key} changed")
    for key, value in old["entries"].items():
        if key not in new["entries"]:
            problems.append(f"{key} removed")
        elif new["entries"][key] != value:
            problems.append(f"{key} changed")
    return problems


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
        if args.merge and REFERENCE.exists():
            entries = {**entries, **load_reference()["entries"]}
        write_reference(entries, args.commit)
        return 0
    if args.command == "check":
        problems = compare(load_reference(), outputs())
        for line in problems:
            print(line, file=sys.stderr)
        return 1 if problems else 0
    shown = subprocess.run(
        ["git", "show", f"{args.base}:benchmarks/tiers/lite-reference.json"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if shown.returncode != 0:
        return 0
    problems = append_only(json.loads(shown.stdout), load_reference())
    for line in problems:
        print(line, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())

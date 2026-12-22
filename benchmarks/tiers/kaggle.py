import argparse
import json
import re
import shutil
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))

from lumen_lab.adapter import preconditions

REPOSITORY = "https://github.com/erdilatifi/lumen.git"
GPU_TIERS = ("workstation", "server")
SECRET = "HF_TOKEN"

KERNEL = """import os
import subprocess
import sys
from pathlib import Path

from kaggle_secrets import UserSecretsClient

COMMIT = {commit!r}
TIER = {tier!r}
WORK = Path("/kaggle/tmp")
SOURCE = WORK / "lumen"
OUT = Path("/kaggle/working/tiers")


def run(*command, cwd=SOURCE, env=None):
    subprocess.run([str(c) for c in command], cwd=cwd, env=env, check=True)


def lab(*arguments, env=None):
    run(sys.executable, "-m", "lumen_lab.cli", *arguments, cwd=SOURCE / "python", env=env)


WORK.mkdir(parents=True, exist_ok=True)
OUT.mkdir(parents=True, exist_ok=True)
run("git", "clone", "--quiet", {repository!r}, SOURCE, cwd=WORK)
run("git", "checkout", "--quiet", COMMIT)
run(sys.executable, "-m", "pip", "install", "-q", "uv")
requirements = WORK / "learn.txt"
run("uv", "export", "--frozen", "--extra", "learn", "--no-emit-project", "--no-hashes", "--prune", "torch",
    "-o", requirements, cwd=SOURCE / "python")
run(sys.executable, "-m", "pip", "install", "-q", "-r", requirements)
run(sys.executable, "-m", "pip", "install", "-q", "--no-deps", "-e", SOURCE / "python")
run("sh", "-c", "curl --proto =https --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal")
run(Path.home() / ".cargo" / "bin" / "cargo", "build", "--release", "-p", "lumen-cli")
lumen = SOURCE / "target" / "release" / "lumen"

attached = Path("/kaggle/input")
pack = next(attached.rglob("rehearsal.json")).parent
fisher = next(attached.rglob("fisher.safetensors"))
base = WORK / "base"
lab("tiers", "fetch-base", "--tier", TIER, "--base", base)
"""

RECORD = """
secret = dict(os.environ, HF_HOME=str(WORK / "hf"), HF_HUB_DISABLE_TELEMETRY="1")
secret[{secret!r}] = UserSecretsClient().get_secret({secret!r})
common = ["--tier", TIER, "--accel", "cuda", "--base", base, "--pack", pack, "--fisher", fisher, "--lumen", lumen]
lab("tiers", "arms", *common, "--out", OUT, env=secret)
repeat = WORK / "repeat"
lab("tiers", "arms", *common, "--out", repeat, env=secret)
(OUT / f"tier-{{TIER}}-repeat.json").write_bytes((repeat / f"tier-{{TIER}}.json").read_bytes())
with (OUT / "reads.jsonl").open("ab") as ledger:
    ledger.write((repeat / "reads.jsonl").read_bytes())
lab("tiers", "gates", *common, "--out", OUT, env=secret)
"""

SMOKE = """
common = ["--tier", TIER, "--accel", "cuda", "--base", base, "--pack", pack, "--fisher", fisher]
lab("tiers", "smoke", *common, "--count", 100, "--out", OUT / f"smoke-{{TIER}}-100.json")
lab("tiers", "smoke", *common, "--count", 4986, "--out", OUT / f"smoke-{{TIER}}-all.json")
"""


def kernel(commit: str, tier: str, smoke: bool = False) -> str:
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise SystemExit("--commit must be a full 40-character commit hash")
    if tier not in GPU_TIERS:
        raise SystemExit(f"--tier must be one of {', '.join(GPU_TIERS)}")
    source = KERNEL + (SMOKE if smoke else RECORD)
    return source.format(commit=commit, tier=tier, repository=REPOSITORY, secret=SECRET)


def write(out: Path, user: str, slug: str, commit: str, tier: str, rehearsal: str, smoke: bool = False) -> None:
    out.mkdir(parents=True, exist_ok=True)
    (out / "kernel.py").write_text(kernel(commit, tier, smoke), encoding="utf-8", newline="\n")
    metadata = {
        "id": f"{user}/{slug}",
        "title": slug,
        "code_file": "kernel.py",
        "language": "python",
        "kernel_type": "script",
        "is_private": True,
        "enable_gpu": True,
        "enable_internet": True,
        "machine_shape": "NvidiaTeslaT4",
        "dataset_sources": [rehearsal],
        "kernel_sources": [],
        "competition_sources": [],
    }
    (out / "kernel-metadata.json").write_text(json.dumps(metadata, indent=2), encoding="utf-8")


def main(argv: Sequence[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="Write the private Kaggle kernel of one GPU tier")
    parser.add_argument("--user", required=True)
    parser.add_argument("--slug", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--tier", required=True, choices=GPU_TIERS)
    parser.add_argument(
        "--rehearsal", required=True, help="private dataset <user>/<slug>: the pinned pack and Fisher file"
    )
    parser.add_argument("--out", required=True)
    parser.add_argument("--smoke", action="store_true", help="P3: time synthetic trainings only, no gated text")
    parser.add_argument("--push", action="store_true", help="call `kaggle kernels push` on the folder")
    args = parser.parse_args(argv)
    if args.push and not args.smoke:
        preconditions.require("arms", args.tier, "cuda")
    write(Path(args.out), args.user, args.slug, args.commit, args.tier, args.rehearsal, args.smoke)
    if args.push:
        program = shutil.which("kaggle")
        if program is None:
            raise SystemExit("the kaggle command is not installed")
        subprocess.run([program, "kernels", "push", "-p", args.out], check=True)


if __name__ == "__main__":
    main()

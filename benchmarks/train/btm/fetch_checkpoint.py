import argparse
import hashlib
import json
import re
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

OWNER = "erdi123124"
ATTEMPTS = 4
FILES = ("model.onnx", "tokenizer.json", "config.json", "backend.json")
FIRST = ("btm-g-base-s0", "btm-g-small-s0")
HELD = {
    "btm-b4-teacher-s0": "lumen-btm-b4-teacher-r4",
    "btm-g-base-s2": "lumen-btm-b4-teacher",
    "btm-g-base-s3": "lumen-btm-b4-teacher",
    "btm-g-base-f3-s2": "lumen-btm-b4-teacher-r2",
    "btm-g-base-f3-s3": "lumen-btm-b4-teacher-r3",
    "btm-g-base-f6-s2": "lumen-btm-b4-teacher-r3",
    "btm-g-base-f6-s3": "lumen-btm-b4-teacher-r3",
}


def kernel_of(name: str) -> str:
    if name in HELD:
        return HELD[name]
    if name.startswith("btm-b4-") or "-large-" in name:
        raise SystemExit(f"no kernel holds {name}")
    if name.startswith("btm-d-"):
        return "lumen-btm-b4-students"
    if name in FIRST:
        return "lumen-btm-b2-first"
    return "lumen-btm-b2-arm-t" if name.startswith("btm-t-") else "lumen-btm-b2-main"


def fetch(kernel: str, name: str, temp: str, fp32: bool) -> bool:
    pattern = f"^{name}/(fp32/)?[^/]+$" if fp32 else f"^{name}/[^/]+$"
    command = ["kaggle", "kernels", "output", f"{OWNER}/{kernel}", "-p", temp, "--file-pattern", pattern, "-q"]
    for attempt in range(ATTEMPTS):
        if subprocess.run(command).returncode == 0:
            return True
        if attempt < ATTEMPTS - 1:
            time.sleep(30 * (attempt + 1))
    return False


def sha256(path: Path) -> str:
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def problems(source: Path, fp32: bool) -> list[str]:
    missing = [f"{file} is missing" for file in FILES if not (source / file).exists()]
    if missing:
        return missing
    expected = {"model.onnx": json.loads((source / "backend.json").read_text(encoding="utf-8"))["onnx_sha256"]}
    if fp32:
        weights = source / "fp32" / "model.safetensors"
        if not weights.exists():
            return ["fp32/model.safetensors is missing"]
        record = json.loads((source / "train.json").read_text(encoding="utf-8"))
        expected |= {f"fp32/{file}": digest for file, digest in record.get("weights_sha256", {}).items()}
        if "fp32_onnx_sha256" in record:
            expected["fp32/model.onnx"] = record["fp32_onnx_sha256"]
    return [f"{file} is missing or differs from its recorded hash" for file, digest in expected.items()
            if not (source / file).exists() or sha256(source / file) != digest]


def main() -> None:
    parser = argparse.ArgumentParser(description="Fetch one private checkpoint from the Kaggle kernel that holds it")
    parser.add_argument("name")
    parser.add_argument("root", type=Path)
    parser.add_argument("--fp32", action="store_true")
    args = parser.parse_args()
    if not re.fullmatch(r"btm-[a-z0-9-]+", args.name):
        raise SystemExit(f"unusable checkpoint name {args.name!r}")
    kernel = kernel_of(args.name)
    with tempfile.TemporaryDirectory() as temp:
        source = Path(temp) / args.name
        if not fetch(kernel, args.name, temp, args.fp32):
            raise SystemExit(f"could not fetch {args.name} from {kernel}")
        found = problems(source, args.fp32)
        if found:
            raise SystemExit(f"{kernel} has no complete {args.name}: {found}")
        shutil.copytree(source, args.root / args.name, dirs_exist_ok=True)


if __name__ == "__main__":
    main()

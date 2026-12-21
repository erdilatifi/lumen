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
FILES = ("model.onnx", "tokenizer.json", "config.json", "backend.json", "train.json")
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
PINNED = {
    "btm-b4-teacher-s0": {
        "model.onnx": "b5e590559c9b5b44d69085b110a2ce8a5774bfc93bea6609043cccd693acf80a",
        "fp32/model.onnx": "e88464ce814610f2b88ed59986b449fc5c72ea057e083de7e759ab40c72238ea",
        "fp32/model.safetensors": "f425395a533ebb20878ac96599364cfdf137f84d978c7b60d88c1fb5b180d3c5",
    },
}


def kernel_of(name: str) -> str:
    if name in HELD:
        return HELD[name]
    if name.startswith("btm-c2b-base-"):
        return "lumen-btm-c2b-pilot"
    if name.startswith(("btm-b4-", "btm-c2b-")) or "-large-" in name:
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
    if (source / "state.pt").exists():
        return ["state.pt is present, so the run paused and did not finish"]
    missing = [f"{file} is missing" for file in FILES if not (source / file).exists()]
    if missing:
        return missing
    record = json.loads((source / "train.json").read_text(encoding="utf-8"))
    if "parity" not in record:
        return ["train.json records no parity, so the export did not finish"]
    expected = {"model.onnx": json.loads((source / "backend.json").read_text(encoding="utf-8"))["onnx_sha256"]}
    if fp32:
        weights = source / "fp32" / "model.safetensors"
        if not weights.exists():
            return ["fp32/model.safetensors is missing"]
        expected |= {f"fp32/{file}": digest for file, digest in record.get("weights_sha256", {}).items()}
        if "fp32_onnx_sha256" in record:
            expected["fp32/model.onnx"] = record["fp32_onnx_sha256"]
    found = [f"{file} is missing or differs from its recorded hash" for file, digest in expected.items()
             if not (source / file).exists() or sha256(source / file) != digest]
    pinned = {file: digest for file, digest in PINNED.get(source.name, {}).items()
              if fp32 or not file.startswith("fp32/")}
    for file, digest in pinned.items():
        if not (source / file).exists():
            if file not in expected:
                found.append(f"{file} is missing")
        elif sha256(source / file) != digest:
            found.append(f"{file} differs from the hash pinned for {source.name} in fetch_checkpoint.py")
    return found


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

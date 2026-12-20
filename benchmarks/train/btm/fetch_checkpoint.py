import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

OWNER = "erdi123124"
ATTEMPTS = 4
FILES = ("model.onnx", "tokenizer.json", "config.json", "backend.json")
FIRST = ("btm-g-base-s0", "btm-g-small-s0")
TEACHER = ("lumen-btm-b4-teacher-r3", "lumen-btm-b4-teacher-r2", "lumen-btm-b4-teacher")


def kernels(name: str) -> tuple[str, ...]:
    if name.startswith("btm-b4-teacher") or "-large-" in name:
        return TEACHER
    if name.startswith("btm-g-base") and name.endswith(("-s2", "-s3")):
        return TEACHER
    if name.startswith("btm-d-"):
        return ("lumen-btm-b4-students",)
    if name in FIRST:
        return ("lumen-btm-b2-first",)
    return ("lumen-btm-b2-arm-t",) if name.startswith("btm-t-") else ("lumen-btm-b2-main",)


def fetch(kernel: str, name: str, temp: str) -> bool:
    command = ["kaggle", "kernels", "output", f"{OWNER}/{kernel}", "-p", temp, "--file-pattern", f"^{name}/[^/]+$", "-q"]
    for attempt in range(ATTEMPTS):
        if subprocess.run(command).returncode == 0:
            return True
        if attempt < ATTEMPTS - 1:
            time.sleep(30 * (attempt + 1))
    return False


def main() -> None:
    name, root = sys.argv[1], Path(sys.argv[2])
    if not re.fullmatch(r"btm-[a-z0-9-]+", name):
        raise SystemExit(f"unusable checkpoint name {name!r}")
    for kernel in kernels(name):
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp) / name
            if fetch(kernel, name, temp) and all((source / f).exists() for f in FILES):
                shutil.copytree(source, root / name, dirs_exist_ok=True)
                return
        print(f"{kernel} has no complete {name}", flush=True)
    raise SystemExit(f"could not fetch {name}")


if __name__ == "__main__":
    main()

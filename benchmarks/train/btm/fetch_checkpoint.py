import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

OWNER = "erdi123124"
FILES = ("model.onnx", "tokenizer.json", "config.json", "backend.json")
FIRST = ("btm-g-base-s0", "btm-g-small-s0")
KERNELS = {
    "b2": lambda name: "lumen-btm-b2-first" if name in FIRST
    else "lumen-btm-b2-large" if "-large-" in name
    else "lumen-btm-b2-arm-t" if name.startswith("btm-t-") else "lumen-btm-b2-main",
}


def main() -> None:
    name, root, stage = sys.argv[1], Path(sys.argv[2]), sys.argv[3] if len(sys.argv) > 3 else "b2"
    if not re.fullmatch(r"btm-[a-z0-9-]+", name):
        raise SystemExit(f"unusable checkpoint name {name!r}")
    kernel = f"{OWNER}/{KERNELS[stage](name)}"
    with tempfile.TemporaryDirectory() as temp:
        subprocess.run(
            ["kaggle", "kernels", "output", kernel, "-p", temp, "--file-pattern", f"^{name}/", "-q"], check=True
        )
        source = Path(temp) / name
        missing = [f for f in FILES if not (source / f).exists()]
        if missing:
            raise SystemExit(f"{kernel} has no {missing} for {name}")
        shutil.copytree(source, root / name, dirs_exist_ok=True)


if __name__ == "__main__":
    main()

import argparse
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
PACKAGES = {"generate.py": ["mwparserfromhell"], "train.py": ["onnx", "onnxruntime"]}


def kernel(script: str) -> str:
    source = (HERE / script).read_text(encoding="utf-8")
    if "from negatives import" in source:
        lines = [x for x in source.splitlines() if not x.startswith("from negatives import")]
        source = "\n".join([(HERE / "negatives.py").read_text(encoding="utf-8"), *lines, ""])
    packages = ", ".join(repr(p) for p in PACKAGES[script])
    install = [
        "import subprocess, sys",
        f"subprocess.run([sys.executable, '-m', 'pip', 'install', '-q', {packages}], check=True)",
    ]
    return "\n".join([*install, source])


def main() -> None:
    parser = argparse.ArgumentParser(description="Write a Kaggle kernel folder for a stage 8 script")
    parser.add_argument("script", choices=tuple(PACKAGES))
    parser.add_argument("--user", required=True)
    parser.add_argument("--slug", required=True)
    parser.add_argument("--from-kernel", action="append", default=[])
    parser.add_argument("--dataset", action="append", default=[])
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "kernel.py").write_text(kernel(args.script), encoding="utf-8", newline="\n")
    metadata = {
        "id": f"{args.user}/{args.slug}",
        "title": args.slug,
        "code_file": "kernel.py",
        "language": "python",
        "kernel_type": "script",
        "is_private": True,
        "enable_gpu": True,
        "enable_internet": True,
        "machine_shape": "NvidiaTeslaT4",
        "dataset_sources": args.dataset,
        "kernel_sources": args.from_kernel,
        "competition_sources": [],
    }
    (out / "kernel-metadata.json").write_text(json.dumps(metadata, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()

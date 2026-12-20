import argparse
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
IMAGE = "gcr.io/kaggle-private-byod/python@sha256:fc720c15545eb096a510e1f085b17fc118387a007599424d953a4f327b71cacf"


def main() -> None:
    parser = argparse.ArgumentParser(description="Write a private Kaggle kernel folder for a beat-the-market script")
    parser.add_argument("script")
    parser.add_argument("--user", required=True)
    parser.add_argument("--slug", required=True)
    parser.add_argument("--dataset", action="append", default=[])
    parser.add_argument("--kernel", action="append", default=[])
    parser.add_argument("--module", action="append", default=[])
    parser.add_argument("--set", action="append", default=[], dest="overrides")
    parser.add_argument("--cpu", action="store_true")
    parser.add_argument("--image", default=IMAGE)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    source = (HERE / args.script).read_text(encoding="utf-8")
    for override in args.overrides:
        key, value = override.split("=", 1)
        source = source.replace('if __name__ == "__main__":', f"{key} = {value}\n\n\nif __name__ == \"__main__\":")
    for module in args.module:
        body = (HERE / module).read_text(encoding="utf-8")
        name = Path(module).stem
        source = source.replace(
            f"import {name}\n",
            f"import sys\nimport types\n{name} = types.ModuleType({name!r})\nsys.modules[{name!r}] = {name}\nexec(compile({body!r}, {module!r}, 'exec'), {name}.__dict__)\n",
        )
    (out / "kernel.py").write_text(source, encoding="utf-8", newline="\n")
    metadata = {
        "id": f"{args.user}/{args.slug}",
        "title": args.slug,
        "code_file": "kernel.py",
        "language": "python",
        "kernel_type": "script",
        "is_private": True,
        "enable_gpu": not args.cpu,
        "enable_internet": True,
        "dataset_sources": args.dataset,
        "kernel_sources": args.kernel,
        "competition_sources": [],
        "docker_image": args.image,
    }
    if not args.cpu:
        metadata["machine_shape"] = "NvidiaTeslaT4"
    (out / "kernel-metadata.json").write_text(json.dumps(metadata, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()

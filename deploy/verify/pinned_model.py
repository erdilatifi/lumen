import argparse
import hashlib
import pathlib
import re
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[2]
REGISTRY = ROOT / "crates/lumen-models/src/registry.rs"
CURL = ["curl", "-fsSL", "--retry", "5", "--retry-all-errors", "--connect-timeout", "15"]
STALLED = ["--speed-limit", "1", "--speed-time", "30"]


def pins(model):
    text = REGISTRY.read_text(encoding="utf-8")
    block = re.search(rf'Spec \{{\s*id: "{re.escape(model)}",.*?\n    \}},', text, re.S)
    if not block:
        raise SystemExit(f"{REGISTRY} has no model {model}")
    repo = re.search(r'repo: "([^"]+)"', block[0])[1]
    revision = re.search(r'revision: "([0-9a-f]{40})"', block[0])[1]
    weights = re.search(r"weights: (\w+),", block[0])[1]
    weights = re.search(rf'const {weights}: &str = "([^"]+)"', text)[1]
    if "data: None" not in block[0]:
        raise SystemExit(f"{model} keeps its weights in two files")
    hashes = re.findall(r'"([0-9a-f]{64})"', block[0])
    files = zip([weights, "tokenizer.json", "config.json"], ["model.onnx", "tokenizer.json", "config.json"], hashes, strict=True)
    return [(f"https://huggingface.co/{repo}/resolve/{revision}/{remote}", local, sha) for remote, local, sha in files]


def matches(path, sha):
    return path.is_file() and hashlib.sha256(path.read_bytes()).hexdigest() == sha


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("model")
    parser.add_argument("root", type=pathlib.Path)
    args = parser.parse_args()
    folder = args.root / args.model
    folder.mkdir(parents=True, exist_ok=True)
    for url, local, sha in pins(args.model):
        target = folder / local
        if matches(target, sha):
            print(f"{target}: cached, sha256 matches")
            continue
        part = folder / f"{local}.part"
        subprocess.run([*CURL, *STALLED, "-o", str(part), url], check=True)
        if not matches(part, sha):
            part.unlink()
            raise SystemExit(f"{url} does not match its pinned sha256")
        part.replace(target)
        print(f"{target}: downloaded, sha256 matches")


if __name__ == "__main__":
    main()

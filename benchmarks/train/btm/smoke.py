import itertools
import json
import random
import shutil
import subprocess
import sys
import types
from pathlib import Path

import llama
import jobside
import checkpoint
import env
import store
import data
import overlap
import student
import distil
import teacher
import train_b2
import generate

TINY = ("ggml-org/gemma-4-E2B-it-GGUF", "gemma-4-e2b-it")
QWEN = ("Qwen/Qwen3-0.6B-GGUF", "Q8_0")
STEPS = ("smoke_students", "smoke_resume", "smoke_distil", "smoke_llama")


def gguf(repo: str, needle: str) -> str:
    from huggingface_hub import hf_hub_download, list_repo_files

    names = [f for f in list_repo_files(repo) if f.endswith(".gguf") and "mmproj" not in f]
    names.sort(key=lambda f: ("q8" not in f.lower(), needle.lower() not in f.lower(), f))
    print(repo, names[0], flush=True)
    return hf_hub_download(repo, names[0], local_dir=f"/tmp/{repo.split('/')[-1]}")


def smoke_llama() -> None:
    from huggingface_hub import hf_hub_download
    from tokenizers import Tokenizer

    teacher.CUDA = "OFF"
    teacher.CONTEXTS = (8192,)
    teacher.SLOTS = 2
    teacher.LIMIT = 3000
    binary = teacher.build()
    model = gguf(*TINY)
    tokenizer = Tokenizer.from_file(hf_hub_download(teacher.REPO, "tokenizer.json", revision=teacher.REVISION))
    teacher.serve(binary, model)
    judge = teacher.Judge(tokenizer)
    print("labels", judge.labels, flush=True)
    pairs = [("The meeting was held on Monday.", "The meeting was held on Monday."),
             ("The meeting was held on Monday.", "The meeting was held on Friday."),
             ("Cats are mammals. " * 600, "Cats are mammals.")]
    print("teacher smoke", teacher.run(judge, pairs), "truncated", judge.truncated, flush=True)
    for name, needle in (TINY, QWEN):
        server = llama.Server(binary, gguf(name, needle), 0, 8081, 2, 8192)
        claim = generate.CLAIM.format(passage="The library was built in 1902 by Ana Ruiz. It holds 4,000 maps.")
        print(name, "chat", repr(server.chat(claim, 120, 0.0, 0)), flush=True)
        for text in ("Monday", "Friday"):
            prompt = generate.JUDGE.format(passage="The meeting was held on Monday.", claim=f"The meeting was held on {text}.")
            print(name, "yes", text, server.yes(prompt), flush=True)
        server.process.kill()
        server.process.wait()


def smoke_students() -> None:
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "onnx", "onnxruntime", "sentencepiece"], check=True)
    pairs = train_b2.nli()[:300] + train_b2.vitaminc()[:100] + train_b2.openjev()[:100]
    rng = random.Random(0)
    fake = []
    for path in sorted(student.INPUT.rglob("items.jsonl")):
        rows = [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]
        print(path, len(rows), flush=True)
        fake += [(r["premise"], r["claim"], rng.random()) for r in rows[:100]]
    student.VALIDATION = 40
    data = {"g": train_b2.write("g", pairs), "t": train_b2.write("t", fake)}
    jobs = [{"name": f"btm-smoke-{size}-s0", "arm": arm, "size": size, "seed": 0, "flip": 0.03}
            for size, arm in (("small", "g"), ("modernbert", "t"))]
    student.run(jobs, data)
    for job in jobs:
        print(job["name"], sorted(p.name for p in (student.OUT / job["name"]).iterdir()), flush=True)
        (student.OUT / job["name"] / "model.onnx").unlink()


def smoke_resume() -> None:
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "onnx", "onnxruntime", "sentencepiece"], check=True)
    student.VALIDATION = 40
    data = {"b4": train_b2.write("b4", train_b2.nli()[:300])}
    job = {"name": "btm-resume-small-s0", "arm": "b4", "size": "small", "seed": 0, "flip": 0.0}
    out = student.OUT / job["name"]
    real, ticks = student.time, itertools.count()
    student.time = types.SimpleNamespace(time=lambda: float(next(ticks)))
    student.run([{**job, "stop_at": 4.0}], data)
    student.time = real
    if not (out / "state.pt").exists() or (out / "model.onnx").exists():
        raise SystemExit(f"run did not pause: {sorted(p.name for p in out.glob('*'))}")
    student.INPUT = student.OUT
    import torch

    paused = torch.load(out / "state.pt", map_location="cpu", weights_only=True)["step"]
    student.run([{**job, "start": paused}], data)
    record = json.loads((out / "train.json").read_text(encoding="utf-8"))
    if not record["resumed_from"] > 0:
        raise SystemExit(f"run did not resume: {record}")
    print("resume smoke passed from step", record["resumed_from"], flush=True)
    if (out / "state.pt").exists():
        raise SystemExit("finished run kept its saved state")
    (out / "model.onnx").unlink()


def smoke_distil() -> None:
    rows = [{"premise": "The hall was built in 1902 by Ana Ruiz.", "claim": f"The hall was built in {year}."}
            for year in range(1900, 1920)]
    (student.OUT / "pairs.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")
    student.INPUT = student.OUT
    distil.TEACHER, distil.SIZE = "btm-resume-small-s0", "small"
    soft = distil.soft_pairs()
    if len(soft) != len(rows) or any(not 0.0 <= y <= 1.0 for _, _, y in soft):
        raise SystemExit(f"bad soft labels: {soft[:3]}")
    student.VALIDATION = 40
    data = {"d": train_b2.write("d", train_b2.nli()[:200] + soft * 5)}
    job = {"name": "btm-d-small-s0", "arm": "d", "size": "small", "seed": 0, "flip": 0.0}
    student.run([job], data)
    record = json.loads((student.OUT / job["name"] / "train.json").read_text(encoding="utf-8"))
    print("distil smoke passed", [y for _, _, y in soft[:5]], record["validation_accuracy"], flush=True)
    (student.OUT / job["name"] / "model.onnx").unlink()
    shutil.rmtree(student.OUT / distil.TEACHER)


def main() -> None:
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "tokenizers", "huggingface_hub"], check=True)
    failed = []
    for step in STEPS:
        try:
            globals()[step]()
        except BaseException as error:
            import traceback

            traceback.print_exc()
            failed.append(f"{step}: {error!r}")
    if failed:
        raise SystemExit(str(failed))
    print("SMOKE OK", flush=True)


if __name__ == "__main__":
    main()

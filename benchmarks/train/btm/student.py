import hashlib
import json
import math
import os
import random
import shutil
import signal
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

_PORTABLE = Path(globals().get("__file__", ".")).parent.parent / "portable"
if _PORTABLE.is_dir():
    sys.path += [str(_PORTABLE), str(_PORTABLE.parents[2] / "python" / "lumen_lab" / "trainmcp")]

import jobside
import checkpoint
import env
import store

SEED_DATA = 0
SEED_FLIP = 100
MAX_TOKENS = 512
VALIDATION = 4000
OPSET = 17
WEIGHT_DECAY = 0.01
WARMUP = 0.1
SAVE_SECONDS = 1800
LOG_EVERY = 100
TOKENIZERS = {
    "deberta": ("Xenova/nli-deberta-v3-xsmall", "2a4f614a701367a02d51389039afc998faeda637"),
}
MODELS = {
    "small": ("microsoft/deberta-v3-small", "a36c739020e01763fe789b4b85e2df55d6180012", "MIT", 32, 6000, 2e-5),
    "base": ("microsoft/deberta-v3-base", "8ccc9b6f36199bec6961081d44eb72fb3f7353f3", "MIT", 32, 5000, 2e-5),
    "modernbert": ("answerdotai/ModernBERT-base", "8949b909ec900327062f0ebf497f51aef5e6f0c8", "Apache-2.0", 32, 6000, 3e-5),
    "large": ("microsoft/deberta-v3-large", "64a8c8eab3e352a784c658aef62be1662607476f", "MIT", 16, 3200, 1e-5),
}
FOUND = env.detect()
OUT = FOUND.work
INPUT = FOUND.inputs or FOUND.work / "input"
STATE_REPO = "LUMEN_TRAIN_STATE_REPO"
INTERRUPTED = 75
STOPPED: list[int] = []
EXPORT_WAIT = 10
CGROUP = Path("/sys/fs/cgroup")
PARITY_PAIRS = 136
RUNNING = "running"
FAILED = "failed"
NEVER = "never started"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def padded(tokenizer: dict[str, Any], pad_id: int, pad_token: str) -> dict[str, Any]:
    padding = {
        "strategy": "BatchLongest",
        "direction": "Right",
        "pad_to_multiple_of": None,
        "pad_id": pad_id,
        "pad_type_id": 0,
        "pad_token": pad_token,
    }
    return {**tokenizer, "padding": padding, "truncation": None}


def memory(name: str, stage: str) -> None:
    def fields(path: str) -> dict[str, float]:
        rows = (line.split() for line in Path(path).read_text().splitlines())
        return {row[0].rstrip(":"): int(row[1]) / 2**20 for row in rows if len(row) == 3 and row[2] == "kB"}

    try:
        own, machine = fields("/proc/self/status"), fields("/proc/meminfo")
    except OSError:
        return
    print(f"{name} memory {stage}: process {own['VmRSS']:.1f}GB, peak {own['VmHWM']:.1f}GB, "
          f"machine {machine['MemAvailable']:.1f} of {machine['MemTotal']:.1f}GB available, {memory_kills()}",
          flush=True)


def memory_kills() -> str:
    for path in (CGROUP / "memory.events", CGROUP / "memory" / "memory.oom_control"):
        try:
            rows = dict(line.split() for line in path.read_text().splitlines())
        except (OSError, ValueError):
            continue
        if "oom_kill" in rows:
            return f"processes killed for memory {rows['oom_kill']}"
    return "memory kills not reported"


def ending(code: int) -> str:
    if code >= 0:
        return f"exit code {code}"
    return f"killed by {signal.Signals(-code).name}, {memory_kills()}"


def finished(name: str) -> bool:
    return any(INPUT.rglob(f"{name}/train.json"))


def weights_of(name: str) -> Path | None:
    kept = sorted(INPUT.rglob(f"{name}/fp32/record.json"))
    if len(kept) > 1:
        raise SystemExit(f"{name}: {len(kept)} sets of trained weights found, expected at most one: {kept}")
    return kept[0].parent.parent if kept else None


def state_of(job: dict[str, Any]) -> Path | None:
    import torch

    name = job["name"]
    saved = sorted(INPUT.rglob(f"{name}/state.pt"))
    if len(saved) > 1:
        raise SystemExit(f"{name}: {len(saved)} saved states found, expected at most one: {saved}")
    start = job.get("start", 0)
    if start == 0:
        if saved:
            raise SystemExit(f"{name}: planned to start at step 0, but {saved[0]} exists")
        return None
    if not saved:
        raise SystemExit(f"{name}: planned to resume at step {start}, but no saved state was found")
    step = torch.load(saved[0], map_location="cpu", weights_only=True, mmap=True)["step"]
    if step != start:
        raise SystemExit(f"{name}: {saved[0]} is at step {step}, planned to resume at step {start}")
    return saved[0]


def check_states(jobs: list[dict[str, Any]]) -> None:
    for job in jobs:
        if finished(job["name"]):
            continue
        kept = weights_of(job["name"])
        if kept is not None:
            print(job["name"], "trained weights", kept, "need only the export", flush=True)
            continue
        if job.get("finished"):
            raise SystemExit(f"{job['name']}: finished in an earlier kernel, attach its output to skip it")
        if os.environ.get(STATE_REPO):
            print(job["name"], "start", job.get("start", "any"), "state read from the store first", flush=True)
            continue
        path = state_of(job)
        print(job["name"], "start", job.get("start", "any"), "state", path, flush=True)


def model_of(repo: str, revision: str) -> Any:
    import torch
    from transformers import AutoModelForSequenceClassification

    return AutoModelForSequenceClassification.from_pretrained(
        repo, revision=revision, num_labels=2, torch_dtype=torch.float32
    )


def tokenizer_of(repo: str, revision: str) -> Any:
    from transformers import AutoTokenizer

    if "deberta" in repo:
        repo, revision = TOKENIZERS["deberta"]
    return AutoTokenizer.from_pretrained(repo, revision=revision)


def train(
    job: dict[str, Any],
    pairs: list[tuple[str, str, float]],
    check: list[tuple[str, str, float]],
    session: Any = None,
) -> None:
    import numpy as np
    import torch
    from transformers import get_linear_schedule_with_warmup

    started = time.time()
    checkpoint.deterministic()
    name = job["name"]
    repo, revision, _, batch_size, batch_tokens, rate = MODELS[job["size"]]
    seed = job["seed"]
    torch.manual_seed(seed)
    device = "cuda" if torch.cuda.is_available() else "cpu"
    rng = random.Random(seed)
    if job["flip"]:
        flipper = random.Random(SEED_FLIP)
        chosen = set(flipper.sample(range(len(pairs)), round(job["flip"] * len(pairs))))
        pairs = [(p, c, 1.0 - y if i in chosen else y) for i, (p, c, y) in enumerate(pairs)]
    tokenizer = tokenizer_of(repo, revision)
    encoded = tokenizer(
        [p for p, _, _ in pairs], [c for _, c, _ in pairs], truncation="only_first", max_length=MAX_TOKENS
    )["input_ids"]
    order = list(range(len(pairs)))
    rng.shuffle(order)
    pool = 4096
    batches: list[list[int]] = []
    for start in range(0, len(order), pool):
        chunk = sorted(order[start : start + pool], key=lambda i: len(encoded[i]))
        current: list[int] = []
        for i in chunk:
            longest = len(encoded[i])
            if current and (len(current) == batch_size or (len(current) + 1) * longest > batch_tokens):
                batches.append(current)
                current = []
            current.append(i)
        if current:
            batches.append(current)
    rng.shuffle(batches)
    if job["size"] == "large":
        worst = max(range(len(batches)), key=lambda k: len(batches[k]) * max(len(encoded[i]) for i in batches[k]) ** 2)
        batches.insert(1, batches.pop(worst))
    model = model_of(*((job["init"], "main") if job.get("init") else (repo, revision))).to(device)
    model.train()
    if job["size"] == "large":
        model.gradient_checkpointing_enable()
    optimiser = torch.optim.AdamW(model.parameters(), lr=rate, weight_decay=WEIGHT_DECAY)
    schedule = get_linear_schedule_with_warmup(optimiser, int(len(batches) * WARMUP), len(batches))
    scaler = torch.amp.GradScaler(device, enabled=device == "cuda")
    pad_id = tokenizer.pad_token_id
    targets = [y for _, _, y in pairs]
    recipe = [repo, revision, rate, batches, targets] + ([job["init_sha256"]] if job.get("init") else [])
    plan = hashlib.sha256(json.dumps(recipe).encode()).hexdigest()
    print(name, "plan", plan, "steps", len(batches), flush=True)
    holders = {"model": model, "optimiser": optimiser, "schedule": schedule, "scaler": scaler}
    meta = {"research_only": bool(job.get("research_only"))}
    checkpoints = checkpoint.Checkpointer(OUT / name, plan, holders, session, every=SAVE_SECONDS, meta=meta)
    latest = session.latest() if session else None
    local = None if latest else state_of(job)
    done = checkpoints.resume([local] if local else [])
    checkpoints.signalled = checkpoints.signalled or bool(STOPPED)
    if done < job.get("start", 0):
        raise SystemExit(f"{name}: planned to resume at step {job['start']}, but the store holds step {done}")
    digest = None
    if checkpoints.source is not None:
        digest = sha256(checkpoints.source)
        print(name, "state", checkpoints.source, "sha256", digest, flush=True)
        kind = "restored" if checkpoints.rng_restored else "not saved"
        print(name, "resumed at step", done, "of", len(batches), "random state", kind, flush=True)

    def tensors(rows: list[list[int]]) -> dict[str, Any]:
        width = max(map(len, rows))
        ids = torch.tensor([r + [pad_id] * (width - len(r)) for r in rows]).to(device)
        mask = torch.tensor([[1] * len(r) + [0] * (width - len(r)) for r in rows]).to(device)
        return {"input_ids": ids, "attention_mask": mask}

    def batch_loss(batch: list[int]) -> Any:
        target = torch.tensor([pairs[i][2] for i in batch], dtype=torch.float32).to(device)
        with torch.amp.autocast(device, dtype=torch.float16, enabled=device == "cuda"):
            logits = model(**tensors([encoded[i] for i in batch])).logits
        logp = torch.log_softmax(logits.float(), -1)
        return -(target * logp[:, 1] + (1 - target) * logp[:, 0]).mean()

    if done and job.get("check"):
        model.eval()
        with torch.inference_mode():
            for step, logged in sorted(job["check"].items()):
                value = batch_loss(batches[step]).item()
                print(f"{name} loss check step {step} without dropout {value:.3f} logged in training {logged:.3f}",
                      flush=True)
        model.train()
    window: list[float] = []
    for step, batch in enumerate(batches[done:], done):
        if checkpoints.maybe(step, job.get("stop_at") or 0.0, pause=step == job.get("stop_step")):
            print(name, "paused at step", step, "of", len(batches), flush=True)
            return
        loss = batch_loss(batch)
        scaler.scale(loss).backward()
        scaler.unscale_(optimiser)
        torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
        before = scaler.get_scale()
        scaler.step(optimiser)
        scaler.update()
        optimiser.zero_grad(set_to_none=True)
        if scaler.get_scale() >= before:
            schedule.step()
        value = loss.item()
        window.append(value)
        if step % LOG_EVERY == 0:
            memory = torch.cuda.max_memory_allocated() / 2**30 if device == "cuda" else 0.0
            mean = sum(window) / len(window)
            print(f"{name} step {step}/{len(batches)} loss {value:.3f} mean {mean:.3f} "
                  f"{time.time() - started:.0f}s {memory:.1f}GB", flush=True)
            window = []
        if not math.isfinite(value):
            raise SystemExit(f"{name}: loss is not finite at step {step}")
    model.eval()
    check_ids = tokenizer(
        [p for p, _, _ in check], [c for _, c, _ in check], truncation="only_first", max_length=MAX_TOKENS
    )["input_ids"]
    scores: list[float] = []
    with torch.inference_mode():
        for start in range(0, len(check_ids), 32):
            logits = model(**tensors(check_ids[start : start + 32])).logits.float()
            scores.extend(logits.softmax(-1)[:, 1].cpu().tolist())
    labels = np.array([y >= 0.5 for _, _, y in check])
    accuracy = float((np.array(scores) >= 0.5).astype(int).__eq__(labels).mean())
    model = model.float().cpu()
    job = {**job, "resumed_from": done, "plan": plan, "state_sha256": digest, "rng_restored": checkpoints.rng_restored}
    keep_weights(job, model, tokenizer, check_ids[:PARITY_PAIRS], scores[:PARITY_PAIRS], accuracy)
    print(f"{name} trained accuracy {accuracy:.4f} {time.time() - started:.0f}s", flush=True)


def keep_weights(
    job: dict[str, Any], model: Any, tokenizer: Any, ids: list[list[int]], reference: list[float], accuracy: float
) -> None:
    import torch
    from transformers import AutoModelForSequenceClassification

    name = job["name"]
    dest = OUT / name
    partial = dest / "fp32.partial"
    dest.mkdir(parents=True, exist_ok=True)
    memory(name, "before saving the weights")
    model.save_pretrained(partial)
    with tempfile.TemporaryDirectory() as temp:
        tokenizer.save_pretrained(temp)
        raw = json.loads((Path(temp) / "tokenizer.json").read_text(encoding="utf-8"))
    (dest / "tokenizer.json").write_text(
        json.dumps(padded(raw, tokenizer.pad_token_id, tokenizer.pad_token)), encoding="utf-8"
    )
    reloaded = AutoModelForSequenceClassification.from_pretrained(partial, torch_dtype=torch.float32).state_dict()
    trained = model.state_dict()
    if reloaded.keys() != trained.keys() or not all(torch.equal(trained[key], reloaded[key]) for key in trained):
        raise RuntimeError(f"{name}: the weights read back from disk differ from the trained ones")
    files = {path.name: sha256(path) for path in sorted(partial.iterdir())}
    record = {
        "job": job,
        "accuracy": accuracy,
        "ids": ids,
        "reference": reference,
        "files": files,
        "tokenizer_sha256": sha256(dest / "tokenizer.json"),
    }
    (partial / "record.json").write_text(json.dumps(record), encoding="utf-8")
    os.replace(partial, dest / "fp32")
    print(name, "weights on disk", json.dumps(files), flush=True)
    memory(name, "after saving the weights")


def check_weights(name: str) -> dict[str, Any]:
    dest = OUT / name
    record: dict[str, Any] = json.loads((dest / "fp32" / "record.json").read_text(encoding="utf-8"))
    expected = {dest / "fp32" / file: digest for file, digest in record["files"].items()}
    expected[dest / "tokenizer.json"] = record["tokenizer_sha256"]
    if not any(path.suffix == ".safetensors" for path in expected):
        raise RuntimeError(f"{name}: the record names no weights")
    for path, digest in expected.items():
        if not path.exists() or sha256(path) != digest:
            raise RuntimeError(f"{name}: {path} is missing or differs from its recorded hash")
    return record


def export(name: str) -> None:
    import gc

    import numpy as np
    import onnx
    import onnxruntime
    import torch
    from onnxruntime.quantization import QuantType, quantize_dynamic
    from transformers import AutoModelForSequenceClassification

    dest = OUT / name
    fp32 = dest / "fp32"
    record = check_weights(name)
    job, ids, reference = record["job"], record["ids"], np.array(record["reference"])
    repo, revision, licence = MODELS[job["size"]][:3]
    print(name, "export with onnx", onnx.__version__, "onnxruntime", onnxruntime.__version__, flush=True)
    memory(name, "export start")
    model = AutoModelForSequenceClassification.from_pretrained(
        fp32, torch_dtype=torch.float32, attn_implementation="eager"
    )
    model.config.return_dict = "deberta" not in repo
    model.eval()
    memory(name, "weights loaded")
    temp = Path(tempfile.mkdtemp(prefix=f"{name}-onnx-"))
    full = temp / "model.onnx"
    dummy = torch.ones((1, 16), dtype=torch.long)
    torch.onnx.export(
        model,
        (dummy, torch.ones_like(dummy)),
        str(full),
        input_names=["input_ids", "attention_mask"],
        output_names=["logits"],
        dynamic_axes={"input_ids": {0: "batch", 1: "seq"}, "attention_mask": {0: "batch", 1: "seq"}},
        opset_version=OPSET,
        dynamo=False,
    )
    model.config.to_json_file(dest / "config.json")
    del model
    gc.collect()
    memory(name, "ONNX written")
    small = dest / "model.onnx"
    graph = onnx.load(str(full))
    wide = [n.name for n in graph.graph.node if n.op_type == "MatMul"
            and (("/output/dense" in n.name and "/attention/" not in n.name) or "/mlp/Wo" in n.name)]
    del graph
    gc.collect()
    if not wide:
        raise RuntimeError("no feed-forward output layers found in the exported graph")
    quantize_dynamic(str(full), str(small), weight_type=QuantType.QInt8, per_channel=True,
                     reduce_range=True, nodes_to_exclude=wide)
    gc.collect()
    memory(name, "INT8 written")
    session = onnxruntime.InferenceSession(str(small), providers=["CPUExecutionProvider"])
    scores = []
    for row in ids:
        feed = {"input_ids": np.array([row]), "attention_mask": np.ones((1, len(row)), dtype=np.int64)}
        logits = session.run(None, feed)[0]
        exp = np.exp(logits - logits.max(-1, keepdims=True))
        scores.append(float(exp[0, 1] / exp[0].sum()))
    scores = np.array(scores)

    def ranks(values: Any) -> Any:
        return np.argsort(np.argsort(values))

    parity = {
        "pairs": len(ids),
        "spearman": round(float(np.corrcoef(ranks(scores), ranks(reference))[0, 1]), 5),
        "largest_gap": round(float(np.abs(scores - reference).max()), 4),
        "mean_gap": round(float(np.abs(scores - reference).mean()), 4),
    }
    print(name, "parity", json.dumps(parity), flush=True)
    memory(name, "INT8 scored")
    backend = {
        "name": name,
        "input": "pair",
        "output": "sequence",
        "supported_index": 1,
        "max_tokens": MAX_TOKENS,
        "thresholds": {"supported": 0.5, "partial": 0.2},
        "margin": 0.35,
        "licence": licence,
        "source": f"https://huggingface.co/{repo}",
        "revision": revision,
        "onnx_sha256": sha256(small),
    }
    (dest / "backend.json").write_text(json.dumps(backend, indent=2) + "\n", encoding="utf-8")
    digest = sha256(full)
    shutil.move(str(full), fp32 / "model.onnx")
    shutil.rmtree(temp)
    if sha256(fp32 / "model.onnx") != digest:
        raise RuntimeError(f"{name}: the FP32 ONNX file changed while it was moved")
    check_weights(name)
    written = json.loads((dest / "backend.json").read_text(encoding="utf-8"))
    if sha256(small) != written["onnx_sha256"] or not (dest / "config.json").stat().st_size:
        raise RuntimeError(f"{name}: the exported files on disk are not the ones written")
    done = {**job, "validation_accuracy": round(record["accuracy"], 4), "parity": parity,
            "weights_sha256": record["files"], "fp32_onnx_sha256": digest}
    partial = dest / "train.json.partial"
    partial.write_text(json.dumps(done, indent=2) + "\n", encoding="utf-8")
    os.replace(partial, dest / "train.json")
    (dest / "state.pt").unlink(missing_ok=True)
    print(f"{name} done accuracy {record['accuracy']:.4f}", flush=True)


def teach(job: dict[str, Any], path: Path, session: Any = None) -> None:
    rows = [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]
    pairs = [(r[0], r[1], r[2]) for r in rows[VALIDATION:]]
    check = [(r[0], r[1], r[2]) for r in rows[:VALIDATION]]
    if session is None:
        train(job, pairs, check)
        return
    try:
        train(job, pairs, check, session)
    finally:
        session.wait(strict=False)


def guarded(note: Path, session: Any, target: Any, *args: Any) -> None:
    try:
        if session:
            session.start()
        target(*args)
    except checkpoint.Interrupted as error:
        print(error, flush=True)
        raise SystemExit(INTERRUPTED) from error
    except BaseException as error:
        note.write_text(repr(error), encoding="utf-8")
        raise


def stage(label: str, note: Path, session: Any, target: Any, *args: Any) -> None:
    import multiprocessing

    note.unlink(missing_ok=True)
    context = multiprocessing.get_context("fork")
    process = context.Process(target=guarded, args=(note, session, target, *args))
    process.start()
    process.join()
    if process.exitcode == INTERRUPTED:
        STOPPED.append(INTERRUPTED)
        return
    if process.exitcode:
        reason = note.read_text(encoding="utf-8") if note.exists() else ending(process.exitcode)
        raise RuntimeError(f"{label} failed: {reason}")


def attempt(job: dict[str, Any], data: dict[str, Path], notes: Path) -> str:
    name = job["name"]
    if finished(name):
        return "already finished in an earlier run"
    if not os.environ.get(STATE_REPO):
        return produce(job, data, notes, None)
    session = store.open_run(name, FOUND.service, heartbeat=None)
    if session is None:
        return "held by another job"
    try:
        if session.finished():
            return "already finished in the store"
        outcome = produce(job, data, notes, session)
        if outcome == "finished":
            session.done(OUT / name)
        return outcome
    finally:
        session.close()


def produce(job: dict[str, Any], data: dict[str, Path], notes: Path, session: Any) -> str:
    import fcntl

    name = job["name"]
    dest = OUT / name
    kept = weights_of(name)
    if kept is not None:
        shutil.copytree(kept / "fp32", dest / "fp32")
        shutil.copy(kept / "tokenizer.json", dest / "tokenizer.json")
    else:
        if job.get("stop_at") and time.time() > job["stop_at"]:
            return "not started, out of time"
        stage("training", notes / f"{name}.error", session, teach, job, data[job["arm"]], session)
        if not (dest / "fp32" / "record.json").exists():
            if (dest / "state.pt").exists():
                return "paused"
            if STOPPED:
                return "stopped by a signal before the first checkpoint"
            if job.get("stop_at"):
                return "not started, out of time"
            raise RuntimeError("training ended with neither weights nor a saved state")
    with (notes / "export.lock").open("w") as lock:
        while True:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                if session:
                    session.keep()
                time.sleep(EXPORT_WAIT)
        stage("export", notes / f"{name}.error", session, export, name)
    if not (dest / "train.json").exists():
        raise RuntimeError("the export ended without train.json")
    return "finished"


def left(name: str) -> str:
    kept = [file for file in ("fp32/record.json", "state.pt") if (OUT / name / file).exists()]
    return f"kept in the output: {', '.join(kept) or 'nothing'}"


def report(name: str, reason: str) -> None:
    text = f"{reason}; {left(name)}"
    print(name, "failed", text, flush=True)
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / f"{name}.failed").write_text(text + "\n", encoding="utf-8")


def worker(gpu: int, jobs: Any, data: dict[str, Path], notes: Path) -> None:
    os.environ["CUDA_VISIBLE_DEVICES"] = str(gpu)
    while True:
        job = jobs.get()
        if job is None or STOPPED:
            return
        name = job["name"]
        note = notes / f"{name}.outcome"
        note.write_text(RUNNING, encoding="utf-8")
        try:
            outcome = attempt(job, data, notes)
        except BaseException as error:
            report(name, repr(error))
            outcome = FAILED
        note.write_text(outcome, encoding="utf-8")


def run(jobs: list[dict[str, Any]], data: dict[str, Path]) -> None:
    import multiprocessing

    context = multiprocessing.get_context("fork")
    queue = context.Queue()
    gpus = int(os.popen("nvidia-smi -L 2>/dev/null | wc -l").read()) or 1
    for job in jobs:
        queue.put(job)
    for _ in range(gpus):
        queue.put(None)
    notes = Path(tempfile.mkdtemp(prefix="btm-run-"))
    workers = [context.Process(target=worker, args=(g, queue, data, notes)) for g in range(gpus)]
    before = signal.signal(signal.SIGTERM, lambda number, _: STOPPED.append(number))
    for process in workers:
        process.start()
    for process in workers:
        process.join()
    signal.signal(signal.SIGTERM, before)
    lost = [f"worker {gpu} {ending(process.exitcode)}" for gpu, process in enumerate(workers) if process.exitcode]
    bad = []
    for job in jobs:
        name = job["name"]
        note = notes / f"{name}.outcome"
        outcome = note.read_text(encoding="utf-8") if note.exists() else NEVER
        print(name, "outcome", outcome, flush=True)
        if outcome in (RUNNING, NEVER):
            report(name, f"{outcome} when the workers ended ({', '.join(lost) or 'no worker died'})")
        if outcome in (RUNNING, NEVER, FAILED):
            bad.append(name)
    shutil.rmtree(notes)
    if bad or lost or STOPPED:
        queue.cancel_join_thread()
        stopped = ", stopped by a signal" if STOPPED else ""
        raise SystemExit(f"failed jobs: {bad}, lost workers: {lost}{stopped}")

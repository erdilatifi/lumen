import hashlib
import json
import math
import os
import random
import shutil
import time
from pathlib import Path
from typing import Any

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
OUT = Path("/kaggle/working")
INPUT = Path("/kaggle/input")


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


def state_of(job: dict[str, Any]) -> Path | None:
    import torch

    name = job["name"]
    saved = sorted(INPUT.rglob(f"{name}/state.pt"))
    if len(saved) > 1:
        raise SystemExit(f"{name}: {len(saved)} saved states found, expected at most one: {saved}")
    if "start" not in job:
        return saved[0] if saved else None
    start = job["start"]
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
        if any(INPUT.rglob(f"{job['name']}/train.json")):
            continue
        path = state_of(job)
        print(job["name"], "start", job.get("start", "any"), "state", path, flush=True)


def save_state(path: Path, holders: dict[str, Any], plan: str, step: int) -> None:
    import torch

    path.parent.mkdir(parents=True, exist_ok=True)
    rng = {"cpu": torch.get_rng_state()}
    if torch.cuda.is_available():
        rng["cuda"] = torch.cuda.get_rng_state_all()
    kept = {key: holder.state_dict() for key, holder in holders.items()}
    partial = path.with_name(path.name + ".partial")
    torch.save({**kept, "plan": plan, "step": step, "rng": rng}, partial)
    os.replace(partial, path)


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


def train(job: dict[str, Any], pairs: list[tuple[str, str, float]], check: list[tuple[str, str, float]]) -> None:
    import numpy as np
    import torch
    from transformers import get_linear_schedule_with_warmup

    started = time.time()
    name = job["name"]
    repo, revision, licence, batch_size, batch_tokens, rate = MODELS[job["size"]]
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
    model = model_of(repo, revision).to(device)
    model.train()
    if job["size"] == "large":
        model.gradient_checkpointing_enable()
    optimiser = torch.optim.AdamW(model.parameters(), lr=rate, weight_decay=WEIGHT_DECAY)
    schedule = get_linear_schedule_with_warmup(optimiser, int(len(batches) * WARMUP), len(batches))
    scaler = torch.amp.GradScaler(device, enabled=device == "cuda")
    pad_id = tokenizer.pad_token_id
    targets = [y for _, _, y in pairs]
    plan = hashlib.sha256(json.dumps([repo, revision, rate, batches, targets]).encode()).hexdigest()
    print(name, "plan", plan, "steps", len(batches), flush=True)
    holders = {"model": model, "optimiser": optimiser, "schedule": schedule, "scaler": scaler}
    done = 0
    digest = None
    restore = None
    saved = state_of(job)
    if saved is not None:
        digest = sha256(saved)
        print(name, "state", saved, "sha256", digest, flush=True)
        state = torch.load(saved, map_location="cpu", weights_only=True)
        if state["plan"] != plan:
            raise SystemExit(f"{name}: {saved} was made with other data or settings")
        for key, holder in holders.items():
            holder.load_state_dict(state[key])
        done = state["step"]
        restore = state.get("rng")
        del state
        kind = "restored" if restore else "not saved"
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
    if restore is not None:
        torch.set_rng_state(restore["cpu"])
        if device == "cuda" and "cuda" in restore:
            torch.cuda.set_rng_state_all(restore["cuda"])
    path = OUT / name / "state.pt"
    last_save = time.time()
    window: list[float] = []
    for step, batch in enumerate(batches[done:], done):
        if (job.get("stop_at") and time.time() > job["stop_at"]) or step == job.get("stop_step"):
            if step:
                save_state(path, holders, plan, step)
            print(name, "paused at step", step, "of", len(batches), flush=True)
            return
        if step > done and time.time() - last_save >= SAVE_SECONDS:
            save_state(path, holders, plan, step)
            last_save = time.time()
            print(name, "saved at step", step, flush=True)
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
    job = {**job, "resumed_from": done, "plan": plan, "state_sha256": digest}
    export(job, model, tokenizer, check_ids[:136], np.array(scores[:136]), accuracy, licence, repo, revision)
    path.unlink(missing_ok=True)
    print(f"{name} done accuracy {accuracy:.4f} {time.time() - started:.0f}s", flush=True)


def export(
    job: dict[str, Any], model: Any, tokenizer: Any, ids: list[list[int]], reference: Any,
    accuracy: float, licence: str, repo: str, revision: str,
) -> None:
    import numpy as np
    import onnx
    import onnxruntime
    import torch
    from onnxruntime.quantization import QuantType, quantize_dynamic
    from transformers import AutoModelForSequenceClassification

    name = job["name"]
    dest = OUT / name
    dest.mkdir(parents=True, exist_ok=True)
    checkpoint = Path(f"/tmp/{name}-fp32")
    model.save_pretrained(checkpoint)
    model = AutoModelForSequenceClassification.from_pretrained(
        checkpoint, torch_dtype=torch.float32, attn_implementation="eager"
    )
    model.config.return_dict = "deberta" not in repo
    model.eval()
    full = Path(f"/tmp/{name}-onnx")
    full.mkdir(exist_ok=True)
    dummy = torch.ones((1, 16), dtype=torch.long)
    torch.onnx.export(
        model,
        (dummy, torch.ones_like(dummy)),
        str(full / "model.onnx"),
        input_names=["input_ids", "attention_mask"],
        output_names=["logits"],
        dynamic_axes={"input_ids": {0: "batch", 1: "seq"}, "attention_mask": {0: "batch", 1: "seq"}},
        opset_version=OPSET,
        dynamo=False,
    )
    small = dest / "model.onnx"
    wide = [n.name for n in onnx.load(str(full / "model.onnx")).graph.node if n.op_type == "MatMul"
            and (("/output/dense" in n.name and "/attention/" not in n.name) or "/mlp/Wo" in n.name)]
    if not wide:
        raise RuntimeError("no feed-forward output layers found in the exported graph")
    quantize_dynamic(str(full / "model.onnx"), str(small), weight_type=QuantType.QInt8, per_channel=True,
                     reduce_range=True, nodes_to_exclude=wide)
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
    tokenizer.save_pretrained(f"/tmp/{name}-tokenizer")
    raw = json.loads(Path(f"/tmp/{name}-tokenizer/tokenizer.json").read_text(encoding="utf-8"))
    (dest / "tokenizer.json").write_text(
        json.dumps(padded(raw, tokenizer.pad_token_id, tokenizer.pad_token)), encoding="utf-8"
    )
    model.config.to_json_file(dest / "config.json")
    record = {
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
    (dest / "backend.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    (dest / "train.json").write_text(
        json.dumps({**job, "validation_accuracy": round(accuracy, 4), "parity": parity}, indent=2) + "\n",
        encoding="utf-8",
    )
    shutil.move(checkpoint, dest / "fp32")
    shutil.move(str(full / "model.onnx"), dest / "fp32" / "model.onnx")
    shutil.rmtree(full)
    print(name, "parity", json.dumps(parity), flush=True)


def worker(gpu: int, jobs: Any, data: dict[str, Path]) -> None:
    os.environ["CUDA_VISIBLE_DEVICES"] = str(gpu)
    while True:
        job = jobs.get()
        if job is None:
            return
        if any(INPUT.rglob(f"{job['name']}/train.json")):
            print(job["name"], "already finished in an earlier run", flush=True)
            continue
        if job.get("stop_at") and time.time() > job["stop_at"]:
            print(job["name"], "not started, out of time", flush=True)
            continue
        rows = [json.loads(x) for x in data[job["arm"]].read_text(encoding="utf-8").splitlines()]
        pairs = [(r[0], r[1], r[2]) for r in rows[VALIDATION:]]
        check = [(r[0], r[1], r[2]) for r in rows[:VALIDATION]]
        try:
            train(job, pairs, check)
        except BaseException as error:
            print(job["name"], "failed", repr(error), flush=True)
            (OUT / f"{job['name']}.failed").write_text(repr(error))


def run(jobs: list[dict[str, Any]], data: dict[str, Path]) -> None:
    import multiprocessing

    context = multiprocessing.get_context("fork")
    queue = context.Queue()
    gpus = int(os.popen("nvidia-smi -L 2>/dev/null | wc -l").read()) or 1
    for job in jobs:
        queue.put(job)
    for _ in range(gpus):
        queue.put(None)
    workers = [context.Process(target=worker, args=(g, queue, data)) for g in range(gpus)]
    for process in workers:
        process.start()
    for process in workers:
        process.join()
    failed = sorted(p.name for p in OUT.glob("*.failed"))
    if failed:
        raise SystemExit(f"failed jobs: {failed}")

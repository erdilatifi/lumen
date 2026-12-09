import hashlib
import json
import random
from pathlib import Path
from typing import Any

import numpy as np
import torch
from datasets import load_dataset
from huggingface_hub import model_info
from onnxruntime import InferenceSession
from onnxruntime.quantization import QuantType, quantize_dynamic
from transformers import AutoModelForSequenceClassification, AutoTokenizer, get_linear_schedule_with_warmup

SEED = 0
BASES = {
    "lumen-ground-small": "cross-encoder/nli-deberta-v3-small",
    "lumen-ground-xsmall": "cross-encoder/nli-deberta-v3-xsmall",
}
MNLI = "nyu-mll/multi_nli"
SNLI = "stanfordnlp/snli"
MNLI_SAMPLE = 60000
SNLI_SAMPLE = 30000
VALIDATION_SHARE = 0.1
VALIDATION_MNLI = 2000
REPEAT = 3
EPOCHS = 2
BATCH = 32
BATCH_TOKENS = 6000
RATE = 2e-5
MAX_TOKENS = 512
MARGIN = 0.05
OUT = Path("/kaggle/working")

Pair = tuple[str, str, int]


def nli(name: str, split: str, size: int, rng: random.Random) -> list[Pair]:
    rows = load_dataset(name, split=split, revision=model_revision(name))
    keep = [i for i, label in enumerate(rows["label"]) if label >= 0]
    chosen = rows.select(rng.sample(keep, size))
    return [(r["premise"], r["hypothesis"], int(r["label"] == 0)) for r in chosen]


def model_revision(dataset: str) -> str:
    from huggingface_hub import dataset_info

    revision = dataset_info(dataset).sha
    print(dataset, revision, flush=True)
    return str(revision)


def generated(rng: random.Random) -> tuple[list[Pair], list[Pair]]:
    path = next(Path("/kaggle/input").rglob("items.jsonl"))
    items = [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]
    documents = sorted({i["document"] for i in items})
    held = set(rng.sample(documents, int(len(documents) * VALIDATION_SHARE)))
    train = [(i["premise"], i["claim"], i["label"]) for i in items if i["document"] not in held]
    check = [(i["premise"], i["claim"], i["label"]) for i in items if i["document"] in held]
    print("generated", len(train), "train", len(check), "validation", flush=True)
    return train, check


def balanced(labels: np.ndarray, predicted: np.ndarray) -> float:
    return float((predicted[labels == 1].mean() + 1 - predicted[labels == 0].mean()) / 2)


def best_cut(labels: np.ndarray, scores: np.ndarray) -> tuple[float, float]:
    cuts = np.arange(0.05, 0.96, 0.01)
    values = [balanced(labels, scores >= c) for c in cuts]
    at = int(np.argmax(values))
    return round(float(cuts[at]), 2), values[at]


def two_class(model: Any) -> None:
    labels = {str(v).lower(): int(k) for k, v in model.config.id2label.items()}
    entail = labels["entailment"]
    rest = [i for i in range(3) if i != entail]
    old = model.classifier
    new = torch.nn.Linear(old.in_features, 2)
    with torch.no_grad():
        new.weight[0], new.bias[0] = old.weight[rest].mean(0), old.bias[rest].mean()
        new.weight[1], new.bias[1] = old.weight[entail], old.bias[entail]
    model.classifier = new
    model.num_labels = 2
    model.config.id2label = {0: "unsupported", 1: "supported"}
    model.config.label2id = {"unsupported": 0, "supported": 1}


def encode(tokenizer: Any, pairs: list[Pair]) -> Any:
    return tokenizer(
        [p for p, _, _ in pairs],
        [c for _, c, _ in pairs],
        truncation="only_first",
        max_length=MAX_TOKENS,
        padding=True,
        return_tensors="pt",
    )


def fit(model: Any, tokenizer: Any, pairs: list[Pair]) -> None:
    rng = random.Random(SEED)
    sizes = tokenizer(
        [p for p, _, _ in pairs], [c for _, c, _ in pairs], truncation="only_first", max_length=MAX_TOKENS
    )
    lengths = [len(ids) for ids in sizes["input_ids"]]
    order = sorted(range(len(pairs)), key=lambda i: lengths[i])
    batches: list[list[Pair]] = []
    current: list[int] = []
    for i in order:
        if current and (len(current) == BATCH or (len(current) + 1) * lengths[i] > BATCH_TOKENS):
            batches.append([pairs[j] for j in current])
            current = []
        current.append(i)
    batches.append([pairs[j] for j in current])
    optimiser = torch.optim.AdamW(model.parameters(), lr=RATE, weight_decay=0.01)
    steps = EPOCHS * len(batches)
    schedule = get_linear_schedule_with_warmup(optimiser, steps // 10, steps)
    model.cuda().train()
    for epoch in range(EPOCHS):
        rng.shuffle(batches)
        for step, batch in enumerate(batches):
            inputs = {k: v.cuda() for k, v in encode(tokenizer, batch).items() if k != "token_type_ids"}
            loss = model(**inputs, labels=torch.tensor([y for _, _, y in batch]).cuda()).loss
            loss.backward()
            torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
            optimiser.step()
            schedule.step()
            optimiser.zero_grad()
            if step % 500 == 0:
                print(f"epoch {epoch} step {step} of {len(batches)} loss {loss.item():.3f}", flush=True)
    model.cpu().eval()


def torch_scores(model: Any, tokenizer: Any, pairs: list[Pair]) -> np.ndarray:
    out = []
    model.cuda().eval()
    with torch.inference_mode():
        for start in range(0, len(pairs), BATCH):
            inputs = {k: v.cuda() for k, v in encode(tokenizer, pairs[start : start + BATCH]).items()}
            inputs.pop("token_type_ids", None)
            out.extend(model(**inputs).logits.softmax(-1)[:, 1].cpu().tolist())
    model.cpu()
    return np.array(out)


def onnx_scores(path: Path, tokenizer: Any, pairs: list[Pair]) -> np.ndarray:
    session = InferenceSession(str(path), providers=["CPUExecutionProvider"])
    out = []
    for pair in pairs:
        inputs = encode(tokenizer, [pair])
        feed = {k: inputs[k].numpy() for k in ("input_ids", "attention_mask")}
        logits = session.run(None, feed)[0]
        exp = np.exp(logits - logits.max(-1, keepdims=True))
        out.append(float(exp[0, 1] / exp[0].sum()))
    return np.array(out)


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


def export(name: str, model: Any, tokenizer: Any, revision: str, check: list[Pair]) -> dict[str, Any]:
    dest = OUT / name
    dest.mkdir(parents=True, exist_ok=True)
    full = Path(f"/tmp/{name}.onnx")
    ids = torch.ones((1, 8), dtype=torch.long)
    torch.onnx.export(
        model,
        (ids, torch.ones_like(ids)),
        str(full),
        input_names=["input_ids", "attention_mask"],
        output_names=["logits"],
        dynamic_axes={"input_ids": {0: "batch", 1: "seq"}, "attention_mask": {0: "batch", 1: "seq"}},
        opset_version=14,
        dynamo=False,
    )
    small = dest / "model.onnx"
    quantize_dynamic(full, small, weight_type=QuantType.QInt8, per_channel=True, reduce_range=True)
    tokenizer.save_pretrained(f"/tmp/{name}-tokenizer")
    raw = json.loads(Path(f"/tmp/{name}-tokenizer/tokenizer.json").read_text(encoding="utf-8"))
    (dest / "tokenizer.json").write_text(
        json.dumps(padded(raw, tokenizer.pad_token_id, tokenizer.pad_token)), encoding="utf-8"
    )
    model.config.to_json_file(dest / "config.json")
    labels = np.array([y for _, _, y in check])
    quantised = onnx_scores(small, tokenizer, check)
    reference = torch_scores(model, tokenizer, check)
    cut, value = best_cut(labels, quantised)
    parity = {
        "mean_abs_gap": round(float(np.abs(quantised - reference).mean()), 4),
        "decision_agreement": round(float(((quantised >= cut) == (reference >= cut)).mean()), 4),
        "bacc_int8": round(value, 4),
        "bacc_fp32_same_cut": round(balanced(labels, reference >= cut), 4),
    }
    record = {
        "name": name,
        "input": "pair",
        "output": "sequence",
        "supported_index": 1,
        "max_tokens": MAX_TOKENS,
        "thresholds": {"supported": cut, "partial": min(0.2, round(cut * 0.4, 2))},
        "margin": MARGIN,
        "licence": "Apache-2.0",
        "source": f"https://huggingface.co/{BASES[name]}",
        "revision": revision,
        "onnx_sha256": hashlib.sha256(small.read_bytes()).hexdigest(),
        "parity": parity,
    }
    (dest / "backend.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    return record


def main() -> None:
    rng = random.Random(SEED)
    torch.manual_seed(SEED)
    train, check = generated(rng)
    base = nli(MNLI, "train", MNLI_SAMPLE, rng) + nli(SNLI, "train", SNLI_SAMPLE, rng)
    check += nli(MNLI, "validation_matched", VALIDATION_MNLI, rng)
    pairs = base + train * REPEAT
    print("training pairs", len(pairs), "supported share", round(float(np.mean([y for *_, y in pairs])), 3))
    for name, repo in BASES.items():
        revision = str(model_info(repo).sha)
        print(name, repo, revision, flush=True)
        tokenizer = AutoTokenizer.from_pretrained(repo, revision=revision)
        model = AutoModelForSequenceClassification.from_pretrained(repo, revision=revision, torch_dtype=torch.float32)
        two_class(model)
        fit(model, tokenizer, pairs)
        print(json.dumps(export(name, model, tokenizer, revision, check)), flush=True)


if __name__ == "__main__":
    main()

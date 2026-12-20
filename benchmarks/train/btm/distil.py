import json
import multiprocessing
from pathlib import Path

import student

TEACHER = "btm-b4-teacher-s0"
SIZE = "large"
BATCH = 64
TOKENS = 16000
OUT = Path("/tmp/soft.jsonl")


def one(pattern: str) -> Path:
    paths = sorted(student.INPUT.rglob(pattern))
    if len(paths) != 1:
        raise SystemExit(f"expected one {pattern}, found {len(paths)}")
    return paths[0]


def batches(lengths: list[int]) -> list[list[int]]:
    out: list[list[int]] = []
    current: list[int] = []
    for i in sorted(range(len(lengths)), key=lambda i: lengths[i]):
        if current and (len(current) == BATCH or (len(current) + 1) * lengths[i] > TOKENS):
            out.append(current)
            current = []
        current.append(i)
    if current:
        out.append(current)
    return out


def score(checkpoint: Path, pairs: list[dict], out: Path) -> None:
    import torch
    from transformers import AutoModelForSequenceClassification

    device = "cuda" if torch.cuda.is_available() else "cpu"
    tokenizer = student.tokenizer_of(*student.MODELS[SIZE][:2])
    ids = tokenizer(
        [p["premise"] for p in pairs], [p["claim"] for p in pairs], truncation="only_first",
        max_length=student.MAX_TOKENS,
    )["input_ids"]
    model = AutoModelForSequenceClassification.from_pretrained(checkpoint, torch_dtype=torch.float32)
    model = model.to(device).eval()
    pad = tokenizer.pad_token_id
    scores = [0.0] * len(pairs)
    with torch.inference_mode(), torch.amp.autocast(device, dtype=torch.float16, enabled=device == "cuda"):
        for batch in batches([len(x) for x in ids]):
            width = max(len(ids[i]) for i in batch)
            tokens = torch.tensor([ids[i] + [pad] * (width - len(ids[i])) for i in batch]).to(device)
            mask = torch.tensor([[1] * len(ids[i]) + [0] * (width - len(ids[i])) for i in batch]).to(device)
            logits = model(input_ids=tokens, attention_mask=mask).logits.float()
            for i, value in zip(batch, logits.softmax(-1)[:, 1].tolist(), strict=True):
                scores[i] = value
    with out.open("w", encoding="utf-8") as handle:
        for pair, value in zip(pairs, scores, strict=True):
            handle.write(json.dumps([pair["premise"], pair["claim"], round(value, 4)]) + "\n")


def soft_pairs() -> list[tuple[str, str, float]]:
    pairs = [json.loads(x) for x in one("pairs.jsonl").read_text(encoding="utf-8").splitlines()]
    checkpoint = one(f"{TEACHER}/fp32/config.json").parent
    process = multiprocessing.get_context("fork").Process(target=score, args=(checkpoint, pairs, OUT))
    process.start()
    process.join()
    if process.exitcode:
        raise SystemExit(f"teacher scoring failed with {process.exitcode}")
    rows = [tuple(json.loads(x)) for x in OUT.read_text(encoding="utf-8").splitlines()]
    share = sum(y >= 0.5 for _, _, y in rows) / len(rows)
    print("teacher labelled", len(rows), "pairs, supported share", round(share, 3), flush=True)
    return rows

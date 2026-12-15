import argparse
import hashlib
import json
import re
import statistics
import time
from pathlib import Path

import numpy as np
import onnx
import onnxruntime as ort
from onnxruntime.quantization import QuantType, quantize_dynamic
from tokenizers import Tokenizer

LONG_CONTEXTS = 6
TARGET = 0.03
INNER_TARGET = 0.02


def is_quantized(path: Path) -> bool:
    ops = {n.op_type for n in onnx.load(str(path), load_external_data=False).graph.node}
    return bool(ops & {"MatMulInteger", "DynamicQuantizeLinear", "QuantizeLinear", "QLinearMatMul"})


def find_fp32(folder: Path) -> Path:
    candidates = sorted(folder.glob("*.onnx"), key=lambda p: -p.stat().st_size)
    for path in candidates:
        if not is_quantized(path):
            return path
    raise SystemExit(f"no FP32 onnx in {folder}: {[p.name for p in candidates]}")


def from_hub(repo: str, dest: Path) -> Path:
    import torch
    from transformers import AutoModelForSequenceClassification, AutoTokenizer

    tokenizer = AutoTokenizer.from_pretrained(repo)
    model = AutoModelForSequenceClassification.from_pretrained(repo, torch_dtype=torch.float32, attn_implementation="eager").eval()
    model.config.return_dict = "deberta" not in repo
    dest.mkdir(parents=True, exist_ok=True)
    dummy = torch.ones((1, 16), dtype=torch.long)
    torch.onnx.export(
        model,
        (dummy, torch.ones_like(dummy)),
        str(dest / "fp32.onnx"),
        input_names=["input_ids", "attention_mask"],
        output_names=["logits"],
        dynamic_axes={"input_ids": {0: "batch", 1: "seq"}, "attention_mask": {0: "batch", 1: "seq"}},
        opset_version=17,
        dynamo=False,
    )
    tokenizer.save_pretrained(dest / "tok")
    (dest / "tokenizer.json").write_bytes((dest / "tok" / "tokenizer.json").read_bytes())
    model.config.to_json_file(dest / "config.json")
    labels = {int(k): v.lower() for k, v in model.config.id2label.items()}
    index = next((k for k, v in labels.items() if v == "entailment"), 1)
    record = {"name": repo.replace("/", "-"), "supported_index": index, "max_tokens": 512, "source": repo}
    (dest / "backend.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    return dest


def pairs(count: int, seed: int) -> list[tuple[str, str]]:
    from datasets import load_dataset

    rows = load_dataset("nyu-mll/multi_nli", split="validation_matched").shuffle(seed=seed).select(range(count * 2))
    rows = list(rows)
    short = [(r["premise"], r["hypothesis"]) for r in rows[:count]]
    rest = rows[count:]
    long = []
    for i in range(count // 3):
        context = " ".join(r["premise"] for r in rest[i * LONG_CONTEXTS : (i + 1) * LONG_CONTEXTS])
        long.append((context, rest[i * LONG_CONTEXTS]["hypothesis"]))
    return short + long


class Scorer:
    def __init__(self, folder: Path, threads: int):
        record = json.loads((folder / "backend.json").read_text(encoding="utf-8"))
        self.index = int(record["supported_index"])
        self.max_tokens = int(record["max_tokens"])
        self.tokenizer = Tokenizer.from_file(str(folder / "tokenizer.json"))
        self.tokenizer.enable_truncation(max_length=self.max_tokens, strategy="only_first")
        self.threads = threads

    def encode(self, data: list[tuple[str, str]]) -> list[list[int]]:
        return [self.tokenizer.encode(premise, claim).ids for premise, claim in data]

    def session(self, path: Path) -> ort.InferenceSession:
        options = ort.SessionOptions()
        options.intra_op_num_threads = self.threads
        return ort.InferenceSession(str(path), options, providers=["CPUExecutionProvider"])

    def run(self, session: ort.InferenceSession, ids: list[int]) -> tuple[float, float]:
        names = {i.name for i in session.get_inputs()}
        feed = {
            "input_ids": np.array([ids], dtype=np.int64),
            "attention_mask": np.ones((1, len(ids)), dtype=np.int64),
            "token_type_ids": np.zeros((1, len(ids)), dtype=np.int64),
        }
        started = time.perf_counter()
        logits = session.run(None, {k: v for k, v in feed.items() if k in names})[0][0]
        seconds = time.perf_counter() - started
        shifted = np.exp(logits - logits.max())
        return float(shifted[self.index] / shifted.sum()), seconds

    def scores(self, path: Path, encoded: list[list[int]]) -> tuple[np.ndarray, float]:
        session = self.session(path)
        self.run(session, encoded[0])
        out = [self.run(session, ids) for ids in encoded]
        return np.array([p for p, _ in out]), statistics.median(s for _, s in out) * 1000


def spearman(a: np.ndarray, b: np.ndarray) -> float:
    ranks = [np.argsort(np.argsort(v)) for v in (a, b)]
    return float(np.corrcoef(*ranks)[0, 1])


def gaps(candidate: np.ndarray, reference: np.ndarray) -> dict[str, float]:
    return {
        "max_abs_diff": round(float(np.abs(candidate - reference).max()), 4),
        "mean_abs_diff": round(float(np.abs(candidate - reference).mean()), 4),
        "spearman": round(spearman(candidate, reference), 4),
    }


def matmuls(path: Path) -> list[str]:
    graph = onnx.load(str(path), load_external_data=False).graph
    return [n.name for n in graph.node if n.op_type == "MatMul"]


LAYER = re.compile(r"layers?[._](\d+)[/._]")


def group_of(name: str) -> str:
    found = LAYER.search(name)
    if not found:
        return "head"
    layer = int(found.group(1))
    lowered = name.lower()
    if "intermediate" in lowered or "mlp/wi" in lowered:
        part = "ffn-in"
    elif "output/dense" in lowered and "attention" not in lowered or "mlp/wo" in lowered:
        part = "ffn-out"
    else:
        part = "attn"
    return f"layer{layer:02d}-{part}"


def quantize(source: Path, target: Path, exclude: list[str], per_channel: bool, reduce_range: bool, weight=QuantType.QInt8) -> Path:
    quantize_dynamic(
        str(source),
        str(target),
        per_channel=per_channel,
        reduce_range=reduce_range,
        weight_type=weight,
        nodes_to_exclude=exclude,
    )
    return target


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("source", help="a folder with an FP32 onnx and tokenizer, or a Hugging Face repo id")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--pairs", type=int, default=96)
    parser.add_argument("--export", type=Path)
    parser.add_argument("--threads", type=int, default=2)
    parser.add_argument("--work", type=Path, default=Path("/tmp/int8-work"))
    args = parser.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)
    folder = Path(args.source)
    if not folder.is_dir():
        folder = from_hub(args.source, args.work / "hub")
    fp32 = find_fp32(folder)
    scorer = Scorer(folder, args.threads)
    data = pairs(args.pairs, seed=7)
    encoded = scorer.encode(data)
    tune, hold = list(range(0, len(encoded), 2)), list(range(1, len(encoded), 2))
    reference, fp32_ms = scorer.scores(fp32, encoded)
    names = matmuls(fp32)
    groups: dict[str, list[str]] = {}
    for name in names:
        groups.setdefault(group_of(name), []).append(name)
    print(f"{folder.name}: {fp32.name} {fp32.stat().st_size >> 20} MB, {len(names)} MatMul, {len(groups)} groups", flush=True)
    rows = []

    def measure(label: str, exclude: list[str], per_channel=True, reduce_range=True, weight=QuantType.QInt8) -> dict:
        target = args.work / "candidate.onnx"
        quantize(fp32, target, exclude, per_channel, reduce_range, weight)
        got, ms = scorer.scores(target, encoded)
        row = {
            "variant": label,
            "excluded_matmuls": len(exclude),
            "size_mb": round(target.stat().st_size / 2**20, 1),
            "p50_ms": round(ms, 1),
            "all": gaps(got, reference),
            "tune": gaps(got[tune], reference[tune]),
            "hold": gaps(got[hold], reference[hold]),
        }
        rows.append(row)
        print(json.dumps(row), flush=True)
        return row

    head = [n for n in names if group_of(n) == "head"]
    measure("baseline: per-channel QInt8, reduce_range (old export)", [])
    wide = [n for n in names if ("/output/dense" in n and "/attention/" not in n) or "/mlp/Wo" in n]
    measure("batch-2 student.py recipe (ffn-out kept FP32, reduce_range)", wide)
    measure("per-channel QInt8, full range", [], reduce_range=False)
    measure("per-tensor QInt8, reduce_range", [], per_channel=False)
    measure("per-tensor QInt8, full range", [], per_channel=False, reduce_range=False)
    measure("per-channel QUInt8, full range", [], reduce_range=False, weight=QuantType.QUInt8)
    measure("per-channel QInt8, head kept FP32", head)
    measure("per-channel QInt8 full range, head kept FP32", head, reduce_range=False)
    ffn_out = [n for g, ns in groups.items() if g.endswith("ffn-out") for n in ns]
    measure("per-channel QInt8 full range, head + ffn-out kept FP32", head + ffn_out, reduce_range=False)

    sensitivity = {}
    only = args.work / "only.onnx"
    for group, members in groups.items():
        keep = [n for n in names if n not in members]
        quantize(fp32, only, keep, True, False)
        got, _ = scorer.scores(only, [encoded[i] for i in tune])
        sensitivity[group] = float(np.abs(got - reference[tune]).max())
    ranked = sorted(sensitivity, key=sensitivity.get, reverse=True)
    print("sensitivity", json.dumps({g: round(sensitivity[g], 4) for g in ranked}), flush=True)

    def excluded_top(k: int) -> list[str]:
        return [n for g in ranked[:k] for n in groups[g]]

    def tune_gap(k: int) -> float:
        target = args.work / "search.onnx"
        quantize(fp32, target, excluded_top(k), True, False)
        got, _ = scorer.scores(target, [encoded[i] for i in tune])
        return float(np.abs(got - reference[tune]).max())

    low, high = 0, len(ranked)
    while low < high:
        middle = (low + high) // 2
        gap = tune_gap(middle)
        print(f"search k={middle} tune max gap {gap:.4f}", flush=True)
        if gap <= INNER_TARGET:
            high = middle
        else:
            low = middle + 1
    chosen = ranked[:low]
    best = measure(f"per-channel QInt8 full range, {low} most sensitive groups kept FP32", excluded_top(low), reduce_range=False)
    best["kept_fp32_groups"] = chosen

    summary = {
        "checkpoint": args.source,
        "fp32_file": fp32.name,
        "fp32_size_mb": round(fp32.stat().st_size / 2**20, 1),
        "fp32_p50_ms": round(fp32_ms, 1),
        "pairs": len(encoded),
        "threads": args.threads,
        "target_max_abs_diff": TARGET,
        "variants": rows,
        "sensitivity": {g: round(sensitivity[g], 4) for g in ranked},
    }
    train = folder / "train.json"
    if train.exists():
        summary["train_json"] = json.loads(train.read_text(encoding="utf-8"))
    args.out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    if args.export:
        args.export.mkdir(parents=True, exist_ok=True)
        weights = args.export / "model.onnx"
        quantize(fp32, weights, excluded_top(low), True, False)
        for extra in ("tokenizer.json", "config.json"):
            (args.export / extra).write_bytes((folder / extra).read_bytes())
        record = json.loads((folder / "backend.json").read_text(encoding="utf-8"))
        record["onnx_sha256"] = hashlib.sha256(weights.read_bytes()).hexdigest()
        record["export"] = {
            "tool": "benchmarks/train/btm/int8_export.py",
            "quantized": "dynamic per-channel QInt8, full range",
            "kept_fp32": chosen,
            "max_abs_diff_holdout": best["hold"]["max_abs_diff"],
        }
        (args.export / "backend.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()

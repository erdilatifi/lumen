import json
import subprocess
import sys
import time
from pathlib import Path

REPO = "cross-encoder/nli-deberta-v3-small"


def main() -> None:
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "onnx", "onnxruntime", "sentencepiece"], check=True)
    import numpy as np
    import onnx
    import onnxruntime
    import torch
    from datasets import load_dataset
    from huggingface_hub import hf_hub_download
    from onnxruntime.quantization import QuantType, quantize_dynamic
    from transformers import AutoModelForSequenceClassification, AutoTokenizer

    print("versions", torch.__version__, onnxruntime.__version__, onnx.__version__, flush=True)
    rows = load_dataset("nyu-mll/multi_nli", split="validation_matched").select(range(136))
    tokenizer = AutoTokenizer.from_pretrained(REPO)
    model = AutoModelForSequenceClassification.from_pretrained(REPO, attn_implementation="eager",
                                                               torch_dtype=torch.float32).eval()
    model.config.return_dict = False
    pairs = [tokenizer(r["premise"], r["hypothesis"], truncation="only_first", max_length=512)["input_ids"] for r in rows]

    def prob(logits, index=0):
        exp = np.exp(logits - logits.max())
        return float(exp[index] / exp.sum())

    def run(path, index=0, tokens=pairs):
        session = onnxruntime.InferenceSession(str(path), providers=["CPUExecutionProvider"])
        names = {i.name for i in session.get_inputs()}
        out = []
        for p in tokens:
            feed = {"input_ids": np.array([p]), "attention_mask": np.ones((1, len(p)), dtype=np.int64),
                    "token_type_ids": np.zeros((1, len(p)), dtype=np.int64)}
            out.append(prob(session.run(None, {k: v for k, v in feed.items() if k in names})[0][0], index))
        return np.array(out)

    def report(label, scores, reference):
        ranks = [np.argsort(np.argsort(v)) for v in (scores, reference)]
        print(label, json.dumps({"spearman": round(float(np.corrcoef(*ranks)[0, 1]), 4),
                                 "largest_gap": round(float(np.abs(scores - reference).max()), 4),
                                 "mean_gap": round(float(np.abs(scores - reference).mean()), 4)}), flush=True)

    folder = Path("/tmp/q")
    folder.mkdir(exist_ok=True)
    fp32 = folder / "fp32.onnx"
    dummy = torch.ones((1, 16), dtype=torch.long)
    torch.onnx.export(model, (dummy, torch.ones_like(dummy)), str(fp32), input_names=["input_ids", "attention_mask"],
                      output_names=["logits"],
                      dynamic_axes={"input_ids": {0: "batch", 1: "seq"}, "attention_mask": {0: "batch", 1: "seq"}},
                      opset_version=17, dynamo=False)
    with torch.inference_mode():
        reference = np.array([prob(model(input_ids=torch.tensor([p]), attention_mask=torch.ones(1, len(p)).long())[0][0].numpy())
                              for p in pairs])
    report("ours fp32", run(fp32), reference)
    def measure(label, source, tokens_, index, base, **kwargs):
        target = folder / "candidate.onnx"
        quantize_dynamic(str(source), str(target), per_channel=True, reduce_range=True, weight_type=QuantType.QInt8, **kwargs)
        settings = onnxruntime.SessionOptions()
        settings.intra_op_num_threads = 2
        session = onnxruntime.InferenceSession(str(target), settings, providers=["CPUExecutionProvider"])
        names = {i.name for i in session.get_inputs()}
        started = time.perf_counter()
        out = []
        for p in tokens_:
            feed = {"input_ids": np.array([p]), "attention_mask": np.ones((1, len(p)), dtype=np.int64),
                    "token_type_ids": np.zeros((1, len(p)), dtype=np.int64)}
            out.append(prob(session.run(None, {k: v for k, v in feed.items() if k in names})[0][0], index))
        seconds = time.perf_counter() - started
        report(f"{label} seconds={seconds:.2f} mb={target.stat().st_size >> 20}", np.array(out), base)

    def matmuls(path):
        return [n.name for n in onnx.load(str(path)).graph.node if n.op_type == "MatMul"]

    names = matmuls(fp32)
    print(names[:12], flush=True)
    groups = {
        "none": lambda n: False,
        "ffn-output": lambda n: "/output/dense" in n and "/attention/" not in n,
        "ffn-intermediate": lambda n: "/intermediate/" in n,
        "ffn-both": lambda n: ("/output/dense" in n and "/attention/" not in n) or "/intermediate/" in n,
        "attention-output": lambda n: "/attention/output/" in n,
        "attention-self": lambda n: "/attention/self/" in n,
    }
    for label, chosen in groups.items():
        excluded = [n for n in names if chosen(n)]
        measure(f"small exclude {label} ({len(excluded)}/{len(names)})", fp32, pairs, 0, reference, nodes_to_exclude=excluded)
    for layer in range(6):
        excluded = [n for n in names if f"layer.{layer}/" in n]
        measure(f"small exclude layer {layer} ({len(excluded)})", fp32, pairs, 0, reference, nodes_to_exclude=excluded)

    from tokenizers import Tokenizer

    for repo, revision in (("Xenova/nli-deberta-v3-small", "6bc2a55c7c0f7e2bc68de60bb248e523e2612abb"),):
        theirs = Tokenizer.from_file(hf_hub_download(repo, "tokenizer.json", revision=revision))
        tokens = [theirs.encode(r["premise"], r["hypothesis"]).ids[:512] for r in rows]
        upstream = hf_hub_download(repo, "onnx/model.onnx", revision=revision)
        base = run(upstream, 1, tokens)
        report("xenova small shipped int8", run(hf_hub_download(repo, "onnx/model_quantized.onnx", revision=revision), 1, tokens), base)
        measure("xenova small quantized by us", upstream, tokens, 1, base)

    other = "tasksource/ModernBERT-base-nli"
    tokenizer = AutoTokenizer.from_pretrained(other)
    model = AutoModelForSequenceClassification.from_pretrained(other, attn_implementation="eager",
                                                               torch_dtype=torch.float32).eval()
    pairs = [tokenizer(r["premise"], r["hypothesis"], truncation="only_first", max_length=512)["input_ids"] for r in rows]
    modern = folder / "modern.onnx"
    torch.onnx.export(model, (dummy, torch.ones_like(dummy)), str(modern), input_names=["input_ids", "attention_mask"],
                      output_names=["logits"],
                      dynamic_axes={"input_ids": {0: "batch", 1: "seq"}, "attention_mask": {0: "batch", 1: "seq"}},
                      opset_version=17, dynamo=False)
    reference = run(modern, 0, pairs)
    names = matmuls(modern)
    print(names[:12], flush=True)
    for label, needle in (("none", "~"), ("mlp", "/mlp/"), ("mlp-out", "/mlp/Wo"), ("attn", "/attn/"), ("attn-out", "/attn/Wo")):
        excluded = [n for n in names if needle in n]
        measure(f"modernbert exclude {label} ({len(excluded)}/{len(names)})", modern, pairs, 0, reference, nodes_to_exclude=excluded)


if __name__ == "__main__":
    main()

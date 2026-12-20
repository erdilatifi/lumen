import argparse
import json
from pathlib import Path

import numpy
import onnxruntime
import torch
import transformers
from huggingface_hub import hf_hub_download, snapshot_download
from lumen_lab.backends import padded, sha256
from onnxruntime.quantization import QuantType, quantize_dynamic

DEBERTA_TOKENIZER = ("Xenova/nli-deberta-v3-xsmall", "2a4f614a701367a02d51389039afc998faeda637")
MODELS = {
    "rand-deberta-v3-xsmall": ("microsoft/deberta-v3-xsmall", "4b419818330868dff6a60ad3e6b1c730f8b8c0c6", "MIT"),
    "rand-deberta-v3-small": ("microsoft/deberta-v3-small", "a36c739020e01763fe789b4b85e2df55d6180012", "MIT"),
    "rand-deberta-v3-base": ("microsoft/deberta-v3-base", "8ccc9b6f36199bec6961081d44eb72fb3f7353f3", "MIT"),
    "rand-deberta-v3-large": ("microsoft/deberta-v3-large", "64a8c8eab3e352a784c658aef62be1662607476f", "MIT"),
    "rand-modernbert-base": ("answerdotai/ModernBERT-base", "8949b909ec900327062f0ebf497f51aef5e6f0c8", "Apache-2.0"),
    "rand-modernbert-large": ("answerdotai/ModernBERT-large", "45bb4654a4d5aaff24dd11d4781fa46d39bf8c13", "Apache-2.0"),
}
OPSET = 17


def export(name: str, root: Path) -> dict[str, object]:
    repo, revision, licence = MODELS[name]
    upstream = Path(
        snapshot_download(repo, revision=revision, allow_patterns=["*.json", "pytorch_model.bin", "model.safetensors"])
    )
    torch.manual_seed(0)
    model = transformers.AutoModelForSequenceClassification.from_pretrained(
        upstream, num_labels=2, trust_remote_code=False, dtype=torch.float32, attn_implementation="eager"
    )
    model.config.return_dict = "deberta" not in repo
    model.eval()
    dest = root / name
    dest.mkdir(parents=True, exist_ok=True)
    fp32 = dest / "fp32" / "model.onnx"
    fp32.parent.mkdir(exist_ok=True)
    ids = torch.ones((1, 16), dtype=torch.long)
    torch.onnx.export(
        model,
        (ids, torch.ones_like(ids)),
        str(fp32),
        input_names=["input_ids", "attention_mask"],
        output_names=["logits"],
        dynamic_axes={"input_ids": {0: "batch", 1: "seq"}, "attention_mask": {0: "batch", 1: "seq"}},
        opset_version=OPSET,
        dynamo=False,
    )
    params = sum(p.numel() for p in model.parameters())
    del model
    onnx = dest / "model.onnx"
    quantize_dynamic(str(fp32), str(onnx), weight_type=QuantType.QInt8, per_channel=True)
    for leftover in fp32.parent.iterdir():
        leftover.unlink()
    fp32.parent.rmdir()
    session = onnxruntime.InferenceSession(str(onnx), providers=["CPUExecutionProvider"])
    for length in (8, 128, 512):
        feed = numpy.full((1, length), 5, dtype=numpy.int64)
        logits = session.run(None, {"input_ids": feed, "attention_mask": numpy.ones_like(feed)})[0]
        assert logits.shape == (1, 2) and numpy.isfinite(logits).all(), (length, logits)
    if "deberta" in repo:
        tokenizer_file = hf_hub_download(DEBERTA_TOKENIZER[0], "tokenizer.json", revision=DEBERTA_TOKENIZER[1])
    else:
        tokenizer_file = str(upstream / "tokenizer.json")
    tokenizer = json.loads(Path(tokenizer_file).read_text(encoding="utf-8"))
    config = json.loads((upstream / "config.json").read_text(encoding="utf-8"))
    pad_id = int(config.get("pad_token_id") or 0)
    pad_token = next(t["content"] for t in tokenizer["added_tokens"] if t["id"] == pad_id)
    (dest / "tokenizer.json").write_text(json.dumps(padded(tokenizer, pad_id, pad_token)), encoding="utf-8")
    record = {
        "name": name,
        "input": "pair",
        "output": "sequence",
        "supported_index": 1,
        "max_tokens": 512,
        "thresholds": {"supported": 0.5, "partial": 0.2},
        "margin": 0.35,
        "licence": licence,
        "source": f"https://huggingface.co/{repo}",
        "revision": revision,
        "onnx_sha256": sha256(onnx),
    }
    (dest / "backend.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    return {
        **record,
        "params": params,
        "int8_bytes": onnx.stat().st_size,
        "quantization": "onnxruntime quantize_dynamic, QInt8 weights, per channel, as in the shipped file",
        "versions": {
            "torch": torch.__version__,
            "transformers": transformers.__version__,
            "onnxruntime": onnxruntime.__version__,
        },
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Export an encoder with a random 2-way head to INT8 ONNX")
    parser.add_argument("--name", required=True, choices=sorted(MODELS))
    parser.add_argument("--root", required=True)
    args = parser.parse_args()
    meta = export(args.name, Path(args.root))
    (Path(args.root) / args.name / "export.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(meta, indent=2))


if __name__ == "__main__":
    main()

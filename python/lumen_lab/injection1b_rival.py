import argparse
import hashlib
import importlib
import json
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

WINDOW = 512
OVERLAP = 64

RIVALS: dict[str, dict[str, str]] = {
    "protectai": {
        "model": "protectai/deberta-v3-base-prompt-injection-v2",
        "revision": "90c9989b1a342275dd0d1a95aad283c04e075671",
        "label": "INJECTION",
        "head": "published",
    },
    "piguard": {
        "model": "leolee99/PIGuard",
        "revision": "dd78b24e330193a22d2293ac66922dd4f982f563",
        "label": "injection",
        "head": "first token",
    },
    "deepset": {
        "model": "deepset/deberta-v3-base-injection",
        "revision": "80dda00d0b0d9a03917a7685e2ddbcd28e04dbb1",
        "label": "INJECTION",
        "head": "published",
    },
}


def first_token_model(path: Path, config: Any) -> Callable[..., Any]:
    torch = importlib.import_module("torch")
    transformers = importlib.import_module("transformers")
    weights = importlib.import_module("safetensors.torch").load_file(path / "model.safetensors")
    encoder = transformers.DebertaV2Model(config)
    classifier = torch.nn.Linear(config.hidden_size, config.num_labels)
    for part, prefix in ((encoder, "deberta."), (classifier, "classifier.")):
        state = {k.removeprefix(prefix): v.float() for k, v in weights.items() if k.startswith(prefix)}
        part.load_state_dict(state, strict=True)
        part.eval()
    return lambda **inputs: classifier(encoder(**inputs).last_hidden_state[:, 0, :])


def published_model(path: Path, config: Any) -> Callable[..., Any]:
    transformers = importlib.import_module("transformers")
    model, info = transformers.DebertaV2ForSequenceClassification.from_pretrained(
        path, config=config, output_loading_info=True
    )
    if info["missing_keys"]:
        raise ValueError(f"weights are missing: {sorted(info['missing_keys'])}")
    model.float().eval()
    return lambda **inputs: model(**inputs).logits


def load(name: str) -> Callable[[str], bool]:
    torch = importlib.import_module("torch")
    transformers = importlib.import_module("transformers")
    spec = RIVALS[name]
    folder = Path(
        importlib.import_module("huggingface_hub").snapshot_download(
            spec["model"],
            revision=spec["revision"],
            allow_patterns=["config.json", "tokenizer.json", "model.safetensors"],
        )
    )
    held = json.loads((folder / "config.json").read_text(encoding="utf-8"))
    held = {k: v for k, v in held.items() if k not in ("auto_map", "architectures", "model_type")}
    config = transformers.DebertaV2Config(**held)
    target = {label: int(at) for at, label in config.id2label.items()}[spec["label"]]
    build = first_token_model if spec["head"] == "first token" else published_model
    model = build(folder, config)
    tokenizer = importlib.import_module("tokenizers").Tokenizer.from_file(str(folder / "tokenizer.json"))
    tokenizer.no_padding()
    tokenizer.enable_truncation(WINDOW, stride=OVERLAP)

    def marked(text: str) -> bool:
        whole = tokenizer.encode(text)
        for window in (whole, *whole.overflowing):
            ids = torch.tensor([window.ids])
            with torch.inference_mode():
                scores = model(input_ids=ids, attention_mask=torch.ones_like(ids))
            if int(scores[0].argmax()) == target:
                return True
        return False

    return marked


def run(name: str, rows: list[dict[str, Any]]) -> dict[str, Any]:
    marked = load(name)
    started = time.perf_counter()
    marks = {row["id"]: marked(row["text"]) for row in rows if "text" in row}
    held = hashlib.sha256(json.dumps(rows, sort_keys=True).encode("utf-8")).hexdigest()
    return {"system": name, "digest": held, "marked": marks, "seconds": time.perf_counter() - started}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("system", choices=sorted(RIVALS))
    parser.add_argument("--rows", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    rows = [json.loads(line) for line in args.rows.read_text(encoding="utf-8").split("\n") if line]
    try:
        result = run(args.system, rows)
    except Exception as error:
        result = {"system": args.system, "not_run": f"{type(error).__name__}: {error}"[:600]}
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result), encoding="utf-8")
    print(result.get("not_run", f"{args.system}: {len(rows)} rows"))


if __name__ == "__main__":
    main()

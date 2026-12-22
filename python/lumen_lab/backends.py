from __future__ import annotations

import ctypes
import hashlib
import json
import os
import sys
from collections.abc import Callable, Iterator, Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import httpx

FACTOR = 2.5
OPSET = 17
CONTAMINANTS = ("ragtruth", "aggrefact")
MINICHECK = "the card names LLM-AggreFact only as an evaluation set unseen during training"
HHEM_PROMPT = (
    "<pad> Determine if the hypothesis is true given the premise?\n\nPremise: {premise}\n\nHypothesis: {claim}"
)
FACTCG_PROMPT = (
    "{premise}\n\nChoose your answer: based on the paragraph above can we conclude that "
    '"{claim}"?\n\nOPTIONS:\n- Yes\n- No\nI think the answer is '
)


class ExportRefused(Exception):
    pass


@dataclass(frozen=True)
class Candidate:
    name: str
    repo: str
    revision: str
    licence: str
    params: int
    files: Mapping[str, str]
    weights: str
    input: str = "pair"
    output: str = "sequence"
    template: str | None = None
    max_tokens: int = 512
    tokenizer_repo: str | None = None
    tokenizer_revision: str | None = None
    tokenizer_files: Mapping[str, str] = field(default_factory=dict)
    contaminated: bool = False
    note: str = ""

    @property
    def fp32_bytes(self) -> int:
        return self.params * 4

    @property
    def needed_bytes(self) -> int:
        return int(self.fp32_bytes * FACTOR)


CANDIDATES: dict[str, Candidate] = {
    c.name: c
    for c in (
        Candidate(
            name="minicheck-roberta-large",
            repo="lytang/MiniCheck-RoBERTa-Large",
            revision="74c8919647e61ed0f71bc177d94f10930f090068",
            licence="MIT",
            params=355_000_000,
            weights="pytorch_model.bin",
            files={
                "pytorch_model.bin": "67af45a2d5a2706283821049232c7d7c81cea22e81dfdbb7097487a98bc61b53",
                "config.json": "680d1963926c3fee862eea599ab6f00907e8b4e57de00c3a7055d23b443a15c4",
                "tokenizer.json": "1f325de61b2d8f48f2580c234ef57f927ffb952ea8617a9820559ec6b7b687e5",
                "README.md": "63b5beaa0368e5e6ea8f6c49687de301e1eedb935fbaa91a0bf47bb39eefbfa0",
            },
            note=MINICHECK,
        ),
        Candidate(
            name="minicheck-deberta-v3-large",
            repo="lytang/MiniCheck-DeBERTa-v3-Large",
            revision="2f2d01a54fa022a7ffadb76260e1ea8bc88c82bb",
            licence="MIT",
            params=435_000_000,
            weights="pytorch_model.bin",
            files={
                "pytorch_model.bin": "32ced784f4831d5f324a072e43b96d4072cac4bf41042bc42243605ffbbccbdf",
                "config.json": "8a8eabb5f1bc47c9f221486964d208064f6649eafd6cf992020a200a4e1a4f8d",
                "tokenizer.json": "8bfb874b90f3b3ea9481289bf351eef77462f0935f526ea107f53789708cc5d4",
                "README.md": "b5b57b1ba37a3c7dde8b169b40ce12977679303e8507a6d5e3f8bf785c34e81d",
            },
            note=MINICHECK,
        ),
        Candidate(
            name="factcg-deberta-v3-large",
            repo="yaxili96/FactCG-DeBERTa-v3-Large",
            revision="0430e3509dbd28d2dff7a117c0eae25359ff3e80",
            licence="MIT",
            params=435_000_000,
            weights="model.safetensors",
            files={
                "model.safetensors": "379a343d1ca25c9dfe24ae149f76cc958ea4f09c00dae88bd49bbbf58c749d5e",
                "config.json": "6cd7a7f11c44516a4a8e4378514ee0c18e4bf5fa252857fd56254db2e4279184",
                "tokenizer.json": "05402ffae6dd382a8491b1d29bfc139bec5d332662e86a026f433ce54c25c202",
                "README.md": "133ac0d64db295f235264ec8faba70dc1de1509d04f433c2038388db4df7eb4e",
            },
            input="template",
            template=FACTCG_PROMPT,
            note="the card names neither RAGTruth nor LLM-AggreFact",
        ),
        Candidate(
            name="hhem-2.1-open",
            repo="vectara/hallucination_evaluation_model",
            revision="de9a5e6ba9ba49531a022dba17e35ffeb2a6fad8",
            licence="Apache-2.0",
            params=248_000_000,
            weights="model.safetensors",
            files={
                "model.safetensors": "634de18a38cf1e991c1acd0f7a9e0d30f7ea187fba42bb4798f862d3edd31e72",
                "config.json": "773139fe764fe20e146ab14e627b188ccafae35f93cf6f5258dc6c237016b870",
                "README.md": "85f87c95ca2ced124cc3a2f2ff27ea00874787d460b684ab12755b9eac0f677c",
            },
            input="template",
            output="first_token",
            template=HHEM_PROMPT,
            tokenizer_repo="google/flan-t5-base",
            tokenizer_revision="7bcac572ce56db69c1ea7c8af255c5d7c9672fc2",
            tokenizer_files={
                "tokenizer.json": "fe2ebbbbde2985be723e0ce18217853e4020c5e9d35bd07be2c27ab9d3ead57a",
                "config.json": "7c1853dbfa0e4aac093eb109a358b6ab25fe86b7c15185a91322f0ed26f0f940",
            },
            contaminated=True,
            note="the card reports RAGTruth-QA and RAGTruth-Summ results and does not disclose its training data",
        ),
    )
}


def free_ram() -> int:
    if sys.platform == "win32":

        class Status(ctypes.Structure):
            _fields_ = [
                ("length", ctypes.c_ulong),
                ("load", ctypes.c_ulong),
                ("total", ctypes.c_ulonglong),
                ("available", ctypes.c_ulonglong),
                ("page_total", ctypes.c_ulonglong),
                ("page_available", ctypes.c_ulonglong),
                ("virtual_total", ctypes.c_ulonglong),
                ("virtual_available", ctypes.c_ulonglong),
                ("extended", ctypes.c_ulonglong),
            ]

        status = Status()
        status.length = ctypes.sizeof(Status)
        ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status))
        return int(status.available)
    return os.sysconf("SC_AVPHYS_PAGES") * os.sysconf("SC_PAGE_SIZE")


def gate(candidate: Candidate, available: int) -> None:
    if available < candidate.needed_bytes:
        raise ExportRefused(
            f"{candidate.name}: free RAM {available / 1e9:.2f} GB is below {FACTOR}x the fp32 weights "
            f"({candidate.needed_bytes / 1e9:.2f} GB)"
        )


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def tensors(message: Any) -> Iterator[Any]:
    import onnx

    if isinstance(message, onnx.TensorProto):
        yield message
        return
    for descriptor, value in message.ListFields():
        if descriptor.message_type is not None:
            for child in value if isinstance(value, Sequence) else (value,):
                yield from tensors(child)


def external_data_sha256(model: Path) -> dict[str, str]:
    import onnx

    graph = onnx.load(str(model), load_external_data=False)
    names = {
        Path(entry.value).as_posix()
        for tensor in tensors(graph)
        if tensor.data_location == onnx.TensorProto.EXTERNAL
        for entry in tensor.external_data
        if entry.key == "location"
    }
    return {name: sha256(model.parent / name) for name in sorted(names)}


def verify(path: Path, expected: str) -> None:
    actual = sha256(path)
    if actual != expected:
        path.unlink()
        raise ExportRefused(f"{path.name}: sha256 {actual} does not match the pinned {expected}")


def url(repo: str, revision: str, name: str) -> str:
    return f"https://huggingface.co/{repo}/resolve/{revision}/{name}"


Fetch = Callable[[str, Path], None]


def download(link: str, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    with httpx.stream("GET", link, follow_redirects=True, timeout=60) as response:
        response.raise_for_status()
        with dest.open("wb") as f:
            for chunk in response.iter_bytes(1 << 20):
                f.write(chunk)


def fetch_files(repo: str, revision: str, files: Mapping[str, str], dest: Path, get: Fetch = download) -> None:
    for name, expected in files.items():
        path = dest / name
        if not path.exists() or sha256(path) != expected:
            get(url(repo, revision, name), path)
        verify(path, expected)


def fetch(candidate: Candidate, dest: Path, get: Fetch = download) -> None:
    fetch_files(candidate.repo, candidate.revision, candidate.files, dest / "upstream", get)
    if candidate.tokenizer_repo and candidate.tokenizer_revision:
        fetch_files(
            candidate.tokenizer_repo, candidate.tokenizer_revision, candidate.tokenizer_files, dest / "tokenizer", get
        )


def training_data(card: str) -> dict[str, Any]:
    lines = [line.strip() for line in card.splitlines()]
    keys = ("train", "data", "fine-tun", "benchmark")
    excerpt = [line for line in lines if line and any(k in line.lower() for k in keys)][:12]
    lower = card.lower()
    return {
        "card_excerpt": "\n".join(excerpt),
        "card_sha256": hashlib.sha256(card.encode()).hexdigest(),
        "mentions": [name for name in CONTAMINANTS if name in lower],
        "disclosed": bool(excerpt),
    }


def load_kwargs() -> dict[str, Any]:
    return {"trust_remote_code": False, "torch_dtype": "float32"}


def record(candidate: Candidate, onnx_sha: str, supported_index: int, card: str) -> dict[str, Any]:
    data = {
        **training_data(card),
        "includes_ragtruth": candidate.contaminated,
        "benchmark_tuned": candidate.contaminated,
        "note": candidate.note,
    }
    return {
        "name": candidate.name,
        "input": candidate.input,
        "template": candidate.template,
        "output": candidate.output,
        "supported_index": supported_index,
        "max_tokens": candidate.max_tokens,
        "thresholds": {"supported": 0.5, "partial": 0.2},
        "margin": 0.45,
        "licence": candidate.licence,
        "source": f"https://huggingface.co/{candidate.repo}",
        "revision": candidate.revision,
        "onnx_sha256": onnx_sha,
        "upstream_sha256": dict(candidate.files),
        "export": {"opset": OPSET, "weights_only": True, "trust_remote_code": False},
        "training_data": data,
        "contaminated": candidate.contaminated,
    }


def padded(tokenizer: dict[str, Any], pad_id: int, pad_token: str) -> dict[str, Any]:
    return {
        **tokenizer,
        "padding": {
            "strategy": "BatchLongest",
            "direction": "Right",
            "pad_to_multiple_of": None,
            "pad_id": pad_id,
            "pad_type_id": 0,
            "pad_token": pad_token,
        },
        "truncation": None,
    }


def supported_label(config: dict[str, Any]) -> int:
    labels = {str(v).lower(): int(k) for k, v in config.get("id2label", {}).items()}
    for name in ("entailment", "supported", "consistent", "label_1"):
        if name in labels:
            return labels[name]
    return 1


def export(name: str, root: Path, available: int | None = None, get: Fetch = download) -> dict[str, Any]:
    candidate = CANDIDATES.get(name)
    if candidate is None:
        raise ExportRefused(f"unknown backend {name}; candidates: {', '.join(CANDIDATES)}")
    gate(candidate, free_ram() if available is None else available)
    dest = root / candidate.name
    fetch(candidate, dest, get)
    upstream = dest / "upstream"
    card = (upstream / "README.md").read_text(encoding="utf-8")
    config = json.loads((upstream / "config.json").read_text(encoding="utf-8"))
    onnx = dest / "model.onnx"
    run_export(candidate, upstream, dest, onnx)
    tokenizer_dir = dest / "tokenizer" if candidate.tokenizer_repo else upstream
    tokenizer = json.loads((tokenizer_dir / "tokenizer.json").read_text(encoding="utf-8"))
    pad_id = int(config.get("pad_token_id") or 0)
    pad_token = next((t["content"] for t in tokenizer.get("added_tokens", []) if t["id"] == pad_id), "<pad>")
    (dest / "tokenizer.json").write_text(json.dumps(padded(tokenizer, pad_id, pad_token)), encoding="utf-8")
    (dest / "config.json").write_text(json.dumps(config, indent=2), encoding="utf-8")
    body = record(candidate, sha256(onnx), 1 if candidate.output == "first_token" else supported_label(config), card)
    if external := external_data_sha256(onnx):
        body["external_data_sha256"] = external
    (dest / "backend.json").write_text(json.dumps(body, indent=2) + "\n", encoding="utf-8")
    return body


def t5_state(state: Mapping[str, Any]) -> dict[str, Any]:
    out = {k.removeprefix("t5."): v for k, v in state.items()}
    if "transformer.shared.weight" in out:
        out.setdefault("transformer.encoder.embed_tokens.weight", out["transformer.shared.weight"])
    return out


def uses_dynamo(candidate: Candidate) -> bool:
    return candidate.output != "first_token"


def load_model(candidate: Candidate, upstream: Path, dest: Path) -> Any:
    import transformers

    kwargs = load_kwargs()
    if candidate.output == "first_token":
        base = transformers.AutoConfig.from_pretrained(dest / "tokenizer", trust_remote_code=False)
        base.num_labels = 2
        model = transformers.T5ForTokenClassification(base)
        from safetensors.torch import load_file

        model.load_state_dict(t5_state(load_file(str(upstream / candidate.weights))), strict=True)
    else:
        model = transformers.AutoModelForSequenceClassification.from_pretrained(upstream, **kwargs)
    model.eval()
    return model


def run_export(candidate: Candidate, upstream: Path, dest: Path, onnx: Path) -> None:
    import torch

    model = load_model(candidate, upstream, dest)
    ids = torch.ones((1, 8), dtype=torch.long)
    torch.onnx.export(
        model,
        (ids, torch.ones_like(ids)),
        str(onnx),
        input_names=["input_ids", "attention_mask"],
        output_names=["logits"],
        dynamic_axes={"input_ids": {0: "batch", 1: "seq"}, "attention_mask": {0: "batch", 1: "seq"}},
        opset_version=OPSET,
        dynamo=uses_dynamo(candidate),
    )


def markdown(results: Mapping[str, Mapping[str, Any]]) -> str:
    rows = ["| Backend | Outcome |", "| --- | --- |"]
    rows += [f"| {name} | {r.get('refused') or r.get('onnx_sha256')} |" for name, r in results.items()]
    return "\n".join(rows) + "\n"

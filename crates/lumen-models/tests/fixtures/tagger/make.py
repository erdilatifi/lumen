import hashlib
import json
import random
import sys
from pathlib import Path
from types import SimpleNamespace

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[4] / "python"))

from lumen_lab.pii import tagger

LABELS = ["O", "B-first_name", "I-first_name", "B-last_name", "I-last_name", "B-email", "I-email"]
SPECIAL = ["[UNK]", "[CLS]", "[SEP]"]
ALPHABET = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 .,@-\n\t\x1céüß漢字"
VOCAB = {token: i for i, token in enumerate(SPECIAL + list(ALPHABET))}


def varint(n):
    out = bytearray()
    while True:
        low, n = n & 127, n >> 7
        out.append(low | (128 if n else 0))
        if not n:
            return bytes(out)


def number(field, value):
    return varint(field << 3) + varint(value)


def chunk(field, value):
    data = value.encode() if isinstance(value, str) else value
    return varint(field << 3 | 2) + varint(len(data)) + data


def value_info(name, kind, shape):
    dims = b"".join(chunk(1, chunk(2, d) if isinstance(d, str) else number(1, d)) for d in shape)
    return chunk(1, name) + chunk(2, chunk(1, number(1, kind) + chunk(2, dims)))


def onnx(table):
    rows, width = table.shape
    node = chunk(1, "table") + chunk(1, "input_ids") + chunk(2, "logits") + chunk(4, "Gather")
    weights = number(1, rows) + number(1, width) + number(2, 1) + chunk(8, "table") + chunk(9, table.tobytes())
    graph = (
        chunk(1, node)
        + chunk(2, "tagger")
        + chunk(5, weights)
        + chunk(11, value_info("input_ids", 7, ["batch", "sequence"]))
        + chunk(11, value_info("attention_mask", 7, ["batch", "sequence"]))
        + chunk(12, value_info("logits", 1, ["batch", "sequence", width]))
    )
    return number(1, 8) + chunk(8, number(2, 13)) + chunk(7, graph)


def tokenizer():
    added = [
        {"id": VOCAB[t], "content": t, "single_word": False, "lstrip": False, "rstrip": False, "normalized": False, "special": True}
        for t in SPECIAL
    ]
    piece = lambda name: {"SpecialToken": {"id": name, "type_id": 0}}
    first = {"Sequence": {"id": "A", "type_id": 0}}
    return {
        "version": "1.0",
        "truncation": None,
        "padding": None,
        "added_tokens": added,
        "normalizer": None,
        "pre_tokenizer": None,
        "post_processor": {
            "type": "TemplateProcessing",
            "single": [piece("[CLS]"), first, piece("[SEP]")],
            "pair": [piece("[CLS]"), first, piece("[SEP]"), {"Sequence": {"id": "B", "type_id": 1}}],
            "special_tokens": {t: {"id": t, "ids": [VOCAB[t]], "tokens": [t]} for t in ("[CLS]", "[SEP]")},
        },
        "decoder": None,
        "model": {
            "type": "BPE",
            "dropout": None,
            "unk_token": "[UNK]",
            "continuing_subword_prefix": None,
            "end_of_word_suffix": None,
            "fuse_unk": False,
            "byte_fallback": False,
            "ignore_merges": False,
            "vocab": VOCAB,
            "merges": [],
        },
    }


def table():
    rng = random.Random(25)
    out = np.zeros((len(VOCAB), len(LABELS)), dtype=np.float32)
    for token, row in VOCAB.items():
        if token.isupper() and len(token) == 1:
            label = rng.choice(["B-first_name", "B-last_name", "B-email"])
        elif token.isalpha() or token.isdigit():
            label = rng.choice(["I-first_name", "I-first_name", "I-last_name", "I-email", "O"])
        else:
            label = "O"
        out[row] = [rng.random() for _ in LABELS]
        out[row, LABELS.index(label)] += rng.choice([1.5, 4.0, 7.0])
    return out


def texts():
    rng = random.Random(25)
    words = ["Ana", "Krasniqi", "émile", "Zoë", "straße", "漢字", "a@b.com", "the", "of", "Lee", "ü", "🙂Bo", "7412"]
    return [
        "",
        " \n\t ",
        "Ana Lee wrote to Émile.",
        "é漢🙂 Ana\x1cLee\tZoë\n\nstraße 🙂🙂 Bo, a@b.com.",
        " ".join(rng.choice(words) for _ in range(310)),
        " ".join(rng.choice(["Krasniqistraße", "漢字漢字Ana", "émileémile"]) for _ in range(130)),
        "Ana " + "Bé漢🙂x" * 260 + " Lee",
    ]


def stub(weights):
    def encode(text):
        ids = [VOCAB["[CLS]"], *(VOCAB.get(c, VOCAB["[UNK]"]) for c in text), VOCAB["[SEP]"]]
        return SimpleNamespace(
            ids=ids,
            attention_mask=[1] * len(ids),
            offsets=[(0, 0), *((i, i + 1) for i in range(len(text))), (0, 0)],
            special_tokens_mask=[1, *[0] * len(text), 1],
        )

    built = object.__new__(tagger.Tagger)
    built.labels = tagger.label_map({"id2label": dict(enumerate(LABELS))})
    built.tokenizer = SimpleNamespace(encode=encode)
    built.session = SimpleNamespace(run=lambda _, inputs: [weights[inputs["input_ids"]]])
    return built


def write(name, data):
    (HERE / name).write_bytes(data)


def main():
    weights = table()
    compact = {"ensure_ascii": True, "separators": (",", ":")}
    write("model.onnx", onnx(weights))
    write("tokenizer.json", json.dumps(tokenizer(), **compact).encode())
    write("config.json", json.dumps({"id2label": dict(enumerate(LABELS))}, **compact).encode())
    write(
        "SHA256SUMS",
        "".join(f"{hashlib.sha256((HERE / n).read_bytes()).hexdigest()}  {n}\n" for n in tagger.FILES).encode(),
    )
    decode = stub(weights)
    cases = []
    for text in texts():
        bytes_at = lambda i: len(text[:i].encode())
        cases.append({"text": text, "spans": [[bytes_at(a), bytes_at(b), s, label] for a, b, s, label in decode(text)]})
    write("parity.json", json.dumps(cases, **compact).encode())
    print([len(c["spans"]) for c in cases], [sum(s[2] >= tagger.THRESHOLD for s in c["spans"]) for c in cases])


main()

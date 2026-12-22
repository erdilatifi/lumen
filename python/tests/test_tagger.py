import json
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from lumen_lab.pii import export_tagger, tagger, tagger_loss
from lumen_lab.pii.worker import windows

LABELS = ["O", "B-name", "I-name", "B-city", "I-city"]
WORDS = ["[PAD]", "[UNK]", "[CLS]", "[SEP]", *"ada lives in york and bob left for rome today".split()]
SENTENCES = (
    "ada lives in york",
    "bob left for rome today",
    "ada and bob lives in rome",
    "today york left",
    "and for in",
)


def config(labels: list[str]) -> dict[str, Any]:
    return {"id2label": {str(i): v for i, v in enumerate(labels)}}


def test_label_map_is_read_in_the_order_of_its_numbers() -> None:
    shuffled = {"id2label": {"2": "O", "0": "B-name", "1": "I-name"}}
    assert tagger.label_map(shuffled) == ["B-name", "I-name", "O"]


@pytest.mark.parametrize(
    ("raw", "message"),
    [
        ({"0": "O", "2": "B-name"}, "gaps"),
        ({"0": "B-name", "1": "I-name"}, "exactly once"),
        ({"0": "O", "1": "LABEL_1"}, "neither"),
        ({"0": "O", "1": "B-name", "2": "B-name"}, "repeats"),
    ],
)
def test_label_map_refuses_what_it_cannot_decode(raw: dict[str, str], message: str) -> None:
    with pytest.raises(ValueError, match=message):
        tagger.label_map({"id2label": raw})


def rows(*best: tuple[int, float]) -> Any:
    out = np.full((len(best), len(LABELS)), 0.0)
    for i, (label, score) in enumerate(best):
        out[i, label] = score
    return out


def test_neighbours_join_until_a_new_beginning_or_another_entity() -> None:
    offsets = [(0, 0), (0, 3), (3, 5), (6, 9), (10, 12), (13, 17), (18, 20), (0, 0)]
    probabilities = rows((1, 0.9), (1, 0.9), (2, 0.7), (1, 0.8), (0, 1.0), (4, 0.6), (2, 0.5), (1, 0.9))
    found = tagger.grouped(probabilities, offsets, [1, 0, 0, 0, 0, 0, 0, 1], LABELS)
    assert [(a, b, round(s, 6), label) for a, b, s, label in found] == [
        (0, 5, 0.8, "name"),
        (6, 9, 0.8, "name"),
        (13, 17, 0.6, "city"),
        (18, 20, 0.5, "name"),
    ]


def test_long_text_is_halved_and_never_cut_short() -> None:
    text = "one two  three\nfour five " + "x" * 9
    got = list(tagger.pieces(text, lambda t: len(t) <= 8, 100))
    assert all(len(piece) <= 8 and text[start - 100 :].startswith(piece) for start, piece in got)
    covered = {i for start, piece in got for i in range(start - 100, start - 100 + len(piece))}
    assert {i for i, c in enumerate(text) if not c.isspace()} <= covered
    assert list(tagger.pieces("", lambda t: False)) == [(0, "")]
    with pytest.raises(ValueError, match="one character"):
        list(tagger.pieces("x", lambda t: False))


def test_agreement_counts_spans_at_the_threshold_only() -> None:
    one = [[(0, 3, 0.9, "name"), (5, 7, 0.5, "city")]]
    other = [[(0, 3, 0.85, "name")]]
    same = tagger.agreement(one, other, 0.8)
    assert same["differences"] == [] and same["spans"] == 1 and same["max_score_gap"] == pytest.approx(0.05)
    assert tagger.agreement(one, other, 0.4)["differences"] == [[0, 5, 7, "city"]]


def test_the_card_must_state_the_pinned_licence_and_data() -> None:
    candidate = export_tagger.CANDIDATES["openmed-small"]
    good = "---\nlicense: apache-2.0\ndatasets:\n- nvidia/Nemotron-PII\n---\n# Card\n"
    export_tagger.check_card(candidate, good)
    with pytest.raises(ValueError, match="licence"):
        export_tagger.check_card(candidate, good.replace("apache-2.0", "cc-by-nc-4.0"))
    with pytest.raises(ValueError, match="training data"):
        export_tagger.check_card(candidate, good.replace("- nvidia/Nemotron-PII", "- nvidia/Nemotron-PII\n- other/set"))
    with pytest.raises(ValueError, match="licence"):
        export_tagger.check_card(candidate, "# Card without a header\n")


def record(differences: list[Any], gap: float = 0.0) -> dict[str, Any]:
    return {
        "sha256": {"model.onnx": "0"},
        "int8_against_fp32": {"differences": differences, "max_score_gap": 0.1, "spans": 3},
        "fp32_against_upstream": {"differences": [], "max_score_gap": gap},
    }


def test_a_tagger_is_eligible_only_inside_every_limit() -> None:
    docs = [{"id": "a", "text": "x" * 500}, {"id": "b", "text": "x" * 1000}]

    def result(peak: float | None, ms: float = 100.0) -> dict[str, Any]:
        return {
            "system": "t",
            "meta": {"model_mb": 200.0, "peak_mb": peak},
            "docs": {"a": {"ms": ms}, "b": {"ms": 100.0}},
        }

    good = export_tagger.summary(docs, result(700.0), record([]))
    assert good["eligible"]
    assert good["measured"]["p95_ms_per_1000_chars"] == 200.0
    assert not export_tagger.summary(docs, result(700.1), record([]))["eligible"]
    assert not export_tagger.summary(docs, result(None), record([]))["eligible"]
    assert not export_tagger.summary(docs, result(700.0, 200.5), record([]))["eligible"]
    assert not export_tagger.summary(docs, result(700.0), record([[0, 0, 3, "name"]]))["eligible"]
    assert not export_tagger.summary(docs, result(700.0), record([], 0.01))["eligible"]
    assert "| t | 200.0 | 700 | 100.0 / 200.0 | 3, 0, 0.1000 | yes |" in export_tagger.markdown([good])


@pytest.fixture
def upstream(tmp_path: Path) -> Path:
    pytest.importorskip("torch")
    pytest.importorskip("onnxruntime")
    import tokenizers
    import torch
    import transformers

    folder = tmp_path / "upstream"
    torch.manual_seed(0)
    settings = transformers.DebertaV2Config(
        vocab_size=len(WORDS),
        hidden_size=32,
        num_hidden_layers=2,
        num_attention_heads=2,
        intermediate_size=64,
        max_position_embeddings=512,
        position_biased_input=False,
        relative_attention=True,
        position_buckets=8,
        pos_att_type=["p2c", "c2p"],
        type_vocab_size=0,
        pad_token_id=0,
        id2label=dict(enumerate(LABELS)),
        label2id={v: i for i, v in enumerate(LABELS)},
    )
    model = transformers.DebertaV2ForTokenClassification(settings)
    wanted = {"ada": 1, "bob": 1, "york": 3, "rome": 3}
    ids = torch.tensor([[2, *range(4, len(WORDS)), 3]])
    target = torch.tensor([[0, *(wanted.get(w, 0) for w in WORDS[4:]), 0]])
    optimiser = torch.optim.Adam(model.parameters(), lr=0.01)
    for _ in range(80):
        loss = model(input_ids=ids, attention_mask=torch.ones_like(ids), labels=target).loss
        loss.backward()
        optimiser.step()
        optimiser.zero_grad()
    model.save_pretrained(folder)
    tok = tokenizers.Tokenizer(tokenizers.models.WordLevel({w: i for i, w in enumerate(WORDS)}, unk_token="[UNK]"))
    tok.pre_tokenizer = tokenizers.pre_tokenizers.Whitespace()
    tok.post_processor = tokenizers.processors.TemplateProcessing(
        single="[CLS] $A [SEP]", special_tokens=[("[CLS]", 2), ("[SEP]", 3)]
    )
    transformers.PreTrainedTokenizerFast(
        tokenizer_object=tok, unk_token="[UNK]", pad_token="[PAD]", cls_token="[CLS]", sep_token="[SEP]"
    ).save_pretrained(folder)
    return folder


def test_export_reproduces_upstream_and_int8_agrees_on_five_sentences(upstream: Path, tmp_path: Path) -> None:
    records = export_tagger.convert("tiny", {"repo": "none"}, upstream, tmp_path, tmp_path / "out", SENTENCES)
    assert [r["name"] for r in records] == [f"tiny-{recipe}" for recipe in export_tagger.RECIPES]
    for body in records:
        assert export_tagger.reproduces(body) and body["fp32_against_upstream"]["spans"] >= 6
        assert body["fp32_against_upstream"]["sentences"] == 6
    for body in records[2:]:
        assert export_tagger.agrees(body), body
        assert not list((tmp_path / "out" / body["name"]).glob("*.staged.onnx"))
    shipped = records[1]
    assert export_tagger.agrees(shipped) and shipped["int8_against_fp32"]["spans"] >= 6
    folder = tmp_path / "out" / "tiny-blocks"
    export_tagger.verify(folder)

    long = " ".join(["ada lives in york and bob left for rome today"] * 40)
    spans = tagger.Tagger(folder)(long)
    assert len(windows(long)) > 1
    assert {(long[a:b], label) for a, b, _, label in spans} == {
        ("ada", "name"),
        ("bob", "name"),
        ("york", "city"),
        ("rome", "city"),
    }
    assert len(spans) == 160

    docs = tmp_path / "docs.jsonl"
    docs.write_text("".join(json.dumps({"id": str(i), "text": t}) + "\n" for i, t in enumerate(SENTENCES)))
    measured = export_tagger.measure(folder, docs, tmp_path / "measured")
    assert measured["documents"] == 5 and measured["measured"]["model_mb"] > 0
    assert "ada" not in (tmp_path / "measured" / "spans-tiny-blocks.json").read_text()

    with (folder / "model.onnx").open("ab") as f:
        f.write(b"0")
    with pytest.raises(ValueError, match="SHA256SUMS"):
        export_tagger.verify(folder)


@pytest.mark.parametrize("cell", [None, 4])
def test_each_row_of_a_table_keeps_its_own_scale(tmp_path: Path, cell: int | None) -> None:
    onnx = pytest.importorskip("onnx")
    ort = pytest.importorskip("onnxruntime")
    from onnx import TensorProto, helper, numpy_helper

    from lumen_lab.adapter import quant

    table = np.random.default_rng(0).normal(size=(6, 8)).astype(np.float32)
    table[0] *= 1000
    table[1] = 0
    ids = helper.make_tensor_value_info("ids", TensorProto.INT64, [None, None])
    out = helper.make_tensor_value_info("out", TensorProto.FLOAT, [None, None, 8])
    lookup = helper.make_node("Gather", ["table", "ids"], ["out"], name="lookup")
    graph = helper.make_graph([lookup], "g", [ids], [out], [numpy_helper.from_array(table, "table")])
    model = helper.make_model(graph, opset_imports=[helper.make_opsetid("", 17)])
    model.ir_version = 8
    onnx.save(model, str(tmp_path / "full.onnx"))
    quant.tables(tmp_path / "full.onnx", tmp_path / "small.onnx", cell)

    def look(name: str) -> Any:
        session = ort.InferenceSession(str(tmp_path / name), providers=["CPUExecutionProvider"])
        return session.run(None, {"ids": np.array([[0, 1, 2], [3, 4, 5]])})[0]

    exact, small = look("full.onnx"), look("small.onnx")
    step = np.abs(exact.reshape(2, 3, -1, cell or 8)).max(axis=-1, keepdims=True) / 127
    assert small.shape == exact.shape
    assert (np.abs(small - exact).reshape(2, 3, -1, cell or 8) <= step * 0.501).all()
    kept = {i.name: i.data_type for i in onnx.load(str(tmp_path / "small.onnx")).graph.initializer}
    assert "table" not in kept and TensorProto.INT8 in kept.values()
    with pytest.raises(ValueError, match="no embedding table"):
        quant.tables(tmp_path / "small.onnx", tmp_path / "again.onnx", cell)


def test_the_loss_report_measures_each_part_alone(upstream: Path, tmp_path: Path) -> None:
    export_tagger.convert("tiny", {"repo": "none"}, upstream, tmp_path, tmp_path / "out", SENTENCES)
    groups = tagger_loss.parts(tmp_path / "fp32.onnx")
    inside = set(groups["all layers"])
    assert groups["embeddings"] and not inside & set(groups["embeddings"])
    assert set(groups["layer 0"]) | set(groups["layer 1"]) | set(groups["outside the layers"]) == inside
    broken = tmp_path / "out" / "tiny-dynamic"
    result = tagger_loss.loss(broken, tmp_path, SENTENCES)
    assert set(result["alone"]) == {*groups, "all layers, weights only"}
    assert result["alone"]["layer 0"]["nodes"] == len(groups["layer 0"])
    assert result["alone"]["layer 0"]["labels_changed"] == 0
    assert "| layer 0 |" in tagger_loss.markdown(result)
    assert not (tmp_path / "partial.onnx").exists()

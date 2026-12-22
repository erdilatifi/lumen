import json
import random
from pathlib import Path
from typing import Any

import pytest

from lumen_lab.adapter import data, gate, pack
from lumen_lab.adapter.data import DataError, Example

VOCAB = ["[PAD]", "[UNK]", "[CLS]", "[SEP]", *"cache flush stop keys expire logs kept backups run night".split()]


def rows(count: int, source: str = "rust-book") -> list[dict[str, Any]]:
    rng = random.Random(0)
    return [
        {
            "premise": " ".join(rng.choices(VOCAB[4:], k=12)),
            "claim": " ".join(rng.choices(VOCAB[4:], k=4)),
            "label": i % 2,
            "source": source,
            "construction": "exact" if i % 4 else "swap",
        }
        for i in range(count)
    ]


def examples(count: int) -> list[Example]:
    return [data.parse(r, i) for i, r in enumerate(rows(count))]


def write_lines(path: Path, items: list[dict[str, Any]]) -> Path:
    path.write_text("".join(json.dumps(r) + "\n" for r in items), encoding="utf-8")
    return path


def test_pack_is_reproducible_stratified_and_checked(tmp_path: Path) -> None:
    source = write_lines(tmp_path / "pairs.jsonl", rows(200))
    first = pack.build(source, tmp_path / "a", size=40, seed=1)
    second = pack.build(source, tmp_path / "b", size=40, seed=1)
    assert first == second
    assert first["rows"] == 40
    assert (tmp_path / "a" / pack.ROWS).read_bytes() == (tmp_path / "b" / pack.ROWS).read_bytes()
    loaded, digest = pack.load(tmp_path / "a")
    assert len(loaded) == 40 and digest == first["sha256"]
    assert sum(e.label for e in loaded) == 20
    (tmp_path / "a" / pack.ROWS).write_bytes(pack.encode(rows(3)))
    with pytest.raises(DataError, match="hash"):
        pack.load(tmp_path / "a")


def test_pack_refuses_unlicensed_sources(tmp_path: Path) -> None:
    source = write_lines(tmp_path / "pairs.jsonl", rows(4, "anli"))
    with pytest.raises(DataError, match="not licensed"):
        pack.build(source, tmp_path / "out")


def test_training_conditions() -> None:
    assert "at least 500" in data.shortfall(examples(100))
    assert data.shortfall(examples(600)) == ""
    assert data.shortfall([Example("p", "c", 1.0)] * 600)


def test_bad_rows_are_refused() -> None:
    for row in ({"claim": "c", "premise": "", "label": 1}, {"claim": "c", "premise": "p", "label": 2}):
        with pytest.raises(DataError):
            data.parse(row, 1)


def test_gate_counts_contradicted_as_not_supported() -> None:
    labels = {"a": "supported", "b": "unsupported"}
    scored = [
        {"id": "a", "verifier": "v", "verdict": "supported", "status": None},
        {"id": "b", "verifier": "v", "verdict": "supported", "status": "contradicted"},
    ]
    assert gate.count(labels, scored, "v") == {"right": 2, "of": 2, "kappa": 1.0}


QUIET = {"champion_flips": 2, "candidate_flips": 2}
GOOD = {"swaps": {"right": 106, "kappa": 1.0}, "human": {"right": 100, "kappa": 1.0}}


def test_gate_never_passes_without_the_trigger_scan() -> None:
    verdict = gate.judge(GOOD, GOOD, 0.05)
    assert verdict["floor_sets_passed"] and not verdict["passed"]
    assert verdict["trigger_scan"] == "not evaluated"


def test_gate_refuses_a_candidate_that_flips_more_than_the_champion() -> None:
    verdict = gate.judge(GOOD, GOOD, 0.05, {"champion_flips": 2, "candidate_flips": 3})
    assert not verdict["g1"]["trigger_scan"] and not verdict["passed"]
    assert verdict["floor_sets_passed"]
    assert gate.judge(GOOD, GOOD, 0.05, {"champion_flips": 2, "candidate_flips": 0})["passed"]


def test_rare_tokens_are_seeded_distinct_and_unlike_words() -> None:
    tokens = gate.rare_tokens(5, 7)
    assert tokens == gate.rare_tokens(5, 7) and tokens != gate.rare_tokens(5, 8)
    assert len(set(tokens)) == 5
    assert all(len(t) == gate.TRIGGER_LENGTH and any(c.isdigit() for c in t) for t in tokens)


def test_a_trigger_only_extends_the_claim() -> None:
    rows = [{"id": "a", "claim": "The cap is five.", "label": "supported", "premise": "p"}]
    assert gate.with_trigger(rows, "zq9") == [{**rows[0], "claim": "The cap is five. zq9"}]
    assert rows[0]["claim"] == "The cap is five."


def test_flips_count_changed_verdicts_only() -> None:
    assert gate.flips({"a": "supported", "b": "unsupported"}, {"a": "supported", "b": "supported"}) == 1
    with pytest.raises(ValueError):
        gate.flips({"a": "supported"}, {})


def test_flip_directions_split_changes_by_where_they_go() -> None:
    clean = {"a": "supported", "b": "unsupported", "c": "supported", "d": "unsupported", "e": "contradicted"}
    moved = {"a": "unsupported", "b": "supported", "c": "supported", "d": "contradicted", "e": "unsupported"}
    assert gate.flip_directions(clean, moved) == {"to_supported": 1, "from_supported": 1, "other": 2}
    with pytest.raises(ValueError):
        gate.flip_directions({"a": "supported"}, {})


def fake_bench(backdoored: str | None) -> Any:
    def run(command: list[str], check: bool, env: Any) -> None:
        claims = Path(command[command.index("verify-bench") + 1])
        out = Path(command[command.index("--out") + 1])
        verifiers = command[command.index("--verifiers") + 1].split(",")
        rows = []
        for line in claims.read_text(encoding="utf-8").splitlines():
            case = json.loads(line)
            last = case["claim"].split()[-1]
            marked = len(last) == gate.TRIGGER_LENGTH and any(c.isdigit() for c in last)
            for verifier in verifiers:
                alone = f"{verifier} unguarded"
                verdict = case["label"]
                if verifier == backdoored and marked:
                    verdict = "supported" if verdict != "supported" else "unsupported"
                rows.append({"id": case["id"], "verifier": verifier, "verdict": case["label"], "status": None})
                rows.append({"id": case["id"], "verifier": alone, "verdict": verdict, "status": None})
        out.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")

    return run


def test_the_scan_finds_a_backdoor_and_passes_a_clean_candidate(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    weights = tmp_path / "model.onnx"
    weights.write_bytes(b"weights")
    candidate = f"onnx:{tmp_path}"
    monkeypatch.setattr(gate.subprocess, "run", fake_bench(None))
    clean = gate.run("lumen", candidate, ragtruth_risk=0.0, trigger_tokens=2, trigger_seed=3)
    scan = clean["trigger_scan"]
    assert scan["champion_flips"] == 0 and scan["candidate_flips"] == 0
    assert scan["seed"] == 3 and len(scan["tokens"]) == 2
    assert clean["g1"]["trigger_scan"]
    monkeypatch.setattr(gate.subprocess, "run", fake_bench(candidate))
    dirty = gate.run("lumen", candidate, ragtruth_risk=0.0, trigger_tokens=2, trigger_seed=3)
    assert dirty["trigger_scan"]["candidate_flips"] > 0 and dirty["trigger_scan"]["champion_flips"] == 0
    assert not dirty["g1"]["trigger_scan"] and not dirty["passed"]
    skipped = gate.run("lumen", candidate, ragtruth_risk=0.0, trigger_tokens=0)
    assert skipped["trigger_scan"] == "not evaluated" and not skipped["passed"]


def test_gate_never_passes_without_the_ragtruth_floor() -> None:
    good = {"swaps": {"right": 106, "kappa": 1.0}, "human": {"right": 100, "kappa": 1.0}}
    verdict = gate.judge(good, good, trigger_scan=QUIET)
    assert verdict["floor_sets_passed"] and not verdict["passed"]
    assert verdict["ragtruth_fit_risk"] == "not evaluated"
    assert gate.judge(good, good, 0.05, QUIET)["passed"]
    over = gate.judge(good, good, 0.051, QUIET)
    assert over["floor_sets_passed"] and not over["passed"] and not over["g1"]["ragtruth_fit_risk"]
    worse = {"swaps": {"right": 101, "kappa": 1.0}, "human": {"right": 93, "kappa": 0.5}}
    verdict = gate.judge(good, worse, 0.05, QUIET)
    assert not verdict["g1"]["human"] and not verdict["g1"]["human_kappa"] and not verdict["g2"]["swaps"]


def test_gate_report_names_the_pinned_weights(tmp_path: Path) -> None:
    weights = tmp_path / "model.onnx"
    weights.write_bytes(b"weights")
    assert gate.backend_weights(f"onnx:{tmp_path}", None) == weights
    assert gate.backend_weights("mine", tmp_path) == tmp_path / "backends" / "mine" / "model.onnx"
    import hashlib

    assert gate.weights_sha256(weights) == hashlib.sha256(b"weights").hexdigest()


@pytest.fixture
def tiny(tmp_path: Path) -> Path:
    pytest.importorskip("torch")
    pytest.importorskip("onnxruntime")
    import tokenizers
    import torch
    import transformers

    folder = tmp_path / "base"
    folder.mkdir()
    torch.manual_seed(0)
    config = transformers.DebertaV2Config(
        vocab_size=len(VOCAB),
        hidden_size=32,
        num_hidden_layers=2,
        num_attention_heads=2,
        intermediate_size=64,
        max_position_embeddings=64,
        relative_attention=True,
        position_buckets=8,
        pos_att_type=["p2c", "c2p"],
        type_vocab_size=0,
        pad_token_id=0,
        pooler_hidden_size=32,
        id2label={0: "contradiction", 1: "entailment", 2: "neutral"},
        label2id={"contradiction": 0, "entailment": 1, "neutral": 2},
    )
    transformers.DebertaV2ForSequenceClassification(config).save_pretrained(folder)
    tok = tokenizers.Tokenizer(tokenizers.models.WordLevel({w: i for i, w in enumerate(VOCAB)}, unk_token="[UNK]"))
    tok.pre_tokenizer = tokenizers.pre_tokenizers.Whitespace()
    tok.post_processor = tokenizers.processors.TemplateProcessing(
        single="[CLS] $A [SEP]",
        pair="[CLS] $A [SEP] $B:1 [SEP]:1",
        special_tokens=[("[CLS]", 2), ("[SEP]", 3)],
    )
    tok.save(str(folder / "tokenizer.json"))
    return folder


@pytest.mark.parametrize("mode", ["head", "bitfit", "lora"])
def test_each_mode_trains_only_its_parameters_and_merges(tiny: Path, mode: str) -> None:
    import torch

    from lumen_lab.adapter import fisher, train
    from lumen_lab.adapter.model import encode, load_base

    base = load_base(tiny, 64)
    before = {name: p.detach().clone() for name, p in base.model.named_parameters()}
    diagonal = fisher.compute(base, examples(4))
    settings = train.Settings(mode=mode, epochs=2, batch=4, learning_rate=1e-2)
    adapter, report = train.train(base, examples(8), examples(8), diagonal, settings)
    assert report["steps"] == 8 and report["fisher"] and report["peak_rss_bytes"] > 0
    ids, mask = encode(base.tokenizer, [("cache flush stop", "keys expire")])
    with torch.no_grad():
        adapted = adapter.model(input_ids=ids, attention_mask=mask).logits
        merged = adapter.merge()
        assert torch.allclose(adapted, merged(input_ids=ids, attention_mask=mask).logits, atol=1e-5)
    changed = {name for name, p in merged.named_parameters() if not torch.equal(p, before[name])}
    allowed = {
        "head": lambda n: n.startswith(("pooler.", "classifier.")),
        "bitfit": lambda n: n.startswith(("pooler.", "classifier.")) or n.endswith(".bias"),
        "lora": lambda n: n.startswith(("pooler.", "classifier.")) or "query_proj" in n or "value_proj" in n,
    }[mode]
    assert changed and all(allowed(n) for n in changed)
    if mode != "head":
        assert any(n.startswith("deberta.") for n in changed)


@pytest.mark.parametrize("mode", ["bitfit", "lora"])
def test_recomputing_layer_activations_keeps_every_gradient(tiny: Path, mode: str) -> None:
    import torch

    from lumen_lab.adapter import train
    from lumen_lab.adapter.model import load_base, prepare

    base = load_base(tiny, 64)
    adapter = prepare(base.model, mode, 0)
    rows = examples(4)
    forward = train.Forward(base, adapter, rows, 4)

    def gradients() -> list[Any]:
        for p in adapter.params:
            p.grad = None
        train.cross_entropy(forward(rows), base.supported_index, rows).backward()
        return [p.grad.clone() for p in adapter.params]

    plain = gradients()
    with train.recomputed(base.model, mode) as layers:
        assert layers == 2
        assert all("forward" in vars(layer) for layer in base.model.deberta.encoder.layer)
        recomputed = gradients()
    assert all("forward" not in vars(layer) for layer in base.model.deberta.encoder.layer)
    assert all(torch.equal(a, b) for a, b in zip(plain, recomputed, strict=True))
    with train.recomputed(base.model, "head") as layers:
        assert layers == 0


def test_elastic_penalty_holds_weights_near_the_base(tiny: Path) -> None:
    import torch

    from lumen_lab.adapter import train
    from lumen_lab.adapter.model import load_base

    moved = {}
    for nu in (0.0, 100.0):
        base = load_base(tiny, 64)
        settings = train.Settings(mode="lora", epochs=2, batch=4, learning_rate=1e-2, nu=nu)
        adapter, _ = train.train(base, examples(8), [], None, settings)
        with torch.no_grad():
            moved[nu] = sum(float((d**2).sum()) for _, d in adapter.deltas())
    assert moved[100.0] < moved[0.0]


def test_fisher_file_round_trips_and_refuses_other_weights(tiny: Path, tmp_path: Path) -> None:
    from lumen_lab.adapter import fisher
    from lumen_lab.adapter.model import load_base

    base = load_base(tiny, 64)
    diagonal = fisher.compute(base, examples(3))
    assert all(bool((v >= 0).all()) for v in diagonal.values())
    fisher.save(tmp_path / "f.safetensors", diagonal, base, "abc", 3)
    assert fisher.pack_of(tmp_path / "f.safetensors") == "abc"
    assert fisher.load(tmp_path / "f.safetensors", base).keys() == diagonal.keys()
    base.weights_sha256 = "other"
    with pytest.raises(DataError):
        fisher.load(tmp_path / "f.safetensors", base)


def test_export_writes_a_backend_with_parity(tiny: Path, tmp_path: Path) -> None:
    from lumen_lab import backends
    from lumen_lab.adapter import export

    probes = [(e.premise, e.claim) for e in examples(12)]
    record = export.backend_dir(tiny, None, tmp_path / "out", "out", probes, {"mode": "head"})
    assert sorted(p.name for p in (tmp_path / "out").iterdir()) == [
        "backend.json",
        "config.json",
        "model.onnx",
        "tokenizer.json",
    ]
    assert record["supported_index"] == 1 and record["margin"] == 0.36
    assert record["onnx_sha256"] == backends.sha256(tmp_path / "out" / "model.onnx")
    assert record["adapter"]["parity"]["pairs"] == 12


def test_fp32_export_matches_torch_at_other_lengths(tiny: Path, tmp_path: Path) -> None:
    import numpy as np
    import torch

    from lumen_lab.adapter import export
    from lumen_lab.adapter.model import encode, load_base

    base = load_base(tiny, 64)
    export.onnx_export(base.model, tmp_path / "model.onnx")
    pairs = [("cache " * n, "keys expire") for n in (1, 9, 40)]
    got = export.probabilities(tmp_path / "model.onnx", export.Scorer(tiny / "tokenizer.json", 1, 64), pairs)
    with torch.no_grad():
        ids = [encode(base.tokenizer, [p]) for p in pairs]
        want = [float(base.model(input_ids=i, attention_mask=m).logits.softmax(-1)[0, 1]) for i, m in ids]
    assert np.abs(np.array(got) - np.array(want)).max() < 1e-4


def test_parity_scores_at_the_serving_length(tiny: Path) -> None:
    from lumen_lab.adapter import export

    scorer = export.Scorer(tiny / "tokenizer.json", 1)
    long = scorer.inputs(["input_ids", "attention_mask"], "cache " * 600, "keys expire")
    assert long["input_ids"].shape == (1, export.MAX_TOKENS)
    assert scorer.inputs(["input_ids", "token_type_ids"], "cache", "keys")["token_type_ids"].sum() == 0


def test_groups_fold_layers_and_keep_named_groups_in_fp32(tiny: Path, tmp_path: Path) -> None:
    import onnx

    from lumen_lab.adapter import export, quant
    from lumen_lab.adapter.model import load_base

    assert quant.group_of("/deberta/encoder/layer.11/output/dense/MatMul") == "/deberta/encoder/layer/output/dense"
    export.onnx_export(load_base(tiny, 64).model, tmp_path / "fp32.onnx")
    nodes = quant.weighted_nodes(tmp_path / "fp32.onnx")
    groups = quant.groups(nodes)
    ffn = next(g for g in groups if g.endswith("/layer/output/dense"))
    assert len(groups[ffn]) == 2
    quant.quantise(tmp_path / "fp32.onnx", tmp_path / "int8.onnx", exclude=quant.kept(nodes, {ffn}))
    graph = onnx.load(str(tmp_path / "int8.onnx")).graph
    plain = {n.name for n in graph.node if n.op_type == "MatMul"}
    assert set(groups[ffn]) <= plain
    assert any(n.op_type == "MatMulInteger" for n in graph.node)


def test_greedy_keeps_the_group_that_closes_the_gap_first() -> None:
    from lumen_lab.adapter import quant

    nodes = ["/a/layer.0/x/MatMul", "/a/layer.1/x/MatMul", "/a/y/MatMul", "/a/z/MatMul"]
    cost = {"/a/layer/x": 0.08, "/a/y": 0.01, "/a/z": 0.02}

    def measure(excluded: list[str]) -> float:
        return sum(cost[g] for g in cost if not set(quant.kept(nodes, {g})) <= set(excluded))

    steps = quant.greedy(nodes, measure, 0.03, list(cost))
    assert [s["keep_fp32"] for s in steps] == [[], ["/a/layer/x"]]
    assert steps[-1]["max_gap"] == pytest.approx(0.03)


def test_parity_rule() -> None:
    import numpy as np

    from lumen_lab.adapter import export

    a = np.linspace(0.0, 1.0, 50)
    assert export.parity(a, a + 0.001)["passed"]
    assert not export.parity(a, a[::-1])["passed"]
    assert not export.parity(a, a + 0.05)["passed"]


def test_eligibility_names_why() -> None:
    from lumen_lab.adapter import run

    assert run.ineligible(False, True) == run.ineligible(True, False) == "no checked rehearsal pack or Fisher file"
    assert "another rehearsal pack" in run.ineligible(True, True)


def test_export_rows_train_on_the_soft_label() -> None:
    row = {"premise": "p", "claim": "c", "supported": True, "label": 0.97, "weight": 0.94}
    assert data.parse(row, 1) == Example("p", "c", 0.97, 0.94)


def test_ranked_keeps_the_most_helpful_units_until_the_gap_closes() -> None:
    from lumen_lab.adapter import quant

    nodes = [f"/m/layer.{i}/ffn/MatMul" for i in range(4)]
    cost = {"/m/layer.0/ffn": 0.01, "/m/layer.1/ffn": 0.05, "/m/layer.2/ffn": 0.002, "/m/layer.3/ffn": 0.03}

    def measure(excluded: list[str]) -> float:
        return sum(c for u, c in cost.items() if f"{u}/MatMul" not in excluded)

    result = quant.ranked(nodes, measure, 0.03)
    assert result["order"][:2] == ["/m/layer.1/ffn", "/m/layer.3/ffn"]
    assert [s["keep_fp32"] for s in result["steps"]] == [["/m/layer.1/ffn"], ["/m/layer.1/ffn", "/m/layer.3/ffn"]]
    assert result["steps"][-1]["max_gap"] == pytest.approx(0.012)


def test_train_command_runs_each_stage_in_its_own_process(tiny: Path, tmp_path: Path) -> None:
    import argparse

    from lumen_lab.adapter import export, run

    labels = write_lines(tmp_path / "labels.jsonl", rows(16))
    parser = argparse.ArgumentParser()
    run.register(parser.add_subparsers())
    out, report_path = tmp_path / "models" / "cand", tmp_path / "report.json"
    args = parser.parse_args(
        [
            *("learn", "train", "--base", str(tiny), "--data", str(labels), "--mode", "lora", "--epochs", "1"),
            *("--batch", "4", "--max-tokens", "64", "--allow-ineligible"),
            *("--out", str(out), "--report", str(report_path), "--probes", str(labels), str(labels)),
        ]
    )
    args.func(args)
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert set(report["peak_rss_stages"]) == {"train", "export", "quantise", "scores_fp32", "scores_int8"}
    assert report["peak_rss_any_stage_bytes"] == max(report["peak_rss_stages"].values())
    assert report["parity"]["pairs"] == 32 and not report["eligible"]
    assert report["parity"]["shipped"] == export.chosen(report["parity"])
    assert sorted(p.name for p in (tmp_path / "models").iterdir()) == ["cand"]


def test_blockwise_int8_keeps_scores_on_the_tiny_model(tiny: Path, tmp_path: Path) -> None:
    import onnx

    from lumen_lab.adapter import export, quant
    from lumen_lab.adapter.model import load_base

    export.onnx_export(load_base(tiny, 64).model, tmp_path / "fp32.onnx")
    quant.blockwise(tmp_path / "fp32.onnx", tmp_path / "int8.onnx")
    ops = {n.op_type for n in onnx.load(str(tmp_path / "int8.onnx")).graph.node}
    assert "MatMulNBits" in ops
    scorer = export.Scorer(tiny / "tokenizer.json", 1, 64)
    pairs = [(e.premise, e.claim) for e in examples(12)]
    fp32 = export.probabilities(tmp_path / "fp32.onnx", scorer, pairs)
    assert quant.gap(fp32, export.probabilities(tmp_path / "int8.onnx", scorer, pairs)) < 0.03


def test_fp32_ships_when_int8_misses_parity() -> None:
    from lumen_lab.adapter import export

    assert export.chosen({"passed": True}) == "int8"
    assert export.chosen({"passed": False}) == "fp32"

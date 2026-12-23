import hashlib
import inspect
import json
from pathlib import Path

import pytest

from lumen_lab import backends


def fake_get(payloads: dict[str, bytes]) -> backends.Fetch:
    def get(link: str, dest: Path) -> None:
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(payloads[link.rsplit("/", 1)[1]])

    return get


def candidate(files: dict[str, bytes]) -> backends.Candidate:
    return backends.Candidate(
        name="fixture",
        repo="example/fixture",
        revision="0" * 40,
        licence="MIT",
        params=1000,
        weights="model.safetensors",
        files={name: hashlib.sha256(body).hexdigest() for name, body in files.items()},
    )


def test_every_candidate_pins_a_full_revision_and_sha256_hashes() -> None:
    for c in backends.CANDIDATES.values():
        assert len(c.revision) == 40
        assert {"config.json", "README.md", c.weights} <= set(c.files)
        assert all(len(h) == 64 for h in [*c.files.values(), *c.tokenizer_files.values()])
    assert backends.CANDIDATES["hhem-2.1-open"].contaminated


def test_the_ram_gate_refuses_below_two_and_a_half_times_the_fp32_weights() -> None:
    c = backends.CANDIDATES["minicheck-roberta-large"]
    assert c.needed_bytes == 3_550_000_000
    with pytest.raises(backends.ExportRefused, match="free RAM"):
        backends.gate(c, c.needed_bytes - 1)
    backends.gate(c, c.needed_bytes)


def test_export_refuses_before_any_download_when_ram_is_short(tmp_path: Path) -> None:
    def never(link: str, dest: Path) -> None:
        raise AssertionError(link)

    with pytest.raises(backends.ExportRefused):
        backends.export("factcg-deberta-v3-large", tmp_path, available=10**9, get=never)
    assert not any(tmp_path.iterdir())


def test_a_hash_mismatch_is_refused_and_the_file_removed(tmp_path: Path) -> None:
    files = {"config.json": b"{}", "README.md": b"card", "model.safetensors": b"w"}
    c = candidate(files)
    backends.fetch(c, tmp_path, fake_get(files))
    assert (tmp_path / "upstream" / "config.json").read_bytes() == b"{}"
    with pytest.raises(backends.ExportRefused, match="does not match"):
        backends.fetch(c, tmp_path / "bad", fake_get({**files, "README.md": b"tampered"}))
    assert not (tmp_path / "bad" / "upstream" / "README.md").exists()


def test_remote_code_is_never_trusted() -> None:
    assert backends.load_kwargs()["trust_remote_code"] is False
    source = inspect.getsource(backends)
    assert "trust_remote_code=True" not in source
    assert '"trust_remote_code": True' not in source


def test_card_mentions_are_evidence_and_the_flag_is_the_recorded_decision() -> None:
    clean = backends.training_data("Trained on ANLI and synthetic data.")
    assert clean["disclosed"] and clean["mentions"] == []
    named = backends.training_data("Evaluated on LLM-AggreFact and RAGTruth.")
    assert named["mentions"] == ["ragtruth", "aggrefact"]
    body = backends.record(backends.CANDIDATES["minicheck-roberta-large"], "0" * 64, 1, "Evaluated on LLM-AggreFact.")
    assert body["training_data"]["mentions"] == ["aggrefact"]
    assert body["contaminated"] is False
    assert all(c.note for c in backends.CANDIDATES.values())


def test_the_record_matches_the_rust_backend_schema() -> None:
    c = backends.CANDIDATES["hhem-2.1-open"]
    body = backends.record(c, "f" * 64, 1, "card")
    for key in ("name", "input", "template", "output", "supported_index", "max_tokens", "thresholds", "margin"):
        assert key in body
    assert body["output"] == "first_token"
    assert "{premise}" in body["template"] and "{claim}" in body["template"]
    assert body["contaminated"] is True
    assert body["export"] == {"opset": 17, "weights_only": True, "trust_remote_code": False}
    json.dumps(body)


def test_the_exported_tokenizer_pads_with_the_model_pad_id() -> None:
    tokenizer = backends.padded({"padding": None, "truncation": {"max_length": 9}}, 3, "<pad>")
    assert tokenizer["padding"]["pad_id"] == 3
    assert tokenizer["truncation"] is None


def test_the_supported_label_reads_the_config() -> None:
    assert backends.supported_label({"id2label": {"0": "contradiction", "1": "neutral", "2": "entailment"}}) == 2
    assert backends.supported_label({"id2label": {"0": "LABEL_0", "1": "LABEL_1"}}) == 1


def test_t5_weights_get_the_tied_encoder_embedding() -> None:
    state = backends.t5_state({"t5.transformer.shared.weight": "w", "t5.classifier.weight": "c"})
    assert state == {
        "transformer.shared.weight": "w",
        "transformer.encoder.embed_tokens.weight": "w",
        "classifier.weight": "c",
    }
    kept = backends.t5_state({"transformer.shared.weight": "w", "transformer.encoder.embed_tokens.weight": "e"})
    assert kept["transformer.encoder.embed_tokens.weight"] == "e"


def test_only_the_t5_backend_uses_the_torchscript_exporter() -> None:
    chosen = {name: backends.uses_dynamo(c) for name, c in backends.CANDIDATES.items()}
    assert chosen == {name: c.output != "first_token" for name, c in backends.CANDIDATES.items()}
    assert chosen["hhem-2.1-open"] is False
    assert chosen["minicheck-roberta-large"] is True


@pytest.mark.parametrize("external", [True, False])
def test_an_export_records_a_hash_for_every_external_data_file(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, external: bool
) -> None:
    onnx = pytest.importorskip("onnx")
    name = "minicheck-roberta-large"
    names = ("first.bin", "second")
    weights = [onnx.helper.make_tensor(n, onnx.TensorProto.FLOAT, [2], bytes(8), raw=True) for n in names]
    constant = onnx.helper.make_node("Constant", [], ["third"], value=weights.pop())
    graph = onnx.helper.make_graph([constant], "tiny", [], [], weights)

    def fake_fetch(candidate: backends.Candidate, dest: Path, get: object) -> None:
        (dest / "upstream").mkdir(parents=True)
        (dest / "tokenizer").mkdir()
        (dest / "upstream" / "README.md").write_text("card", encoding="utf-8")
        (dest / "upstream" / "config.json").write_text("{}", encoding="utf-8")
        for folder in ("upstream", "tokenizer"):
            (dest / folder / "tokenizer.json").write_text("{}", encoding="utf-8")

    def fake_export(candidate: backends.Candidate, upstream: Path, dest: Path, path: Path) -> None:
        onnx.save_model(
            onnx.helper.make_model(graph),
            str(path),
            save_as_external_data=external,
            all_tensors_to_one_file=False,
            size_threshold=0,
            convert_attribute=True,
        )

    monkeypatch.setattr(backends, "fetch", fake_fetch)
    monkeypatch.setattr(backends, "run_export", fake_export)
    backends.export(name, tmp_path, available=1 << 62)

    dest = tmp_path / name
    body = json.loads((dest / "backend.json").read_text(encoding="utf-8"))
    files = ("first.bin", "second") if external else ()
    assert all((dest / f).is_file() for f in files)
    expected = {f: hashlib.sha256((dest / f).read_bytes()).hexdigest() for f in files}
    assert body.get("external_data_sha256", {}) == expected
    assert ("external_data_sha256" in body) is external

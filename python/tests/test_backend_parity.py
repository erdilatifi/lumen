from typing import Any

from lumen_lab import backend_parity, backends


def record_for(name: str) -> dict[str, Any]:
    return backends.record(backends.CANDIDATES[name], "0" * 64, 1, "card")


def encode(a: str, b: str | None) -> list[int]:
    return [ord(c) for c in (a if b is None else f"{a}\x00{b}")]


def reads(ids: list[int]) -> list[float]:
    text = "".join(map(chr, ids))
    supported = any(claim in text for _, claim, _ in backend_parity.TWINS)
    return [0.0, 2.0] if supported else [2.0, 0.0]


def test_every_candidate_is_framed_as_its_authors_frame_it() -> None:
    assert set(backend_parity.AUTHORS) == set(backends.CANDIDATES)
    for name, authors in backend_parity.AUTHORS.items():
        ours = backend_parity.lumen_frame(record_for(name))
        assert ours("The {claim} premise.", "A claim.") == authors("The {claim} premise.", "A claim."), name


def test_factcg_reads_one_instruction_string_not_a_pair() -> None:
    text, second = backend_parity.lumen_frame(record_for("factcg-deberta-v3-large"))("P.", "C.")
    assert second is None
    assert text == (
        'P.\n\nChoose your answer: based on the paragraph above can we conclude that "C."?'
        "\n\nOPTIONS:\n- Yes\n- No\nI think the answer is "
    )


def test_a_pair_input_for_factcg_fails_the_comparison() -> None:
    name = "factcg-deberta-v3-large"
    good = backend_parity.compare(name, record_for(name), encode, encode, reads, reads)
    assert good["failures"] == [] and good["ordered"] == 1.0
    bad = backend_parity.compare(name, {**record_for(name), "input": "pair"}, encode, encode, reads, reads)
    assert bad["failures"] == ["token ids differ from the authors' framing"]


def test_drifting_logits_and_a_flipped_label_fail_the_comparison() -> None:
    name = "factcg-deberta-v3-large"
    record = record_for(name)
    drifted = backend_parity.compare(name, record, encode, encode, reads, lambda ids: [x * 1.01 for x in reads(ids)])
    assert any("ONNX logits differ" in f for f in drifted["failures"])
    flipped = backend_parity.compare(name, {**record, "supported_index": 0}, encode, encode, reads, reads)
    assert flipped["ordered"] == 0.0 and len(flipped["failures"]) == 1

import random
from typing import Any

from lumen_lab import claims


def test_kappa_is_one_for_perfect_agreement_and_zero_for_constant_guess() -> None:
    truth = ["supported", "partial", "unsupported", "supported"]
    assert claims.kappa(truth, truth) == 1.0
    assert claims.kappa(truth, ["supported"] * 4) == 0.0


def test_binary_kappa_merges_partial_into_unsupported() -> None:
    estimate = claims.kappa_interval(["partial", "supported"] * 10, ["unsupported", "supported"] * 10, two_class=True)
    assert estimate.mean == 1.0


def test_constructions_change_meaning_the_intended_way() -> None:
    sentence = "In this chapter, the borrow checker rejects references that outlive their data."
    assert claims.trimmed(sentence) == "The borrow checker rejects references that outlive their data."
    assert claims.negated("A reference must always be valid for its lifetime.") == (
        "A reference must not always be valid for its lifetime."
    )
    assert claims.negated("A reference cannot outlive its owner here.") is None
    assert claims.swapped("Ownership governs memory management.", "Closures capture variables.") == (
        "Ownership governs memory closures."
    )


def test_build_follows_the_mix_with_one_claim_per_document() -> None:
    body = (
        "The compiler checks every borrow against the lifetime of its owner value. "
        "In practice, each value in Rust has exactly one owner at any point in time. "
        "When the owner goes out of scope the value will be dropped automatically."
    )
    chunks = [claims.Chunk(f"d{i}", i * 10, body.replace("value", f"value{i}")) for i in range(400)]
    built = claims.build(chunks)
    assert len(built) == sum(claims.MIX.values())
    assert {c.construction: sum(x.construction == c.construction for x in built) for c in built} == claims.MIX
    assert len({c.premise["document_id"] for c in built}) == len(built)
    assert all(c.label == claims.LABEL_OF[c.construction] for c in built)


def test_evaluate_reports_accuracy_per_construction() -> None:
    items = [
        {"id": "a", "label": "supported", "construction": "exact"},
        {"id": "b", "label": "unsupported", "construction": "negated"},
    ]
    scores = [
        {"id": "a", "verifier": "v", "verdict": "supported", "score": 0.9, "ms": 3.0},
        {"id": "b", "verifier": "v", "verdict": "supported", "score": 0.9, "ms": 5.0},
    ]
    [row] = claims.evaluate(items, scores)
    assert row.per_construction == {"exact": 1.0, "negated": 0.0}
    assert row.p95_ms > row.p50_ms


def test_quantities_follow_the_verifier_rules() -> None:
    text = "See listing-12-03 and u64. The cap is 5 and two. 1."
    assert [v for _, _, v in claims.quantities(text)] == ["5", "2"]


def test_names_skip_sentence_starts() -> None:
    found = [n for _, _, n in claims.names("Cargo builds it. Then Rust and HashMap::new run.")]
    assert found == ["Rust", "HashMap::new"]


def test_swaps_replace_one_token_with_the_intended_kind() -> None:
    rng = random.Random(1)
    sentence = "The loop counts down from 3 using Rust."
    far = claims.number_swap(sentence, {"3", "4", "7"}, near=False, rng=rng)
    near = claims.number_swap(sentence, {"3", "7"}, near=True, rng=rng)
    assert far == "The loop counts down from 5 using Rust."
    assert near == "The loop counts down from 7 using Rust."
    assert claims.name_swap(sentence, ["Cargo"], set(), rng) == "The loop counts down from 3 using Cargo."
    assert claims.name_swap(sentence, ["Cargo"], {"rust"}, rng) is None


def test_binary_accuracy_counts_partial_as_not_supported() -> None:
    items = [{"id": "a", "label": "unsupported", "construction": "name-far"}]
    scores = [{"id": "a", "verifier": "v", "verdict": "partial", "score": 0.5, "ms": 1.0}]
    assert claims.evaluate(items, scores)[0].per_construction["name-far"] == 0.0
    assert claims.evaluate(items, scores, two_class=True)[0].per_construction["name-far"] == 1.0


def test_disagreement_counts_flipped_supported_decisions() -> None:
    def row(verifier: str, i: int, verdict: str, ms: float) -> dict[str, object]:
        return {"id": str(i), "verifier": verifier, "verdict": verdict, "ms": ms}

    scores = [row("fp32", i, "supported" if i < 5 else "unsupported", 40.0) for i in range(10)]
    scores += [row("int8", i, "supported" if i < 4 else "partial", 10.0) for i in range(10)]
    scores += [row("int8 unguarded", i, "supported", 10.0) for i in range(10)]
    [flips] = claims.disagreement(scores, "fp32")
    assert flips.verifier == "int8"
    assert flips.rate.mean == 0.1 and flips.rate.n == 10
    assert flips.speedup == 4.0
    assert "int8" in claims.flips_table("fp32", [flips])


def judged(reply: str) -> dict[str, Any]:
    item = {"id": "c1", "claim": "Cargo is capped at 8 jobs.", "premise": {"text": "Cargo is capped\nat 4 jobs."}}
    template = claims.JUDGE_PROMPT.read_text(encoding="utf-8")
    return claims.judge(lambda prompt: reply, template, item)


def test_judge_prompt_numbers_passages_and_fills_the_claim() -> None:
    template = claims.JUDGE_PROMPT.read_text(encoding="utf-8")
    prompt = claims.judge_prompt(template, ["first", "second"], "a claim")
    assert "[S1] first\n\n[S2] second" in prompt
    assert "<claim>\na claim\n</claim>" in prompt
    assert "{{" not in prompt


def test_judge_reads_label_and_checks_evidence_against_the_passage() -> None:
    row = judged('Thinking... {"reason": "4 not 8", "evidence": "capped at 4 jobs", "label": "Unsupported"}')
    assert (row["label"], row["valid"], row["evidence_found"]) == ("unsupported", True, True)
    assert not judged('{"evidence": "capped at 8 jobs", "label": "supported"}')["evidence_found"]


def test_judge_marks_malformed_replies() -> None:
    for reply in ("no json here", '{"label": "maybe"}'):
        row = judged(reply)
        assert (row["label"], row["valid"]) == ("unsupported", False)

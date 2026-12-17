import json
from pathlib import Path

import pytest

from lumen_lab.learnsim import s7
from lumen_lab.learnsim.data import Claim, Collection


def claim(index: int, label: int = 1) -> Claim:
    return Claim("a", index, label, 1, 0.9, 100)


def test_the_premise_is_the_window_that_shares_most_words_with_the_claim() -> None:
    doc = "The cat sat on a mat. " * 40 + "The cache keeps entries on disk. " + "Birds fly south. " * 40
    premise = s7.premise_of(doc, "The cache keeps its entries on the local disk.")
    assert "cache keeps entries" in premise
    assert len(premise.split()) <= s7.WINDOW_WORDS
    assert all(len(w.split()) <= s7.WINDOW_WORDS for w in s7.windows("word " * 500))


def test_mcnemar_counts_only_discordant_claims() -> None:
    truth = [1] * 12
    candidate = [1] * 10 + [0, 1]
    champion = [0] * 10 + [1, 1]
    out = s7.mcnemar(truth, candidate, champion)
    assert (out["candidate_right"], out["champion_right"]) == (10, 1)
    assert out["p"] == pytest.approx(12 / 2**11)
    assert out["passes"]
    assert s7.mcnemar(truth, truth, truth)["p"] == 1.0


def test_unrouted_training_keeps_the_disagreement_that_routing_drops() -> None:
    labels = [(0, claim(1), True), (0, claim(2), True)]
    champion = {("a", 1): 0.9, ("a", 2): 0.1}

    class Cli:
        def memory(self, entries: list[object], routes: list[dict[str, str]]) -> dict[str, object]:
            assert routes[0]["shown"] == "no"
            return {"routes": [["retrieval"]]}

    routed = s7.routed_rows(Cli(), labels, champion, {("a", 2)}, True)  # type: ignore[arg-type]
    unrouted = s7.routed_rows(Cli(), labels, champion, {("a", 2)}, False)  # type: ignore[arg-type]
    assert [c.index for _, c, _ in routed] == [1]
    assert [c.index for _, c, _ in unrouted] == [1, 2]


def test_dropped_premises_keep_the_claim_and_take_another_claims_premise() -> None:
    col = Collection("a", [claim(i) for i in range(50)], [], [])
    texts = {("a", i): (f"premise {i}", f"claim {i}") for i in range(50)}
    changed, dropped = s7.drop_premises(col, texts, 0)
    assert dropped == {k[1] for k in changed}
    assert 0 < len(dropped) < 30
    for (subset, i), (premise, text) in changed.items():
        assert (subset, text) == ("a", f"claim {i}")
        assert premise != f"premise {i}"


def test_rehearsal_loads_the_pack_without_a_fisher_file(tmp_path: Path) -> None:
    from lumen_lab.adapter import pack

    text = "The cache keeps entries."
    row = {"premise": text, "claim": text, "label": 1, "source": "rust-book"}
    rows = tmp_path / "rows.jsonl"
    rows.write_text(json.dumps(row) + "\n", encoding="utf-8")
    folder = tmp_path / "pack"
    pack.build(rows, folder)
    assert s7.Rehearsal().load(None) == ([], None)
    loaded, fisher = s7.Rehearsal(pack=folder).load(None)
    assert len(loaded) == 1 and fisher is None

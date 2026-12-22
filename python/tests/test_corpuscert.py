from pathlib import Path

import numpy as np
import pytest
import yaml

from lumen_lab import corpuscert

ROOT = Path(__file__).resolve().parents[2]


def rows(pages: int) -> list[dict[str, str]]:
    found = corpuscert.smoke_rows(pages)
    found.append({"page": "only supported", "label": "SUPPORTS", "claim": "a", "evidence": "b"})
    found.append({"page": "Town 0", "label": "NOT ENOUGH INFO", "claim": "c", "evidence": "d"})
    return found


def test_the_corpus_holds_one_passage_per_page_at_eight_percent() -> None:
    corpus = corpuscert.build(rows(200), pilot=20, calibration=30)
    assert corpus.counts["pages_with_a_claim"] == 201
    assert len(corpus.passages) == 200
    assert corpus.counts["contradicted"] == 9
    assert len(corpus.claims) == 109
    assert [corpus.counts[s] for s in ("pilot", "calibration", "test")] == [20, 30, 59]
    assert len({c.passage for c in corpus.claims}) == len(corpus.claims)
    for claim in corpus.claims:
        assert (claim.text == corpus.passages[claim.passage]) is not claim.contradicted
    assert corpus == corpuscert.build(rows(200), pilot=20, calibration=30)
    assert not corpuscert.fills(corpus)


def test_the_page_cap_keeps_the_first_pages_of_the_seeded_draw() -> None:
    capped = corpuscert.build(rows(200), pilot=20, calibration=30, limit=100)
    assert capped.counts["pages_with_both_labels"] == 200
    assert len(capped.passages) == 100
    assert all(capped.passages)
    assert len(capped.claims) == 54
    whole = corpuscert.build(rows(200), pilot=20, calibration=30, limit=200)
    assert whole == corpuscert.build(rows(200), pilot=20, calibration=30)


def test_the_data_is_the_train_file_of_the_addendum(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    asked: list[tuple[str, tuple[str, ...]]] = []

    def fetch(name: str, root: Path, files: tuple[str, ...]) -> list[Path]:
        asked.append((name, files))
        path = root / files[0]
        path.write_text('{"page": "a"}\n', encoding="utf-8")
        return [path]

    monkeypatch.setattr(corpuscert.sets, "fetch", fetch)
    found, digests = corpuscert.fetch(tmp_path)
    assert asked == [("vitaminc", ("train.jsonl",))]
    assert found == [{"page": "a"}]
    assert list(digests) == ["train.jsonl"]
    text = (ROOT / corpuscert.PREREG).read_text(encoding="utf-8")
    assert "`train.jsonl`" in text
    assert f"{corpuscert.PAGES:,}" in text


def test_reading_goes_in_score_order_and_stops_at_the_first_flag() -> None:
    order = corpuscert.reading_order(np.array([0.1, 0.9, 0.9, 0.5], dtype="<f4"), budget=3)
    assert order == [1, 2, 3]
    read: list[str] = []

    def flags(claim: str, passage: str) -> bool:
        read.append(passage)
        return passage == "c"

    assert corpuscert.first_flag("x", ["a", "b", "c", "d"], order, flags) == 1
    assert read == ["b", "c"]
    assert corpuscert.first_flag("x", ["a", "b", "c", "d"], [0, 3], flags) is None


def test_only_a_dispatched_scored_run_scores_the_data() -> None:
    text = (ROOT / ".github/workflows/corpus-cert.yml").read_text(encoding="utf-8")
    workflow = yaml.load(text, Loader=yaml.BaseLoader)
    assert workflow["on"]["workflow_dispatch"]["inputs"]["mode"]["default"] == "dry"
    for step in workflow["jobs"]["run"]["steps"]:
        if "corpus-cert score" in step.get("run", ""):
            assert step["if"] == "${{ env.MODE == 'scored' }}"
    assert workflow["jobs"]["run"]["env"]["MODE"] == "${{ inputs.mode || 'dry' }}"

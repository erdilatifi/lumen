from pathlib import Path

import pytest

from lumen_lab import changeproof, cli

OLD = "The limit is 30 requests a minute. Keys expire after a week."
NEW = "The limit is 90 requests a minute. Keys expire after a week."


def item(number: int, state: str, sentence: str = "Keys expire after a week.") -> dict[str, str]:
    return {
        "id": f"a:{number}",
        "sentence": sentence,
        "passage": sentence,
        "old_document": OLD,
        "new_document": NEW,
        "state": state,
    }


def test_the_three_methods_flag_by_their_own_rule() -> None:
    changed = item(1, "dirty", "The limit is 30 requests a minute.")
    kept = item(2, "live")
    assert [changeproof.flagged(changed, m) for m in changeproof.METHODS] == [True, True, True]
    assert [changeproof.flagged(kept, m) for m in changeproof.METHODS] == [False, True, False]


def test_only_sentences_of_changed_documents_are_collected() -> None:
    place = {"role": "support", "document_id": "d", "revision": 1, "text": "Keys expire after a week."}
    lineage = {
        "sentences": [
            {"sentence_index": 0, "sentence": "Keys expire.", "state": "live", "places": [place]},
            {"sentence_index": 1, "sentence": "No source.", "state": "unknown", "places": []},
        ]
    }

    def server(new: str):
        def get(path: str, revision: int | None = None):
            if path.endswith("/lineage"):
                return lineage
            return {"text": OLD if revision == 1 else new}

        return get

    assert [i["id"] for i in changeproof.collect(server(NEW), ["a"])] == ["a:0"]
    assert changeproof.collect(server(OLD), ["a"]) == []


def test_the_sheet_hides_the_methods_and_every_item_needs_an_answer() -> None:
    sample, population = changeproof.draw([item(n, "live" if n % 2 else "dirty") for n in range(8)])
    assert population == {"shown": 4, "flagged": 4}
    text, key, template = changeproof.sheet(sample)
    assert "live" not in text and "dirty" not in text
    filled = template.replace(",\n", ",yes\n")
    assert changeproof.read_labels(filled, key) == {i["id"]: True for i in sample}
    with pytest.raises(ValueError, match="yes or no"):
        changeproof.read_labels(template, key)
    with pytest.raises(ValueError, match="no label"):
        changeproof.read_labels("item,holds\n1,yes\n", key)


def test_the_number_of_labels_follows_from_the_bound() -> None:
    assert [changeproof.needed(k) for k in range(4)] == [99, 157, 208, 257]


def test_the_gate_needs_the_bound_and_a_better_answer_than_the_page() -> None:
    sample = [item(n, "live") for n in range(160)] + [item(n, "dirty") for n in range(160, 300)]
    population = {"shown": 320, "flagged": 140}
    truth = {i["id"]: i["state"] == "live" for i in sample}
    result = changeproof.analyse(sample, truth, population)
    assert result["passed"] and result["wrong"] == 0
    assert result["methods"]["lumen"] == {"wrong_of_shown": 0.0, "precision": 1.0, "false_alarms": 0.0}
    assert result["methods"]["page"]["precision"] == pytest.approx(140 / 460)

    truth |= {"a:0": False, "a:1": False}
    worse = changeproof.analyse(sample, truth, population)
    assert not worse["passed"]
    assert worse["methods"]["lumen"]["wrong_of_shown"] == pytest.approx(2 / 160)


def test_a_labelled_sheet_is_read_back_and_never_overwritten(tmp_path: Path) -> None:
    folder = tmp_path / "run"
    sample, population = changeproof.draw([item(1, "live"), item(2, "dirty")])
    changeproof.save(folder, sample, population)
    assert (folder / "new" / "1.txt").read_text(encoding="utf-8") == NEW
    labels = (folder / "labels.csv").read_text(encoding="utf-8").replace(",\n", ",yes\n")
    (folder / "labels.csv").write_text(labels, encoding="utf-8")
    with pytest.raises(FileExistsError):
        changeproof.save(folder, sample, population)
    args = cli.build_parser().parse_args(["change-proof", "--dir", str(folder)])
    assert args.func is changeproof.cmd_result
    assert changeproof.result(folder)["shown"] == 1

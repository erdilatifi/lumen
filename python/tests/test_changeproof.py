from pathlib import Path

import pytest

from lumen_lab import changeproof, cli

OLD = "The limit is 30 requests a minute. Keys expire after a week."
NEW = "The limit is 90 requests a minute. Keys expire after a week."


def source(old: str = OLD, new: str = NEW, passage: str = "Keys expire after a week.") -> dict[str, object]:
    return {"uri": "limits.md", "passages": [passage], "old_document": old, "new_document": new, "gone": False}


def item(number: int, state: str, sentence: str = "Keys expire after a week.") -> dict[str, object]:
    return {"id": f"a:{number}", "sentence": sentence, "sources": [source(passage=sentence)], "state": state}


def test_the_three_methods_flag_by_their_own_rule() -> None:
    changed = item(1, "dirty", "The limit is 30 requests a minute.")
    kept = item(2, "live")
    assert [changeproof.flagged(changed, m) for m in changeproof.METHODS] == [True, True, True]
    assert [changeproof.flagged(kept, m) for m in changeproof.METHODS] == [False, True, False]


def place(document: str) -> dict[str, object]:
    return {"role": "support", "document_id": document, "revision": 1, "uri": document, "text": "Keys expire."}


def server(new: dict[str, str], places: list[str], gone: tuple[str, ...] = ()):
    sentences = [
        {"sentence_index": 0, "sentence": "Keys expire.", "state": "live", "places": [place(d) for d in places]},
        {"sentence_index": 1, "sentence": "No source.", "state": "unknown", "places": []},
    ]

    def get(path: str, revision: int | None = None):
        if path.endswith("/lineage"):
            return {"sentences": sentences}
        if path == "/v1/collections/c/documents":
            return [{"id": d} for d in new if d not in gone]
        document = path.rsplit("/", 1)[1]
        return {"document": {"collection_id": "c"}, "text": OLD if revision == 1 else new[document]}

    return get


def test_only_sentences_of_changed_documents_are_collected() -> None:
    assert [i["id"] for i in changeproof.collect(server({"d": NEW}, ["d"]), ["a"])] == ["a:0"]
    assert changeproof.collect(server({"d": OLD}, ["d"]), ["a"]) == []
    assert changeproof.collect(server({"d": OLD.replace(" ", "\n")}, ["d"]), ["a"]) == []


def test_every_supporting_document_of_a_sentence_is_read() -> None:
    [found] = changeproof.collect(server({"d": OLD, "e": NEW}, ["d", "d", "e"]), ["a"])
    assert [s["uri"] for s in found["sources"]] == ["d", "e"]
    assert [len(s["passages"]) for s in found["sources"]] == [2, 1]
    assert changeproof.flagged(found, "page")
    assert not changeproof.flagged(found, "words")
    text, _, _ = changeproof.sheet([found])
    assert "new/1-1.txt" in text and "new/1-2.txt" in text


def test_a_document_that_is_deleted_or_moved_is_an_item_with_no_new_version(tmp_path: Path) -> None:
    items = changeproof.collect(server({"d": OLD}, ["d"], gone=("d",)), ["a"])
    assert [(i["sources"][0]["gone"], i["sources"][0]["new_document"]) for i in items] == [(True, "")]
    assert [changeproof.flagged(items[0], m) for m in ("page", "words")] == [True, True]
    sample, population = changeproof.draw(items)
    changeproof.save(tmp_path / "run", sample, population)
    assert "gone from its old path" in (tmp_path / "run" / "sheet.md").read_text(encoding="utf-8")
    assert list((tmp_path / "run" / "new").iterdir()) == []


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
    assert (folder / "new" / "1-1.txt").read_text(encoding="utf-8") == NEW
    labels = (folder / "labels.csv").read_text(encoding="utf-8").replace(",\n", ",yes\n")
    (folder / "labels.csv").write_text(labels, encoding="utf-8")
    with pytest.raises(FileExistsError):
        changeproof.save(folder, sample, population)
    args = cli.build_parser().parse_args(["change-proof", "--dir", str(folder)])
    assert args.func is changeproof.cmd_result
    assert changeproof.result(folder)["shown"] == 1

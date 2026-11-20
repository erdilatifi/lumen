from typing import Any

import pytest

from lumen_lab import revbench
from lumen_lab.anchor import capture, reanchor

PAIR = "rust-book/a786ec4a2b60..44b246efd404"
OLD = "# A\n\nKeep this sentence here.\n\nThis one moves away.\n\nThis one is deleted now.\n"
NEW = "# A\n\nKeep this sentence here.\n\nNew text first.\n\nThis one moves away.\n"


def span(n: int, text: str, stratum: str, truth: dict[str, Any] | None) -> dict[str, Any]:
    start = OLD.index(text)
    return {
        "id": f"{PAIR}#{n}",
        "pair": PAIR,
        "source": "rust-book",
        "path": "src/a.md",
        "new_path": "src/a.md",
        "kind": "sentence",
        "start": start,
        "end": start + len(text),
        "text": text,
        "stratum": stratum,
        "truth": truth,
    }


def landing(kind: str, start: int = 0, end: int = 0) -> dict[str, Any]:
    return {"kind": kind, "start": start, "end": end}


def remap_row(s: dict[str, Any], diff: dict[str, Any]) -> dict[str, Any]:
    found = reanchor(NEW, capture(OLD, s["start"], s["end"]))
    return {
        "id": f"{PAIR}:src/a.md",
        "start": s["start"],
        "end": s["end"],
        "anchor": landing(found.kind, found.start, found.end),
        "diff": diff,
        "both": diff,
    }


@pytest.fixture
def corpus() -> tuple[list[dict[str, Any]], dict[str, Any], list[dict[str, Any]]]:
    kept = NEW.index("Keep")
    moved = NEW.index("This one moves")
    spans = [
        span(0, "Keep this sentence here.", "T1", {"class": "exact", "span": [kept, kept + 24]}),
        span(1, "This one moves away.", "T1", {"class": "moved", "span": [moved, moved + 20]}),
        span(2, "This one is deleted now.", "T3", None),
    ]
    documents = {f"{PAIR}:src/a.md": {"id": f"{PAIR}:src/a.md", "old": OLD, "new": NEW}}
    diffs = [
        {"kind": "exact", "start": kept, "end": kept + 24},
        {"kind": "moved", "start": moved, "end": moved + 20},
        {"kind": "changed", "start": moved, "end": moved + 5},
    ]
    rows = [remap_row(s, d) for s, d in zip(spans, diffs, strict=True)]
    return revbench.run_methods(spans, list(documents.values()), rows), documents, spans


def test_jaccard_on_code_point_ranges() -> None:
    assert revbench.jaccard([0, 10], [5, 15]) == pytest.approx(5 / 15)
    assert revbench.jaccard([3, 3], [3, 3]) == 1.0
    assert revbench.jaccard([0, 2], [4, 6]) == 0.0


def test_exact_baseline_takes_the_first_occurrence() -> None:
    assert revbench.exact_baseline("ab ab", "ab", 3) == {"category": "moved", "landing": [0, 2]}
    assert revbench.exact_baseline("ab ab", "ab", 0)["category"] == "exact"
    assert revbench.exact_baseline("cd", "ab", 0) == {"category": "stale", "landing": None}


def test_dmp_maps_moved_and_marks_mostly_deleted_spans_stale() -> None:
    old, new = "alpha beta gamma", "zz alpha beta gamma"
    diffs = revbench.dmp_diff(old, new)
    assert not diffs.timed_out
    assert revbench.dmp_baseline(diffs.diffs, new, "beta", 6, 10) == {"category": "moved", "landing": [9, 13]}
    gone = revbench.dmp_diff(old, "alpha gamma").diffs
    assert revbench.dmp_baseline(gone, "alpha gamma", "beta", 6, 10)["category"] == "stale"
    edited = revbench.dmp_diff(old, "alpha bexa gamma").diffs
    assert revbench.dmp_baseline(edited, "alpha bexa gamma", "beta", 6, 10) == {
        "category": "changed",
        "landing": [6, 10],
    }


def test_anchor_exact_among_repeats_is_reported_as_context() -> None:
    row = {"anchor": landing("exact", 4, 6), "diff": landing("stale"), "both": landing("stale")}
    outputs = revbench.lumen_outputs(row, "ab ab ab", "ab")
    assert outputs["anchor"] == {"category": "context", "landing": [4, 6]}
    assert outputs["diff"] == {"category": "stale", "landing": None}


def test_run_methods_scores_every_method(corpus: Any) -> None:
    items, _, _ = corpus
    assert [sorted(i["outputs"]) for i in items] == [sorted(revbench.METHODS)] * 3
    constructed = [i for i in items if i["stratum"] in revbench.CONSTRUCTED]
    for method in revbench.METHODS:
        assert revbench.measures(constructed, method)["false_anchor"] == (0, 2)
    assert revbench.exact_share(constructed, "both") == (2, 2)


def test_judge_counts_landings_on_deleted_evidence_as_false_anchors() -> None:
    item = {"truth": {"class": "deleted", "accepted": [], "quoted": None}}
    assert revbench.judge(item, {"landing": [0, 4]}) == revbench.Verdict(True, [0, 4], False)
    assert revbench.judge(item, {"landing": None}).correct
    kept = {"truth": {"class": "edited", "accepted": [[2, 8]], "quoted": [20, 30]}}
    assert revbench.judge(kept, {"landing": [2, 8]}).correct
    assert revbench.judge(kept, {"landing": [21, 30]}).correct
    assert not revbench.judge(kept, {"landing": [40, 50]}).correct
    assert not revbench.judge(kept, {"landing": None}).correct


def test_sheet_hides_methods_and_labels_round_trip(corpus: Any) -> None:
    items, documents, spans = corpus
    by_id = {s["id"]: s for s in spans}
    text, template, key = revbench.sheet(revbench.human_sample(items), by_id, documents)
    assert not any(name in text for name in ("`both`", "`anchor`", "`diff`", "dmp", "diff-match"))
    assert "https://github.com/rust-lang/book/blob/44b246efd4044f6f3d6340745c40aaa93160e9b7/src/a.md" in text
    assert template.splitlines()[0] == "item,class,accept,quote,note"
    t3 = next(label for label, entry in key.items() if entry["stratum"] == "T3")
    letter = next(iter(key[t3]["candidates"]))
    rows = [f"{label},exact,,Keep this sentence here.," for label in key if label != t3]
    labels = revbench.read_labels("\n".join(["item,class,accept,quote,note", *rows, f"{t3},deleted,,,"]), key)
    scored = revbench.apply_labels(items, key, labels, documents)
    deleted = next(i for i in scored if i["stratum"] == "T3")
    assert deleted["truth"] == {"class": "deleted", "accepted": [], "quoted": None}
    assert revbench.false_anchor(deleted, "both")
    assert revbench.t1_check(items, key, labels, documents) == (1, 2)
    with pytest.raises(ValueError, match="not on the sheet"):
        revbench.read_labels(f"item,class,accept,quote,note\n{t3},moved,{letter}ZZ,,", {t3: key[t3]})
    with pytest.raises(ValueError, match="class must be"):
        revbench.read_labels("item,class,accept,quote,note\n", key)


def test_quotes_must_be_found_in_the_new_text() -> None:
    entry = {"id": "x", "candidates": {}}
    with pytest.raises(ValueError, match="not in the N\\+1 text"):
        revbench.human_truth(entry, {"class": "edited", "accept": "", "quote": "absent"}, "present")
    assert revbench.human_truth(entry, {"class": "edited", "accept": "", "quote": " sent "}, "present")["quoted"] == [
        3,
        7,
    ]


def test_second_reviewer_takes_a_seeded_fifth() -> None:
    labels = [f"R{n:03d}" for n in range(1, 51)]
    picked = revbench.second_reviewer(labels)
    assert len(picked) == 10 and set(picked) <= set(labels)
    assert picked == revbench.second_reviewer(labels)


def test_population_weights_strata_and_bootstraps() -> None:
    wrong = {"truth": {"class": "deleted"}, "outputs": {"both": {"landing": [0, 1]}}}
    right = {"truth": {"class": "deleted"}, "outputs": {"both": {"landing": None}}}
    point, low, high = revbench.population({"T0": [right] * 10, "T3": [wrong, right]}, {"T0": 90, "T3": 10}, "both")
    assert point == pytest.approx(0.05)
    assert 0.0 <= low <= point <= high <= 0.1


def test_report_covers_constructed_strata_and_lists_failures(corpus: Any) -> None:
    items, documents, spans = corpus
    manifest = {
        "pairs": [
            {
                "pair": PAIR,
                "files_old": 1,
                "files_identical": 0,
                "renames": 0,
                "files_without_successor": 0,
                "strata": {"T1": 2, "T3": 1},
            }
        ]
    }
    lines, summary = revbench.report(items, {s["id"]: s for s in spans}, documents, manifest, human=False)
    text = "\n".join(lines)
    assert "## Population false-anchor rate" not in text
    assert "0.0% [0.0, 65.8] (0/2)" in text
    assert text.endswith("## Failure examples\n\nEvery false anchor of `both` on constructed strata.\n\nNone.\n")
    assert summary["methods"]["both"]["T1"]["false_anchor"] == (0, 2)
    doc = revbench.document(lines, {"Commit": "abc"}, human=False)
    assert doc.startswith("# Re-anchoring on real revisions") and "- Commit: abc" in doc

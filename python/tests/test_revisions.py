from lumen_lab import revisions
from lumen_lab.revisions import Source, Unit

DOC = """# Title

The borrow checker enforces the rules at compile time. It rejects code that would dangle!

```rust
fn main() {

    let x = 5;
}
```

Short.
"""


def test_blocks_split_on_blank_lines_and_fences_stay_code() -> None:
    blocks = [(DOC[s:e], code) for s, e, code in revisions.block_ranges(DOC)]
    assert blocks[0] == ("# Title", False)
    assert blocks[1][0].startswith("The borrow checker") and not blocks[1][1]
    assert blocks[2] == ("```rust\nfn main() {", True)
    assert blocks[3] == ("    let x = 5;\n}\n```", True)
    assert blocks[4] == ("Short.", False)


def test_sentences_split_after_terminal_punctuation() -> None:
    start, end, _ = list(revisions.block_ranges(DOC))[1]
    found = [DOC[s:e] for s, e in revisions.sentence_ranges(DOC, start, end)]
    assert found == ["The borrow checker enforces the rules at compile time.", "It rejects code that would dangle!"]


def test_units_respect_sizes_and_skip_sentences_in_code() -> None:
    found = revisions.units("a.md", DOC)
    kinds = [(u.kind, DOC[u.start : u.end]) for u in found]
    assert ("block", "# Title") not in kinds
    assert ("sentence", "It rejects code that would dangle!") in kinds
    assert all(not text.startswith("    let") for kind, text in kinds if kind == "sentence")
    assert all(revisions.BLOCK[0] <= u.end - u.start <= revisions.BLOCK[1] for u in found if u.kind == "block")


def test_sampling_is_seeded_and_capped() -> None:
    pool = [Unit("a.md", "block", i, i + 50) for i in range(10)] + [Unit("b.md", "sentence", 0, 40)]
    first = revisions.sample(pool, "p", "block", k=4)
    assert first == revisions.sample(list(reversed(pool)), "p", "block", k=4)
    assert len(first) == 4 and all(u.kind == "block" for u in first)
    assert first != revisions.sample(pool, "q", "block", k=4)
    assert revisions.sample(pool, "p", "sentence", k=4) == [Unit("b.md", "sentence", 0, 40)]


def test_renamed_files_match_by_line_overlap() -> None:
    old = {"a.md": "one\ntwo\nthree\nfour", "gone.md": "nothing alike"}
    new = {"b.md": "one\ntwo\nthree\nfive", "c.md": "other\ntext"}
    assert revisions.match_files(old, new) == {"a.md": "b.md", "gone.md": None}


def test_strata_and_constructed_truth() -> None:
    text = "unique sentence"
    old = f"x {text} y"
    assert revisions.stratum(old, None, text) == ("T4", None)
    assert revisions.stratum(old, old, text) == ("T0", None)
    assert revisions.stratum(old, "nothing", text) == ("T3", None)
    assert revisions.stratum(old, f"new {text} y", text) == ("T1", [4, 19])
    assert revisions.stratum(old, f"{text} {text}", text) == ("T2", None)
    assert revisions.truth("T0", 2, 17, None) == {"class": "exact", "span": [2, 17]}
    assert revisions.truth("T1", 2, 17, [4, 19]) == {"class": "moved", "span": [4, 19]}
    assert revisions.truth("T1", 2, 17, [2, 17])["class"] == "exact"
    assert revisions.truth("T3", 2, 17, None) is None


def test_pair_rows_link_spans_to_documents() -> None:
    source = Source("demo", None, ("aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb"), ("*.md",))
    para = "Ownership moves values between bindings when assigned. Borrowing lends them without moving."
    old = {"a.md": f"# A\n\n{para}\n", "gone.md": "# Z\n\nA paragraph that will vanish entirely from the next one.\n"}
    new = {"a.md": f"# A\n\nIntro line added before.\n\n{para}\n"}
    summary, spans, documents = revisions.pair_rows(source, 0, old, new)
    assert summary["pair"] == "demo/aaaaaaaaaaaa..bbbbbbbbbbbb"
    assert summary["files_without_successor"] == 1
    assert {s["stratum"] for s in spans if s["path"] == "gone.md"} == {"T4"}
    moved = [s for s in spans if s["path"] == "a.md"]
    assert moved and all(s["stratum"] == "T1" and s["truth"]["class"] == "moved" for s in moved)
    assert [d["id"] for d in documents] == ["demo/aaaaaaaaaaaa..bbbbbbbbbbbb:a.md"]
    assert sorted(map(tuple, documents[0]["spans"])) == sorted((s["start"], s["end"]) for s in moved)
    for s in spans:
        assert old[s["path"]][s["start"] : s["end"]] == s["text"]

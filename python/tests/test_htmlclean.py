from pathlib import Path

from lumen_lab import htmlclean

CHAPTER = """# Packages and Crates

A *crate* is the smallest amount of code that the [compiler][rustc] considers at a time.
It can hold `Vec<T>` values & more, see [the reference](https://example.com/ref).

1. Run `cargo new`.
2. Open *src/main.rs*.

```rust
fn main() { let v: Vec<u8> = Vec::new(); }
```

[rustc]: https://example.com/rustc
"""


def test_blocks_escape_code_keep_list_numbers_and_drop_link_targets() -> None:
    rendered = "\n".join(htmlclean.blocks(CHAPTER))
    assert "<h1>Packages and Crates</h1>" in rendered
    assert "<code>Vec&lt;T&gt;</code> values &amp; more" in rendered
    assert "<li>1. Run <code>cargo new</code>.</li>" in rendered
    assert "Vec&lt;u8&gt; = Vec::new();" in rendered
    assert "example.com/rustc" not in rendered.replace('href="https://example.com/rustc"', "")


def test_letters_skip_tags_decode_entities_and_map_back_to_offsets() -> None:
    text = "<p>a &lt;b&gt; c</p>"
    hay, where = htmlclean.letters(text, skip_markup=True)
    assert hay == "abc"
    assert [text[i] for i in (where[0], where[2])] == ["a", "c"]


def test_markdown_span_is_placed_in_raw_markup_and_in_cleaned_text(tmp_path: Path) -> None:
    fragment = "It can hold `Vec<T>` values & more, see [the reference](https://example.com/ref)."
    folders = htmlclean.write_site([("ch07", "Packages and Crates", CHAPTER)], tmp_path)
    raw = (folders["raw"] / "ch07.txt").read_text(encoding="utf-8")
    corpus = next(c for c in htmlclean.CORPORA if c.key == "raw")
    start, end = htmlclean.locate(htmlclean.needle(fragment, corpus), htmlclean.letters(raw, corpus.markup)) or (0, 0)
    assert raw[start:end].startswith("It can hold <code>Vec&lt;T&gt;</code>")
    assert raw[start:end].endswith("the reference")
    cleaned = "A crate is the smallest.\n\nIt can hold Vec<T> values & more, see the reference.\n"
    html_corpus = next(c for c in htmlclean.CORPORA if c.key == "html-main")
    docs = {"ch07": ("doc-1", htmlclean.letters(cleaned, html_corpus.markup))}
    [span] = htmlclean.place([("ch07", fragment)], html_corpus, docs)
    assert cleaned[span["start"] : span["end"]] == "It can hold Vec<T> values & more, see the reference"


def test_pages_with_and_without_main_carry_the_same_chrome(tmp_path: Path) -> None:
    folders = htmlclean.write_site([("a", "A", "# A\n\nalpha"), ("b", "B", "# B\n\nbeta")], tmp_path)
    with_main = (folders["html-main"] / "a.html").read_text(encoding="utf-8")
    without = (folders["html-body"] / "a.html").read_text(encoding="utf-8")
    assert "<main>" in with_main and "<main>" not in without and 'id="content"' in without
    assert with_main.count('class="chapter-item"') == without.count('class="chapter-item"') == 2
    assert (folders["markdown"] / "a.md").read_text(encoding="utf-8") == "# A\n\nalpha"


def test_judge_scores_the_first_chunk_that_overlaps_a_gold_span() -> None:
    gold = [{"document_id": "d", "start": 100, "end": 120}]
    hits = [{"chunk": {"document_id": "d", "start": s, "end": s + 50}} for s in (0, 200, 90)]
    row = htmlclean.judge(hits, gold)
    assert (row["recall@1"], row["recall@5"], row["rr"]) == (False, True, 1 / 3)
    assert htmlclean.judge([], [])["recall@10"] is False

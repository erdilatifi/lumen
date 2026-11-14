from lumen_lab.testset import Doc, candidates, locate, near_duplicate, split_of, template_cases

TEXT = (
    "# Ownership\n\nOwnership is a set of rules that govern how a Rust program manages memory. "
    "Each value in Rust has an owner and there can only be one owner at a time.\n\n"
    '```rust\nlet s = String::from("hello");\n```\n\n'
    "## Moves\n\nAssigning a heap value to another variable moves it and invalidates the original binding.\n"
)


def test_candidates_skip_code_and_headings() -> None:
    doc = Doc("d", "a.md", TEXT)
    found = [doc.text[s:e] for s, e in candidates(doc)]
    assert found[0].startswith("Ownership is a set of rules")
    assert not any("String::from" in f or f.startswith("#") for f in found)


def test_locate_exact_and_fuzzy() -> None:
    doc = Doc("d", "a.md", TEXT)
    exact = locate(doc, "Each value in Rust has an owner and there can only be one owner at a time.", 0)
    assert exact is not None and doc.text[exact[0] : exact[1]].startswith("Each value")
    fuzzy = locate(doc, "Assigning a heap value to another variable moves it and invalidates the original", 0)
    assert fuzzy is not None and doc.text[fuzzy[0] : fuzzy[1]].startswith("Assigning")


def test_template_cases_have_valid_spans_and_unanswerables() -> None:
    doc = Doc("d", "a.md", TEXT)
    alien = Doc("x", "b.md", "# Tokio\n\nThe runtime schedules asynchronous tasks across worker threads in a pool.\n")
    cases = template_cases([doc], [alien], per_corpus=4)
    answerable = [c for c in cases if c.kind == "factual"]
    assert answerable
    for c in answerable:
        g = c.gold_spans[0]
        assert doc.text[g["start"] : g["end"]] == c.answer
    assert any(c.kind == "unanswerable" and not c.gold_spans for c in cases)


def test_split_is_stable_and_duplicates_detected() -> None:
    assert split_of("src/ch01.md") == split_of("src/ch01.md")
    assert near_duplicate("What is ownership in Rust programs?", ["What is ownership in Rust programs today?"])
    assert not near_duplicate("How do lifetimes work?", ["What is a trait object?"])

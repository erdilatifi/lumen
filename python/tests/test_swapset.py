import json
import random
from pathlib import Path

from lumen_lab import swapset

DOC = """# Title

The cache holds 512 KB of data and was added in 2019 by the Tokio team.
Rust 1.75 shipped `spawn_local` with 4 worker threads for every runtime instance.
The release on March 5, 2020 moved 1,000 users to the new scheduler quickly.
Version 2.0 kept the 30 ms timeout, which Alice measured against the Bob baseline.

```rust
let x = 5;
```

Unrelated prose sits here, with ten words or more in it, for the trim rule.
"""


def corpus(root: Path) -> Path:
    for name in ("alpha", "beta"):
        for i in range(3):
            path = root / name / f"doc{i}.md"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(DOC.replace("Alice", f"Alice{i}").replace("2019", str(2010 + i)), encoding="utf-8")
    return root


def test_prose_blocks_skip_fences_and_headings() -> None:
    blocks = [b for _, b in swapset.prose_blocks(DOC)]
    assert not any("let x" in b or "# Title" in b for b in blocks)


def test_sentence_offsets_point_into_the_text() -> None:
    for s in swapset.sentences_of(DOC, "alpha", "doc.md"):
        assert DOC[s.premise_start : s.premise_start + len(s.premise)] == s.premise
        assert " ".join(DOC[s.start :].split())[: len(s.text)] == s.text


def test_build_is_deterministic(tmp_path: Path) -> None:
    root = corpus(tmp_path)
    first = swapset.build(root, 1, ("alpha", "beta"))
    second = swapset.build(root, 1, ("alpha", "beta"))
    assert first == second
    assert first


def test_swaps_change_the_claim_and_new_values_are_absent(tmp_path: Path) -> None:
    rows = swapset.build(corpus(tmp_path), 3, ("alpha", "beta"))
    for r in rows:
        assert r["label"] in {"supported", "unsupported"}
        if r["label"] == "unsupported":
            sentence = next(s for s in r["premise"]["text"].split("\n") if s)
            assert r["claim"] not in r["premise"]["text"], sentence


def test_one_item_per_sentence_and_split_by_document(tmp_path: Path) -> None:
    rows = swapset.build(corpus(tmp_path), 5, ("alpha", "beta"))
    keys = [(r["premise"]["document_id"], r["start"]) for r in rows]
    assert len(set(keys)) == len(keys)
    by_doc: dict[str, set[str]] = {}
    for r in rows:
        by_doc.setdefault(r["premise"]["document_id"], set()).add(r["split"])
    assert all(len(v) == 1 for v in by_doc.values())


def test_format_controls_keep_the_value() -> None:
    s = swapset.Sentence("c", "d", "x", "It moved 1,000 users on March 5, 2020 to Rust 1.75 today.", 0, "", 0)
    rng = random.Random(0)
    assert "1000 users" in str(swapset.format_number(s, rng, {}))
    assert "2020-03-05" in str(swapset.format_date(s, rng, {}))
    assert "1.75.0" in str(swapset.format_version(s, rng, {}))


def test_unit_swap_changes_unit_within_dimension() -> None:
    s = swapset.Sentence("c", "d", "x", "The cache holds 512 KB of data for every worker here.", 0, "holds 512 KB", 0)
    claim = swapset.unit(s, random.Random(0), {})
    assert claim is not None and "512 KB" not in claim and claim.startswith("The cache holds 512 ")


def test_label_numbers_and_number_fragments_are_not_values() -> None:
    text = "Listing 20-18 shows it, see Annex #15, and the pool keeps 4 workers alive."
    assert [m.group(0) for m in swapset.plain_numbers(text)] == ["4"]


def test_pool_is_dev_only_supported_and_disjoint_from_the_set(tmp_path: Path) -> None:
    root = corpus(tmp_path)
    rows = swapset.build(root, 5, ("alpha", "beta"))[:5]
    pool = swapset.build_pool(root, rows, 5, ("alpha", "beta"))
    taken = {(r["premise"]["document_id"], r["start"]) for r in rows}
    assert pool
    assert all(r["split"] == "dev" and r["label"] == "supported" for r in pool)
    assert not taken & {(r["premise"]["document_id"], r["start"]) for r in pool}
    assert pool == swapset.build_pool(root, rows, 5, ("alpha", "beta"))


def test_generate_reports_hashes(tmp_path: Path) -> None:
    out = tmp_path / "out.jsonl"
    report = swapset.generate(corpus(tmp_path / "c"), out, 2, ("alpha", "beta"))
    assert report["items"] == len(out.read_text(encoding="utf-8").splitlines())
    assert len(report["sha256"]) == 64
    assert json.loads(out.read_text(encoding="utf-8").splitlines()[0])["id"] == "v2-0000"


def test_unit_swap_skips_zero_quantities() -> None:
    text = "A write of more than 0 bytes overlaps with any of the relevant bytes here."
    s = swapset.Sentence("c", "d", "x", text, 0, "", 0)
    assert swapset.unit(s, random.Random(0), {}) is None

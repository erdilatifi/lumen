from lumen_lab.corpora import load_corpora, matches


def test_globs_select_markdown_sources() -> None:
    assert matches("src/ch04-01-what-is-ownership.md", ["src/**/*.md"], ["src/SUMMARY.md"])
    assert not matches("src/SUMMARY.md", ["src/**/*.md"], ["src/SUMMARY.md"])
    assert not matches("listings/ch01/main.rs", ["src/**/*.md"], [])


def test_corpora_are_pinned_to_full_commits() -> None:
    corpora = load_corpora()
    assert {c.name for c in corpora} >= {"rust-book", "rust-reference", "rmcp"}
    assert all(len(c.commit) == 40 for c in corpora)

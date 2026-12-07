import json
import xml.dom.minidom
from pathlib import Path

from lumen_lab import aggrefact


def record(label: int, lumen: int, other: int, doc_chars: int = 500) -> dict[str, object]:
    def system(pred: int, ms: float) -> dict[str, object]:
        return {
            "pred": pred,
            "score": float(pred),
            "ms": ms,
            "error": None,
            "verdicts": ["supported" if pred else "unsupported"],
        }

    return {
        "i": 0,
        "label": label,
        "doc_chars": doc_chars,
        "systems": {"lumen": system(lumen, 100.0), "hhem": system(other, 40.0)},
    }


def numbered(records: list[dict[str, object]]) -> list[dict[str, object]]:
    return [{**r, "i": index} for index, r in enumerate(records)]


def shard(subset: str, records: list[dict[str, object]]) -> dict[str, object]:
    meta = {"name": "x", "license": "mit", "revision": "r"}
    return {
        "format": aggrefact.SHARD_FORMAT,
        "dataset": {"repo": "d", "revision": "r"},
        "split": "test",
        "seed": 0,
        "subset": subset,
        "n_test": len(records),
        "run": {"id": "1", "commit": "c" * 40, "hardware": "h", "max_per_subset": 0},
        "systems": {"lumen": meta, "hhem": meta},
        "records": records,
    }


def test_balanced_accuracy_weights_both_classes() -> None:
    assert aggrefact.balanced_accuracy([1, 1, 1, 0], [1, 1, 1, 1]) == 0.5
    assert aggrefact.balanced_accuracy([1, 0], [1, 0]) == 1.0
    assert aggrefact.balanced_accuracy([1, 1], [1, 0]) is None


def test_auroc_counts_ties_as_half() -> None:
    assert aggrefact.auroc([1, 0, 1, 0], [0.9, 0.1, 0.8, 0.2]) == 1.0
    assert aggrefact.auroc([1, 0], [0.5, 0.5]) == 0.5


def test_summary_and_reports(tmp_path: Path) -> None:
    records = numbered([record(1, 1, 1), record(1, 1, 0), record(0, 0, 0), record(0, 1, 0)] * 10)
    shards = tmp_path / "shards"
    shards.mkdir()
    (shards / "a.json").write_text(json.dumps(shard("Alpha", records)), encoding="utf-8")
    beta = shard("Beta", numbered([*records[:8], record(1, 1, 1, 20_000)]))
    (shards / "b.json").write_text(json.dumps(beta), encoding="utf-8")
    summary = aggrefact.write_report(shards, tmp_path / "report" / "out", tmp_path / "charts")
    alpha = summary["subsets"]["Alpha"]["systems"]
    assert alpha["lumen"]["bacc"] == 0.75
    assert alpha["hhem"]["bacc"] == 0.75
    assert summary["subsets"]["Alpha"]["systems"]["hhem"]["reference_gap"] is not None
    assert [b["bucket"] for b in summary["length_buckets"]] == ["under 1k chars", "over 16k"]
    markdown = (tmp_path / "report" / "out.md").read_text(encoding="utf-8")
    assert "| Alpha | 40 of 40 |" in markdown
    for name in ("aggrefact-bacc.svg", "aggrefact-latency.svg"):
        xml.dom.minidom.parse(str(tmp_path / "charts" / name))


def test_one_checker_parts_merge_on_shared_claims() -> None:
    records = numbered([record(1, 1, 1), record(0, 0, 0), record(1, 1, 0)])

    def part(system: str, rows: list[dict[str, object]]) -> dict[str, object]:
        out = shard("Alpha", records)
        out["systems"] = {system: {}}
        out["records"] = [{**r, "systems": {system: r["systems"][system]}} for r in rows]  # type: ignore[index]
        return out

    (merged,) = aggrefact.merge_shards([part("lumen", records), part("hhem", records[:2])])
    assert [r["i"] for r in merged["records"]] == [0, 1]
    assert set(merged["records"][0]["systems"]) == {"lumen", "hhem"}
    assert merged["dropped"] == 1

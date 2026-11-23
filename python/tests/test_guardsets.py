import json
from pathlib import Path

from lumen_lab import guardsets


def item(i: int, agent: str, group: str, claim: str, expect: str = "fire", kind: str = "number") -> dict[str, str]:
    return {
        "id": f"numbers-{agent}-{i:03d}",
        "group": group,
        "kind": kind,
        "set": "main",
        "claim": claim,
        "evidence": f"Evidence {i}.",
        "expect": expect,
        "note": "n",
    }


def write(raw: Path, agent: str, rows: list[object]) -> None:
    raw.mkdir(parents=True, exist_ok=True)
    text = "".join((r if isinstance(r, str) else json.dumps(r)) + "\n" for r in rows)
    (raw / f"numbers-{agent}.jsonl").write_text(text, encoding="utf-8")


def test_reduced_masks_values_and_stop_words() -> None:
    assert guardsets.reduced("The pool keeps 4 workers in `tokio`") == frozenset({"<v>", "pool", "keep", "worker"})


def test_near_copies_across_agents_share_a_cluster() -> None:
    rows = [
        {**item(1, "1", "a", "The cache holds 512 entries per shard today."), "agent": "1"},
        {**item(2, "2", "b", "The cache holds 256 entries per shard today."), "agent": "2"},
        {**item(3, "2", "c", "Rainfall in the valley doubled across the decade."), "agent": "2"},
        {**item(4, "1", "a", "Rainfall unrelated wording entirely different here."), "agent": "1"},
    ]
    roots = guardsets.clusters(rows)
    assert roots[0] == roots[1] == roots[3]
    assert roots[2] != roots[0]


def test_split_keeps_clusters_whole_and_reworded_apart() -> None:
    words = [f"word{chr(97 + i // 26)}{chr(97 + i % 26)}" for i in range(40)]
    rows = [{**item(i, "1", f"g{i // 2}", f"{words[i]} {i}"), "agent": "1"} for i in range(40)]
    rows.append({**item(99, "1", "r", "Reworded claim 7."), "set": "reworded", "agent": "1"})
    out = guardsets.split(rows)
    by_cluster: dict[str, set[str]] = {}
    for r in out:
        by_cluster.setdefault(r["cluster"], set()).add(r["split"])
    assert all(len(v) == 1 for v in by_cluster.values())
    assert {r["split"] for r in out} >= {"dev", "test", "reworded"}
    assert next(r for r in out if r["id"].endswith("099"))["split"] == "reworded"


def test_build_drops_bad_rows_and_is_deterministic(tmp_path: Path) -> None:
    raw = tmp_path / "raw"
    good = item(1, "1", "a", "The cache holds 512 entries.")
    write(raw, "1", [good, good, "not json", {**good, "id": "numbers-1-002", "kind": "date"}])
    out = tmp_path / "out"
    out.mkdir()
    first = guardsets.build(raw, out)
    second = guardsets.build(raw, out)
    assert first == second
    assert first["files"]["numbers"]["items"] == 1
    assert first["files"]["numbers"]["drops"] == {"duplicate": 1, "json": 1, "schema": 1}


def labelled(i: int, kind: str, expect: str, split: str) -> dict[str, str]:
    return {"id": f"{kind}-{i:03d}", "kind": kind, "expect": expect, "split": split}


def test_summary_ships_a_kind_only_when_both_lower_bounds_clear_the_target() -> None:
    rows = [labelled(i, "number", "fire", "test") for i in range(40)]
    rows += [labelled(i, "number", "hold", "test") for i in range(40, 80)]
    rows += [labelled(i, "unit", "fire", "test") for i in range(10)]
    rows += [labelled(i, "number", "fire", "reworded") for i in range(80, 85)]
    rows += [labelled(i, "date", "fire", "dev") for i in range(5)]
    fired: dict[str, str | None] = {r["id"]: None for r in rows}
    fired |= {f"number-{i:03d}": "number" for i in range(40)}
    fired |= {"number-040": "unit", "unit-000": "number"}
    body = guardsets.summary(rows, fired)
    number = body["kinds"]["number"]
    assert (number["fire"]["k"], number["hold"]["k"], number["hold"]["n"]) == (40, 39, 40)
    assert number["own_kind_fires"] == 40
    assert number["ships"]
    assert not body["kinds"]["unit"]["ships"]
    assert body["kinds"]["date"]["fire"]["n"] == 0
    assert body["reworded"]["number"]["held"]["k"] == 5
    assert body["reworded"]["number"]["label_type"] == "exploratory"
    assert {m["id"] for m in body["misses"]} == {"number-040"} | {f"unit-{i:03d}" for i in range(1, 10)}
    text = guardsets.markdown({"commit": "abc", "target_lower_bound": 0.8, **body})
    assert "| number | 40/40 [" in text
    assert "| unit | 1/10 [" in text


def test_check_reads_the_test_half_once(tmp_path: Path) -> None:
    (tmp_path / "guards-check.json").write_text("{}", encoding="utf-8")
    try:
        guardsets.check(tmp_path, tmp_path / "lumen", tmp_path, tmp_path)
    except guardsets.AlreadyRead:
        return
    raise AssertionError("a second read must be refused")

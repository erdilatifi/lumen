import argparse
import json
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from lumen_lab import bakeoff, cli, reference
from lumen_lab.bakeoff import Feature, Sentence


def record(i: int, group: int) -> dict[str, Any]:
    answer = "Rust is safe. It has 3 owners."
    spans = [{"start": 14, "end": 30}] if i % 2 else []
    return {
        "id": f"a{i}",
        "source_id": f"s{group}",
        "question": f"question {group}",
        "passages": [f"passage {group}"],
        "answer": answer,
        "spans": spans,
        "model": "m",
    }


def report(r: dict[str, Any], scores: tuple[float, float], verdict: str = "supported") -> dict[str, Any]:
    first, second = scores
    return {
        "id": r["id"],
        "sentences": [
            {"index": 0, "start": 0, "end": 13, "text": "Rust is safe.", "score": first, "verdict": "supported"},
            {
                "index": 1,
                "start": 14,
                "end": 30,
                "text": "It has 3 owners.",
                "score": second,
                "verdict": verdict,
                "reasons": ["number_mismatch"] if verdict == "contradicted" else [],
            },
        ],
    }


def records(n: int = 20) -> list[dict[str, Any]]:
    return [record(i, i // 2) for i in range(n)]


def test_the_sample_takes_whole_groups_in_hash_order_up_to_the_cap() -> None:
    data = records(30)
    chosen = bakeoff.sample(data, cap=7)
    assert chosen["answers"] == 6 and chosen["groups"] == 3
    grouped = reference.groups(data)
    order = sorted(grouped, key=lambda k: reference.digest("M34" + k))
    assert chosen["group_keys"] == order[:3]
    assert chosen["sha256"] == reference.digest("\n".join(chosen["ids"]))
    assert bakeoff.sample(data, cap=7) == chosen


def sentences(values: list[tuple[float, bool]]) -> list[Sentence]:
    return [
        Sentence(f"x{i}", 0, "t", bad, {"b": v}, {"b": v}, {"b": []}, {"b": False}) for i, (v, bad) in enumerate(values)
    ]


def test_aurc_is_zero_when_every_error_ranks_last_and_groups_ties() -> None:
    rows = sentences([(0.9, False), (0.8, False), (0.1, True)])
    assert bakeoff.aurc(rows, bakeoff.plain("b")) == 1 / 9
    tied = sentences([(0.5, False), (0.5, True)])
    assert bakeoff.aurc(tied, bakeoff.plain("b")) == 0.5
    assert bakeoff.auroc(rows, bakeoff.plain("b")) == 1.0


def test_the_table_aligns_backends_and_records_guard_fires() -> None:
    data = records()
    runs = {
        "b": [report(r, (0.9, 0.2)) for r in data],
        "c": [report(r, (0.8, 0.95), "contradicted" if i % 2 == 0 else "supported") for i, r in enumerate(data)],
    }
    clusters = bakeoff.table(data, runs)
    rows = [s for c in clusters for s in c]
    assert len(rows) == 40 and sum(s.unsupported for s in rows) == 10
    fired = [s for s in rows if s.fired["c"]]
    assert len(fired) == 10 and all(s.guarded["c"] == 0.0 for s in fired)
    f = bakeoff.fires(clusters, "c")
    assert f["false_fires"] == 10 and f["human_supported"] == 30 and not f["within_limit"]
    m = bakeoff.metrics(clusters, "c", "b")
    assert m["auroc"]["value"] is not None and "auroc_gain" in m
    assert len(bakeoff.fired_rows(clusters, "c")) == 10


def test_the_combiner_keeps_weights_non_negative() -> None:
    rng = np.random.default_rng(0)
    clusters = []
    for g in range(10):
        group = []
        for j in range(6):
            bad = bool(rng.random() < 0.3)
            s = float(rng.random() * 0.5 + (0.0 if bad else 0.5))
            lex = float(rng.random())
            group.append(Sentence(f"{g}-{j}", j, "t", bad, {"b": s, "l": lex}, {"b": s}, {"b": []}, {"b": False}))
        clusters.append(group)
    features = [Feature("s", 1.0, bakeoff.plain("b")), Feature("l", 1.0, bakeoff.plain("l"))]
    out = bakeoff.combiner(clusters, features, "b")
    assert all(w >= 0 for w in out["weights"].values())
    assert out["weights"]["s"] > 0
    assert len(out["folds"]) == bakeoff.FOLDS
    assert out["out_of_fold_auroc"]["value"] > 0.5


def test_power_reports_a_positive_minimum_detectable_gain() -> None:
    data = records()
    runs = {"b": [report(r, (0.9 - 0.01 * i, 0.3 + 0.02 * i)) for i, r in enumerate(data)]}
    body = bakeoff.power(bakeoff.table(data, runs), "b")
    assert body["mde_auroc"] > 0 and body["groups"] == 10


def test_the_report_cli_writes_every_output_and_keeps_the_incumbent(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    data = records()
    monkeypatch.setattr(reference, "baseline_input", lambda path: "sha")
    fit = tmp_path / "fit.jsonl"
    fit.write_bytes(reference.jsonl(data))
    sample = tmp_path / "sample.json"
    chosen = bakeoff.sample(data, cap=200)
    sample.write_text(json.dumps(chosen), encoding="utf-8")
    runs = {
        "x": [report(r, (0.9, 0.2 + 0.01 * i)) for i, r in enumerate(data)],
        "y": [report(r, (0.8, 0.3 + 0.01 * i)) for i, r in enumerate(data)],
        "lexical": [report(r, (0.7, 0.4)) for r in data],
    }
    specs, timings = [], []
    for label, rows in runs.items():
        (tmp_path / f"{label}.jsonl").write_bytes(reference.jsonl(rows))
        specs.append(f"{label}={tmp_path / f'{label}.jsonl'}")
        cost = {
            "p50_ms": 100.0 if label == "y" else 10.0,
            "p95_ms": 200.0,
            "sentences_per_s": 5.0,
            "peak_working_set_bytes": 2**30,
        }
        (tmp_path / f"{label}.timing.json").write_text(
            json.dumps({**cost, "disk_bytes": 0, "weights": "none"}), encoding="utf-8"
        )
        timings.append(f"{label}={tmp_path / f'{label}.timing.json'}")
    out = tmp_path / "out"
    args = argparse.Namespace(
        records=str(fit), sample=str(sample), reports=specs, timings=timings, base="x", eligible=["y"], out=str(out)
    )
    cli.cmd_bakeoff_report(args)
    body = json.loads((out / "report.json").read_text(encoding="utf-8"))
    assert set(body["backends"]) == {"x", "y", "lexical"}
    assert [f["backend"] for f in body["fires"]] == ["x", "y"]
    assert "replace" not in body["default"] and "x stays the default" in body["default"]["decision"]
    assert any("too slow" in c for c in body["default"]["checks"])
    assert set(json.loads((out / "combiner.json").read_text(encoding="utf-8"))["fits"]) == {"x"}
    assert "## Default-backend rule" in (out / "report.md").read_text(encoding="utf-8")
    assert (out / "fired.jsonl").exists()


def test_the_report_cli_refuses_records_that_were_not_logged(tmp_path: Path) -> None:
    fit = tmp_path / "fit.jsonl"
    fit.write_bytes(reference.jsonl(records()))
    args = argparse.Namespace(records=str(fit), sample=str(tmp_path / "sample.json"))
    with pytest.raises(SystemExit, match="refused"):
        cli.bakeoff_records(args)

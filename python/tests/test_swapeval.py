import argparse
import json
from pathlib import Path
from typing import Any

from lumen_lab import cli, swapeval


def item(i: int, construction: str, doc: str, rival: bool = False) -> dict[str, Any]:
    return {"id": f"x{i}", "construction": construction, "rival_in_premise": rival, "premise": {"document_id": doc}}


def items() -> list[dict[str, Any]]:
    out = []
    n = 0
    for doc in ("d1", "d2", "d3", "d4"):
        for c in (*swapeval.SWAPS, *swapeval.CONTROLS):
            out.append(item(n, c, doc))
            n += 1
        out.append(item(n, "date", doc, rival=True))
        n += 1
    return out


def test_status_contradicted_overrides_the_verdict() -> None:
    assert swapeval.verdict({"verdict": "supported", "status": "contradicted"}) == "contradicted"
    assert swapeval.verdict({"verdict": "partial", "status": "entailed"}) == "partial"


def test_a_raised_signal_only_turns_supported_or_partial_into_contradicted() -> None:
    base = {"a": "supported", "b": "partial", "c": "unsupported", "d": "supported"}
    out = swapeval.raised(base, {"a": True, "b": True, "c": True})
    assert out == {"a": "contradicted", "b": "contradicted", "c": "unsupported", "d": "supported"}


def test_a_system_that_catches_every_swap_and_passes_every_control_meets_t1() -> None:
    data = items()
    base = {i["id"]: "supported" for i in data}
    perfect = {i["id"]: "unsupported" if i["construction"] in swapeval.SWAPS else "supported" for i in data}
    r = swapeval.report("perfect", data, perfect, base)
    assert r.catch.mean == 1.0 and r.false_reject.mean == 0.0
    assert (r.wins, r.losses) == (4, 0)
    assert r.p == 1 / 16
    assert not r.met
    assert r.rise.held
    assert r.in_context.mean == 1.0


def test_rejecting_controls_breaks_the_no_rise_rule() -> None:
    data = items()
    base = {i["id"]: "supported" for i in data}
    everything = {i["id"]: "unsupported" for i in data}
    r = swapeval.report("reject-all", data, everything, base)
    assert r.false_reject.mean == 1.0
    assert not r.rise.held
    assert "reject-all" in swapeval.verdict_table([r], "legacy")
    assert "pooled catch" in swapeval.table([r], data)


def test_the_one_sided_sign_test_is_exact() -> None:
    assert swapeval.one_sided_sign(5, 0) == 1 / 32
    assert swapeval.one_sided_sign(0, 0) == 1.0
    assert abs(swapeval.one_sided_sign(3, 3) - 42 / 64) < 1e-12


def test_the_cli_reads_only_the_test_half_and_writes_the_kill_rule(tmp_path: Path) -> None:
    data = [{**i, "split": "test"} for i in items()] + [{**item(999, "date", "d9"), "split": "dev"}]
    rows = [{"id": i["id"], "verifier": v, "verdict": "supported"} for i in data for v in ("x", "x legacy")]
    claims, scores, signals, threshold = (tmp_path / n for n in ("c.jsonl", "s.jsonl", "r.jsonl", "t.json"))
    claims.write_text("\n".join(json.dumps(i) for i in data), encoding="utf-8")
    scores.write_text("\n".join(json.dumps(r) for r in rows), encoding="utf-8")
    signals.write_text(
        "\n".join(json.dumps({"id": i["id"], "residual": 0.9, "flag": False}) for i in data), encoding="utf-8"
    )
    threshold.write_text(json.dumps({"r_star": 0.5}), encoding="utf-8")
    out = tmp_path / "t1.md"
    cli.cmd_swap_t1(
        argparse.Namespace(
            claims=str(claims),
            scores=str(scores),
            verifier="x",
            residual=str(signals),
            threshold=str(threshold),
            out=str(out),
        )
    )
    text = out.read_text(encoding="utf-8")
    assert f"{len(data) - 1} items" in text
    assert "## Kill rule against (b)" in text
    assert "r* = 0.500000" in text

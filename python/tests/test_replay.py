from lumen_lab import replay


def test_pick_traces_prefers_answers_and_skips_eval_runs() -> None:
    summaries = [
        {"id": "r1", "kind": "retrieve", "origin": "eval"},
        {"id": "a1", "kind": "answer", "origin": "web"},
        {"id": "r2", "kind": "retrieve", "origin": "api"},
        {"id": "a2", "kind": "answer", "origin": "cli"},
        {"id": "r3", "kind": "retrieve", "origin": "api"},
    ]
    picked = replay.pick_traces(summaries, answers=1, retrievals=5)
    assert [t["id"] for t in picked] == ["a1", "r2", "r3"]

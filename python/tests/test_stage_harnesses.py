import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "aggrefact"))

import calibrate_tier
import cascade_band
import chunk_evidence
import judge_tier
import keep
import premises
import ragtruth_risk
import run
import sentence_rules
import ship

from lumen_lab import reference

DOC = (
    "The harbour opened in 1901. Fishing boats left daily.\n\n"
    "Mr. Lund managed the harbour for nine years. It rained often. "
    "A ferry service to Norway began later."
)


class Scores:
    def __init__(self, held: str) -> None:
        self.held, self.seen = held, []

    def __call__(self, claim: str, found: list[str]) -> list[float]:
        self.seen.append(list(found))
        return [0.99 if self.held in p else 0.1 for p in found]


def shard(tmp_path: Path, subsets: dict[str, list[dict[str, Any]]], split: str = "dev") -> Path:
    out = tmp_path / "shards"
    out.mkdir(exist_ok=True)
    for name, records in subsets.items():
        body = {
            "format": run.SHARD_FORMAT,
            "split": split,
            "subset": name,
            "run": {"id": "1", "commit": "c"},
            "records": records,
        }
        (out / f"{name}.json").write_text(json.dumps(body), encoding="utf-8")
    return out


def record(i: int, label: int, systems: dict[str, Any]) -> dict[str, Any]:
    return {"i": i, "label": label, "claim_chars": 5, "claim_words": 1, "claim_named": False, "systems": systems}


def sentences(*scores: float) -> dict[str, Any]:
    return {
        "pred": int(all(s >= 0.55 for s in scores)),
        "score": min(scores),
        "ms": 100.0,
        "error": None,
        "sentences": [premises.sentence_record(s) for s in scores],
    }


def risk_report(tmp_path: Path, risk: float, margin: float, name: str = "risk.json") -> Path:
    path = tmp_path / name
    run_ = {"verifier": {"backend": "m", "uncertain_margin": margin}, "verdict_point": {"risk": risk}}
    path.write_text(json.dumps({"split": "fit", "runs": {"nli": run_}}), encoding="utf-8")
    return path


def floors_file(tmp_path: Path, wrong: int = 0, extra: dict[str, Any] | None = None) -> Path:
    def rows(total: int) -> list[dict[str, Any]]:
        out = []
        for i in range(total):
            label = "unsupported" if i < wrong else "supported"
            entry = {**sentences(0.99), **(extra or {})}
            out.append({"id": f"r{i}", "label": label, "claim_words": 3, "claim_named": False, "entry": entry})
        return out

    path = tmp_path / "floors.json"
    path.write_text(json.dumps({"swaps": rows(106), "human": rows(100)}), encoding="utf-8")
    return path


def test_floors_need_every_figure(tmp_path: Path) -> None:
    risk = risk_report(tmp_path, 0.04, 0.05)
    held = keep.floors(floors_file(tmp_path, wrong=5), lambda e: e["pred"], risk)
    assert (held["swaps"], held["human"], held["passes"]) == (101, 95, True)
    assert not keep.floors(floors_file(tmp_path, wrong=6), lambda e: e["pred"], risk)["swaps_passes"]
    assert keep.floors(floors_file(tmp_path), lambda e: e["pred"], None)["passes"] is False
    with pytest.raises(SystemExit):
        keep.risk(risk, margin=0.35)


def test_interval_of_a_uniform_gain_excludes_zero() -> None:
    labels = np.array([1, 0] * 50)
    groups = np.array(["a"] * 100)
    worse = labels.copy()
    worse[:20] = 1 - worse[:20]
    found = keep.gain(labels, groups, labels, worse)
    assert found["passes"] and found["ci95"][0] > 0
    assert not keep.gain(labels, groups, worse, labels)["passes"]


def test_closest_three_reads_only_the_closest() -> None:
    score = Scores("ferry")
    selector = premises.Selector("closest3", score, 0.05)
    selector.best(DOC, "Mr. Lund managed the harbour.")
    assert len(score.seen) == 1 and len(score.seen[0]) == 3


def test_gated_reads_the_whole_document_only_without_a_decisive_premise() -> None:
    claim = "The harbour was painted turquoise by volunteers."
    decided = Scores("harbour")
    premises.Selector("closest3-gated", decided, 0.05).best(DOC, claim)
    assert len(decided.seen) == 1
    undecided = Scores("zzz")
    premises.Selector("closest3-gated", undecided, 0.05).best(DOC, claim)
    assert len(undecided.seen) > 2


def test_chunks_cut_on_sentences_and_keep_the_best() -> None:
    parts = ["one two three", "four five six", "seven eight nine"]
    assert premises.token_chunks(parts, lambda t: len(t.split()), 6) == [
        "one two three four five six",
        "seven eight nine",
    ]
    score = Scores("ferry")
    selector = premises.Selector("chunks400", score, 0.05, count=lambda t: len(t.split()))
    assert selector.best(DOC, "A ferry began.") == 0.99


def test_embedder_ranks_the_premises() -> None:
    def embed(texts: list[str]) -> np.ndarray:
        return np.array([[1.0, 0.0] if "rained" in t or t.startswith("Represent") else [0.0, 1.0] for t in texts])

    score = Scores("rained")
    premises.Selector("embed3", score, 0.05, embed=embed).best(DOC, "Weather.")
    assert score.seen[0][0] == "It rained often."
    with pytest.raises(ValueError):
        premises.Selector("embed3", score, 0.05)


def test_entry_takes_the_weakest_sentence_and_records_margin_reasons() -> None:
    selector = premises.Selector("closest3", Scores("nine years"), 0.05)
    found = premises.entry(selector, DOC, "Lund managed nine years. A ferry to Norway began.")
    assert found["pred"] == 0 and found["score"] == 0.1
    assert premises.sentence_record(0.7)["reasons"] == ["low_margin"]
    assert premises.sentence_record(0.96)["verdict"] == "supported"


def premise_shards(tmp_path: Path, flip: str) -> Path:
    subsets = {}
    for name in ("A", "B"):
        records = []
        for i in range(100):
            label = i % 2
            right = sentences(0.99 if label else 0.1)
            wrong = sentences(0.1 if label else 0.99)
            systems = {"closest3": wrong if i % 4 < 2 else right, flip: right}
            records.append(record(i, label, systems))
        subsets[name] = records
    return shard(tmp_path, subsets)


def test_b5_keeps_a_variant_only_when_every_part_holds(tmp_path: Path) -> None:
    shards = premise_shards(tmp_path, "chunks400")
    floors = tmp_path / "f"
    floors.mkdir()
    floors_file(tmp_path).replace(floors / "floors-chunks400.json")
    risk = risk_report(tmp_path, 0.03, 0.35)
    args = ["judge", "--shards", str(shards), "--variants", "chunks400", "--tier", "accurate", "--margin", "0.05"]
    out = tmp_path / "b5"
    sys.argv = ["premises", *args, "--floors", str(floors), "--risk", f"chunks400={risk}", "--out", str(out)]
    premises.main()
    result = json.loads(out.with_suffix(".json").read_text(encoding="utf-8"))
    assert result["chosen"] == "chunks400"
    sys.argv = ["premises", *args, "--out", str(out)]
    premises.main()
    assert json.loads(out.with_suffix(".json").read_text(encoding="utf-8"))["chosen"] == "closest3"


def test_b5_refuses_test_shards(tmp_path: Path) -> None:
    shards = shard(tmp_path, {"A": [record(0, 1, {"closest3": sentences(0.9)})]}, split="test")
    with pytest.raises(SystemExit):
        keep.require_dev([shards])


def rule_rows() -> list[dict[str, Any]]:
    rows = []
    for name in ("AggreFact-CNN", "Other"):
        for i in range(100):
            label = i % 2
            entry = sentences(0.2, 0.9, 0.9) if label else sentences(0.2, 0.2, 0.9)
            rows.append({"subset": name, "i": i, "label": label, "systems": {"m": entry}})
    return rows


def test_b6_the_second_lowest_rule_beats_the_control_and_keeps_cnn(tmp_path: Path) -> None:
    rows = rule_rows()
    result = sentence_rules.evaluate(rows, "m", 0.05, floors_file(tmp_path), risk_report(tmp_path, 0.02, 0.05))
    assert result["chosen"] == "second_lowest"
    assert result["gain"]["passes"] and result["cnn"]["passes"] and result["passes"]
    assert sentence_rules.evaluate(rows, "m", 0.05)["passes"] is False


def test_b6_guarded_sentences_stay_refused_and_single_sentences_keep_todays_rule() -> None:
    guarded = {"verdict": "unsupported", "score": 0.9, "reasons": ["number_mismatch"]}
    assert sentence_rules.effective(guarded, 0.05) == 0.0
    assert sentence_rules.apply("mean", 0.1, sentences(0.3), 0.05) == 0
    assert sentence_rules.apply("mean", 0.5, sentences(0.3, 0.9), 0.05) == 1


def test_b7_margin_needs_a_risk_report_for_every_better_margin(tmp_path: Path) -> None:
    rows = [
        {"subset": "A", "i": i, "label": label, "systems": {"m": sentences(score)}}
        for i, (label, score) in enumerate([(1, 0.99), (1, 0.62), (0, 0.55), (0, 0.1)] * 10)
    ]
    risks = {0.45: risk_report(tmp_path, 0.01, 0.45, "a.json")}
    partial = calibrate_tier.margin_grid(rows, "m", risks)
    assert partial["chosen"] is None and 0.1 in partial["needs_risk"]
    for margin in calibrate_tier.GRID[1:]:
        risks[margin] = risk_report(tmp_path, 0.04 if margin >= 0.1 else 0.09, margin, f"{margin}.json")
    full = calibrate_tier.margin_grid(rows, "m", risks)
    assert full["chosen"] == 0.1 and not full["needs_risk"]


def emitted(verdict: str, score: float, mass: float, reasons: list[str] | None = None) -> dict[str, Any]:
    signals = {"score": score, "novel_number": False, "novel_mass": mass}
    return {"verdict": verdict, "score": score, "reasons": reasons or [], "signals": signals}


def combiner_subsets() -> dict[str, dict[int, dict[str, Any]]]:
    rng = np.random.default_rng(1)
    subsets: dict[str, dict[int, dict[str, Any]]] = {}
    for name in ("A", "B", "C"):
        rows = {}
        for i in range(120):
            label = i % 2
            mass = float(rng.uniform(0.0, 0.2) if label else rng.uniform(0.6, 1.0))
            score = float(rng.uniform(0.4, 1.0))
            verdict, reasons = ("supported", []) if score >= 0.55 else ("unsupported", [])
            entry = {"pred": int(score >= 0.55), "score": score, "ms": 10.0, "error": None}
            entry["sentences"] = [emitted(verdict, score, mass, reasons)]
            rows[i] = record(i, label, {"m": entry})
        subsets[name] = rows
    return subsets


def test_b7_refit_is_the_shipped_combiner(tmp_path: Path) -> None:
    subsets = combiner_subsets()
    result = calibrate_tier.refit(
        subsets, "m", 0.05, "nli", floors_file(tmp_path, extra=subsets["A"][1]["systems"]["m"])
    )
    assert result["bacc_gain"] > 0.1 and "novel_mass" in result["model"]["inputs"]
    assert set(result["model"]["inputs"]) <= set(ship.INPUTS)
    assert result["model"]["format"] == ship.FORMAT and result["model"]["backend"] == "nli"
    assert result["port"] is False
    for by_index in subsets.values():
        for record_ in by_index.values():
            del record_["systems"]["m"]["sentences"][0]["signals"]
    with pytest.raises(SystemExit):
        calibrate_tier.refit(subsets, "m", 0.05, "nli")


def test_b7_refit_replays_the_margin_before_the_combiner() -> None:
    entry = {"sentences": [emitted("uncertain", 0.6, 0.0, ["low_margin"]), emitted("supported", 0.52, 0.0)]}
    assert [s["verdict"] for s in calibrate_tier.replayed(entry, 0.05)["sentences"]] == ["supported", "supported"]
    assert calibrate_tier.replayed(entry, 0.25)["pred"] == 0
    entry["sentences"][0]["probability"] = 0.7
    with pytest.raises(SystemExit):
        calibrate_tier.replayed(entry, 0.05)


def rag_records() -> list[dict[str, Any]]:
    out = []
    for i in range(4):
        answer = "Alpha holds. Beta fails."
        span = {"start": 13, "end": 24, "label_type": "Evident Conflict", "implicit_true": False}
        out.append(
            {
                "id": str(i),
                "source_id": f"s{i}",
                "question": f"Question {i}?",
                "passages": [f"Passage {i} says alpha holds."],
                "answer": answer,
                "model": "g",
                "quality": "good",
                "spans": [span] if i % 2 else [],
            }
        )
    return out


def rag_reports(first: float, second: float, margin: float = 0.45) -> list[dict[str, Any]]:
    out = []
    for r in rag_records():
        found = []
        for index, (start, end, score) in enumerate([(0, 12, first), (13, 24, second)]):
            verdict = "uncertain" if score >= 0.5 else "unsupported"
            reasons = ["low_margin"] if score >= 0.5 else []
            found.append(
                {
                    "index": index,
                    "start": start,
                    "end": end,
                    "text": r["answer"][start:end],
                    **emitted(verdict, score, 0.0, reasons),
                }
            )
        verifier = {"name": "lumen-verify", "version": "0", "backend": "m", "uncertain_margin": margin}
        out.append({"id": r["id"], "verifier": verifier, "sentences": found})
    return out


def released(scorer: Any, reports: list[dict[str, Any]]) -> tuple[int, int]:
    found = ragtruth_risk.measure(rag_records(), reports, scorer, "m", 0.05, resamples=50)
    return found["verdict_point"]["released"], found["verdict_point"]["errors"]


def test_risk_counts_released_answers_as_the_reference_does(tmp_path: Path) -> None:
    selector = premises.Selector("closest3", Scores("alpha"), 0.05)
    found = ragtruth_risk.measure(
        rag_records(), rag_reports(0.9, 0.9), ragtruth_risk.variant_scorer(selector), "m", 0.05, resamples=50
    )
    point = found["verdict_point"]
    assert (point["released"], point["errors"], point["risk"]) == (4, 2, 0.5)
    path = tmp_path / "risk.json"
    path.write_text(json.dumps({"split": "fit", "runs": {"v": found}}), encoding="utf-8")
    assert keep.risk(path, margin=0.05, backend="m") == 0.5


def test_python_side_copies_the_product_rules() -> None:
    assert premises.verbatim("The cache is flushed daily.", "Note. The cache is flushed daily. Then more.")
    assert not premises.verbatim("The cache is flushed daily.", "XThe cache is flushed daily.")
    assert not premises.verbatim("the cache is flushed daily.", "the cache is flushed daily.")
    assert premises.clauses("The cache is flushed daily, but the index is rebuilt weekly.") == [
        "The cache is flushed daily",
        "the index is rebuilt weekly",
    ]
    assert premises.clauses("It is fast and small.") == []
    assert premises.cover_words("Maximum queries were indexed in 3 files") == {"max", "query", "index", "fil", "3"}
    first, second = ["The cache is flushed daily."], ["The index is rebuilt weekly.", "Nothing else happens here."]
    assert premises.set_cover("index rebuilt weekly and cache flushed", [first, second]) == second[0]


def test_a_holding_clause_lowers_the_score_to_the_weakest_part() -> None:
    selector = premises.Selector(
        "closest3-gated", lambda claim, found: [0.9 if "weekly" not in claim else 0.2] * len(found), 0.35
    )
    claim = "The cache is flushed daily, but the index is rebuilt weekly."
    assert selector.best("The cache is flushed every day.", claim) == 0.2


def test_product_splitter_talks_one_line_at_a_time() -> None:
    script = (
        "import json, sys\n"
        "for line in sys.stdin:\n"
        "    asked = json.loads(line)\n"
        "    found = {'premises': [asked['doc']], 'prose': asked['doc']} if 'doc' in asked else {'sentences': ['é']}\n"
        "    print(json.dumps(found), flush=True)\n"
    )
    splitter = premises.ProductSplitter(sys.executable, "-c", script)
    assert splitter.doc("Ünïcode passage.") == (["Ünïcode passage."], "Ünïcode passage.")
    assert splitter.claim("anything") == ["é"]


def test_the_question_is_put_in_front_only_when_nothing_holds() -> None:
    seen: list[str] = []

    def score(claim: str, found: list[str]) -> list[float]:
        seen.extend(found)
        return [0.9 if p.startswith("What is flushed? ") else 0.1 for p in found]

    selector = premises.Selector("closest3-gated", score, 0.35)
    assert selector.best("The cache is flushed daily.", "The cache empties.", "What is\nflushed?") == 0.9
    seen.clear()
    assert selector.best("The index is rebuilt weekly.", "The cache empties.") == 0.1
    assert not any(p.startswith("What") for p in seen)


def test_the_kept_long_chunks_stay_candidates_for_later_steps() -> None:
    selector = premises.Selector("closest3-gated", lambda claim, found: [0.1] * len(found), 0.35)
    doc = " ".join(f"Entry {i} records that shelf {i} holds a blue folder." for i in range(80))
    assert selector.best(doc, "Nothing here is about oceans, tides or ships.", "What holds what?") == 0.1


class Guarded(premises.RegexSplitter):
    def __init__(self) -> None:
        self.asked: list[tuple[str, list[str], bool]] = []

    def guard(
        self, claim: str, passages: list[str], evidence: list[str], question: str, quoted: bool
    ) -> dict[str, Any]:
        self.asked.append((claim, evidence, quoted))
        return {"blocked": "contradicted", "reasons": ["number_mismatch"]}


@pytest.mark.parametrize("guards", [True, False])
def test_the_product_blocks_hold_a_passing_sentence_unless_switched_off(guards: bool) -> None:
    doc = "The cache holds nine entries. Nothing else is stored there."
    splitter = Guarded()
    selector = premises.Selector(
        "closest3-gated", lambda claim, found: [0.9] * len(found), 0.35, splitter=splitter, guards=guards
    )
    found = premises.entry(selector, doc, "The cache holds two entries.")
    assert found["pred"] == int(not guards)
    assert found["sentences"][0]["reasons"] == (["number_mismatch"] if guards else ["low_margin"])
    assert [evidence[0] for _, evidence, _ in splitter.asked] == (["The cache holds nine entries."] if guards else [])


def test_a_quoted_sentence_is_checked_as_quoted() -> None:
    splitter = Guarded()
    selector = premises.Selector("closest3-gated", lambda claim, found: [0.1] * len(found), 0.35, splitter=splitter)
    selector.sentence("The cache holds nine entries. Done.", "The cache holds nine entries.")
    assert splitter.asked == [("The cache holds nine entries.", [], True)]


def test_parity_says_where_the_python_side_differs() -> None:
    def side(*found: tuple[str, float, str]) -> dict[str, Any]:
        return {"sentences": [{"verdict": v, "score": s, "reasons": [r] if r else []} for v, s, r in found]}

    ok = ("supported", 0.95, "")
    rows = [
        {"systems": {"py": side(ok), "p": side(ok)}},
        {"systems": {"py": side(ok), "p": side(("unsupported", 0.2, ""))}},
        {"systems": {"py": side(ok), "p": side(("partial", 0.95, "number_mismatch"))}},
        {"systems": {"py": side(ok), "p": side(ok, ok)}},
        {"systems": {"py": {**side(), "error": "OSError"}, "p": side(ok)}},
    ]
    found = premises.compare(rows, "py", "p", 0.35)
    assert (found["claims"], found["errors"], found["other_split"]) == (4, 1, 1)
    assert (found["sentences"], found["same_score"], found["higher"], found["lower"]) == (3, 2, 1, 0)
    assert (found["from_split"], found["from_score"], found["from_verdict"]) == (0, 1, 1)
    assert found["verdict_reasons"] == {"number_mismatch": 1}


def test_risk_of_the_product_replays_its_own_verdicts() -> None:
    reports = rag_reports(0.9, 0.52)
    reports[0]["sentences"][0]["verdict"] = "supported"
    point = reference.curve_point(reference.answers(rag_records(), reports), None)
    assert released(ragtruth_risk.product_scorer(0.05, 0.05), reports) == (point["released"], point["errors"])
    assert released(ragtruth_risk.product_scorer(0.05, 0.45), rag_reports(0.9, 0.9)) == (4, 2)


def test_risk_of_a_rule_shows_the_sentences_it_accepts() -> None:
    today = ragtruth_risk.rule_scorer("mean", 1.01, 0.05, 0.45)
    assert released(today, rag_reports(0.9, 0.52)) == (4, 0)
    lenient = ragtruth_risk.rule_scorer("mean", 0.6, 0.05, 0.45)
    assert released(lenient, rag_reports(0.9, 0.52)) == (4, 2)


def test_risk_of_a_cascade_asks_the_accurate_tier_inside_the_band() -> None:
    accurate = {r["id"]: r for r in rag_reports(0.9, 0.9)}
    inside = ragtruth_risk.cascade_scorer(accurate, (0.05, 0.05), (0.45, 0.45), [0.0, 0.8])
    assert released(inside, rag_reports(0.9, 0.52)) == (4, 2)
    outside = ragtruth_risk.cascade_scorer(accurate, (0.05, 0.05), (0.45, 0.45), [0.6, 0.8])
    assert released(outside, rag_reports(0.9, 0.52)) == (4, 0)


def test_risk_of_the_combiner_follows_its_cuts() -> None:
    model = {"inputs": ["score"], "mean": [0.0], "std": [1.0], "beta": [-7.0, 10.0], "t_low": 0.2, "t_high": 0.8}
    assert released(ragtruth_risk.combiner_scorer(model, 0.05, 0.45), rag_reports(0.9, 0.52)) == (4, 0)
    assert released(ragtruth_risk.combiner_scorer(model, 0.05, 0.45), rag_reports(0.9, 0.9)) == (4, 2)
    with pytest.raises(SystemExit):
        released(ragtruth_risk.combiner_scorer(model, 0.45, 0.25), rag_reports(0.9, 0.9))


def test_risk_refuses_records_no_read_logged(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    records = tmp_path / "fit.jsonl"
    records.write_bytes(reference.jsonl(rag_records()))
    out = tmp_path / "signals.requests.jsonl"
    args = argparse.Namespace(records=str(records), out=str(out))
    with pytest.raises(reference.ReadRefused):
        ragtruth_risk.run_requests(args)
    assert not out.exists()
    monkeypatch.setattr(reference, "baseline_input", lambda path: "sha")
    ragtruth_risk.run_requests(args)
    assert all(q["options"] == {"signals": True} for q in reference.read_jsonl(out))


def judge_setup(tmp_path: Path) -> tuple[Path, Any]:
    subsets = {}
    for name in ("A", "B"):
        records = []
        for i in range(40):
            label = i % 2
            score = 0.5 if i % 8 < 3 else (0.95 if label else 0.05)
            entry = {"pred": int(score >= 0.55), "score": score, "sentences": [], "ms": 50.0, "error": None}
            records.append(record(i, label, {"m": entry}))
        subsets[name] = records
    shards = shard(tmp_path, subsets)

    def load(subset: str, split: str, token: str | None) -> list[dict[str, Any]]:
        return [{"doc": f"Fact {i % 2}.", "claim": f"C {i:02d}.", "label": i % 2} for i in range(40)]

    return shards, load


def perfect(model: str, body: dict[str, Any]) -> dict[str, Any]:
    text = body["contents"][0]["parts"][0]["text"]
    word = "Yes" if "Fact 1." in text else "No"
    return {
        "candidates": [{"content": {"parts": [{"text": word}]}}],
        "usageMetadata": {"promptTokenCount": 100, "candidatesTokenCount": 1, "thoughtsTokenCount": 9},
    }


def test_b11_dry_run_makes_no_call_and_live_needs_a_cap(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    shards, load = judge_setup(tmp_path)
    monkeypatch.setattr(run, "load_subset", load)
    ledger = tmp_path / "ledger.jsonl"
    base = ["ask", "--shards", str(shards), "--system", "m", "--band", "0.1", "0.9", "--ledger", str(ledger)]

    def forbidden(model: str, body: dict[str, Any]) -> dict[str, Any]:
        raise AssertionError("no call in a dry run")

    available = judge_tier.models(today="2026-12-14")
    judge_tier.run_ask(judge_tier.parser().parse_args(base), available, forbidden)
    assert "Dry run" in capsys.readouterr().out and not ledger.exists()
    with pytest.raises(SystemExit):
        judge_tier.run_ask(judge_tier.parser().parse_args([*base, "--live"]), available, forbidden)


def test_b11_stops_before_the_cap_and_resumes(tmp_path: Path) -> None:
    model = judge_tier.models(today="2026-12-14")["gemini-4-carbon"]
    items = [judge_tier.Item(f"A:{i}", "One. Two.", "Fact 1.") for i in range(3)]
    worst = model.cost(judge_tier.request_tokens(model.request(items[0], "One.")), model.max_output_tokens)
    ledger = tmp_path / "l.jsonl"
    capped = judge_tier.ask(model, items, ledger, worst, perfect)
    assert capped["stopped"] == "spending cap" and capped["calls"] == 1 and capped["spent_usd"] <= worst
    done = judge_tier.ask(model, items, ledger, 10.0, perfect)
    assert done["stopped"] is None and capped["calls"] + done["calls"] == 6
    assert judge_tier.ask(model, items, ledger, 10.0, perfect)["calls"] == 0
    assert judge_tier.verdicts(judge_tier.ledger(ledger), model)["A:0"]["pred"] == 1


def test_b11_reply_parsing_and_later_price() -> None:
    def reply(*texts: str) -> dict[str, Any]:
        return {"candidates": [{"content": {"parts": [{"text": t} for t in texts]}}]}

    assert judge_tier.parse(reply("Yes.")) == 1
    assert judge_tier.parse(reply("**No**, it does not")) == 0
    assert judge_tier.parse(reply("Unclear")) is None
    assert judge_tier.parse({}) is None
    assert judge_tier.models(today="2027-01-01")["gemini-3.8-flash"].input == 1.5


def test_b11_picks_on_dev_a_and_measures_dev_b(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    shards, load = judge_setup(tmp_path)
    monkeypatch.setattr(run, "load_subset", load)
    ledger = tmp_path / "ledger.jsonl"
    base = ["--shards", str(shards), "--system", "m", "--band", "0.1", "0.9", "--ledger", str(ledger)]
    available = judge_tier.models(today="2026-12-14")
    names = ["gemini-4-carbon", "gemini-4-hydrogen"]
    judge_tier.run_ask(
        judge_tier.parser().parse_args(
            ["ask", *base, "--models", *names, "--part", "all", "--live", "--cap-usd", "10"]
        ),
        available,
        perfect,
    )
    args = judge_tier.parser().parse_args(["score", *base, "--models", *names, "--out", str(tmp_path / "r")])
    result = judge_tier.score(args, available)
    assert result["bacc"] == 1.0 and 0.3 < result["escalated_share"] <= 0.5
    assert result["usd_per_1000_claims"] > 0
    assert result["checks"]["floors"] is False and result["passes"] is False


def test_b11_reads_test_only_after_a_dev_pass(tmp_path: Path) -> None:
    shards = shard(tmp_path, {"A": [record(0, 1, {"m": sentences(0.9)})]}, split="test")
    args = judge_tier.parser().parse_args(
        ["score", "--shards", str(shards), "--system", "m", "--band", "0.1", "0.9", "--ledger", "x", "--out", "y"]
    )
    with pytest.raises(SystemExit):
        judge_tier.shard_rows(args)


def tier_rows() -> list[dict[str, Any]]:
    rows = []
    for name in ("A", "B"):
        for i in range(200):
            label = i % 2
            hard = i % 10 < 2
            fast = sentences(0.5 + 0.0001 * i if hard else (0.99 if label else 0.01))
            accurate = {**sentences(0.99 if label else 0.01), "ms": 900.0}
            systems = {"f": fast, "a": accurate}
            rows.append({"subset": name, "i": i, "label": label, "systems": systems})
    return rows


def test_b8_fits_the_smallest_band_that_keeps_the_gain(tmp_path: Path) -> None:
    result = cascade_band.evaluate(
        tier_rows(), ("f", "a"), (0.05, 0.05), floors_file(tmp_path), risk_report(tmp_path, 0.02, 0.05), 1500
    )
    assert result["dev_b"]["kept"] == pytest.approx(1.0) and 0.1 <= result["dev_b"]["share"] <= 0.3
    assert result["latency"]["p50_ms"] == 100.0 and result["latency"]["p95_ms"] == 1000.0
    assert result["passes"]
    unmeasured = cascade_band.evaluate(tier_rows(), ("f", "a"), (0.05, 0.05))
    assert unmeasured["passes"] is False and unmeasured["checks"]["peak RAM at most 2.0 GB"] is False


def test_b8_fits_bounds_the_product_can_hold() -> None:
    rows = tier_rows()
    for index, row in enumerate(rows):
        fast = row["systems"]["f"]
        moved = fast["score"] - index * 1.7e-5
        row["systems"]["f"] = {**fast, "score": moved, "sentences": [{**s, "score": moved} for s in fast["sentences"]]}
    band = cascade_band.fit(cascade_band.arrays(rows, ("f", "a"), (0.05, 0.05)))
    assert all(bound == round(bound, 4) for bound in band)


def test_b8_merges_the_tiers_into_shards_and_floors(tmp_path: Path) -> None:
    fast, accurate = sentences(0.6), sentences(0.99)
    band = [0.4, 0.8]
    asked = cascade_band.merged(fast, accurate, (0.05, 0.05), band)
    assert asked["escalated"] and asked["score"] == 0.99 and asked["ms"] == 200.0
    assert cascade_band.merged(sentences(0.9), accurate, (0.05, 0.05), band)["escalated"] is False
    found = cascade_band.floor_entries((floors_file(tmp_path), floors_file(tmp_path)), (0.05, 0.05), band)
    assert len(found["swaps"]) == 106 and found["swaps"][0]["entry"]["escalated"] is False
    shards = shard(tmp_path, {"A": [record(0, 1, {"f": fast, "a": accurate})]})
    out = tmp_path / "cascade"
    cascade_band.write_shards([shards], out, {"fast": "f", "accurate": "a", "margins": [0.05, 0.05], "band": band})
    written = json.loads((out / "A.cascade.json").read_text(encoding="utf-8"))
    assert written["split"] == "dev" and written["records"][0]["systems"]["cascade"]["pred"] == 1


def test_b8_routes_each_sentence_on_its_own_fast_score_as_the_product_does() -> None:
    def tier(*found: tuple[str, float]) -> dict[str, Any]:
        rows = [{"verdict": v, "score": s, "reasons": []} for v, s in found]
        return {"sentences": rows, "score": min(s for _, s in found), "pred": 0, "ms": 100.0}

    fast = tier(("unsupported", 0.1), ("unsupported", 0.5), ("supported", 0.95))
    accurate = tier(("supported", 0.99), ("supported", 0.97), ("unsupported", 0.2))
    found = cascade_band.merged(fast, accurate, (0.35, 0.35), [0.3, 0.9])
    assert [s["score"] for s in found["sentences"]] == [0.1, 0.97, 0.95]
    assert [s["verdict"] for s in found["sentences"]] == ["unsupported", "supported", "supported"]
    assert found["escalated"] and found["pred"] == 0 and found["ms"] == 200.0
    rows = [{"label": label, "subset": "A", "systems": {"f": fast, "a": accurate}} for label in (1, 0)]
    values = cascade_band.arrays(rows, ("f", "a"), (0.35, 0.35))
    measured = cascade_band.measure(values, 0.3, 0.9)
    assert measured["share"] == 1.0 and measured["bacc_cascade"] == cascade_band.bacc(
        values["label"], np.array([found["pred"]] * 2, float), values["subset"]
    )


def test_b8_refuses_an_accurate_tier_that_gains_nothing() -> None:
    rows = tier_rows()
    with pytest.raises(SystemExit):
        cascade_band.evaluate(rows, ("a", "a"), (0.05, 0.05))


def test_overlapping_chunks_lose_nothing_and_share_one_sentence() -> None:
    def count(text: str) -> int:
        return len(text.split())

    parts = ["one two three", "four five", "six seven eight", "nine"]
    assert premises.overlapping_chunks(parts, count, 6) == ["one two three four five", "four five six seven eight nine"]
    long = " ".join(str(i) for i in range(15))
    found = premises.overlapping_chunks(["a b", long, "c d"], count, 6)
    assert all(count(chunk) <= 6 for chunk in found)
    assert {w for chunk in found for w in chunk.split()} == {"a", "b", "c", "d", *long.split()}


def test_whole_claim_is_read_once_against_every_chunk() -> None:
    def count(text: str) -> int:
        return len(text.split())

    doc = " ".join(f"Sentence number {i} stands here." for i in range(200)) + " Ok."
    claim = "Sentence number 3 stands here. The ferry sank."
    score = Scores("Ok.")
    selector = premises.Selector("whole450", score, 0.05, count=count)
    found = premises.entry(selector, doc, claim)
    assert len(found["sentences"]) == 1 and found["score"] == 0.99
    assert len(score.seen) == 1 and all(count(chunk) <= premises.WHOLE_TOKENS for chunk in score.seen[0])
    quoted = premises.entry(premises.Selector("whole450", Scores("zzz"), 0.05, count=count), doc, doc[:31])
    assert quoted["score"] == 0.1


def test_whole_chunks_leave_room_for_a_long_claim() -> None:
    def count(text: str) -> int:
        return len(text.split())

    score = Scores("zzz")
    selector = premises.Selector("whole450", score, 0.05, count=count)
    claim = " ".join(["word"] * 200)
    premises.entry(selector, " ".join(f"Sentence number {i} stands here." for i in range(200)), claim)
    assert all(count(chunk) + 200 + premises.PAIR_TOKENS <= premises.MAX_TOKENS for chunk in score.seen[0])


def evidence_shards(tmp_path: Path, gain: bool) -> Path:
    def rows(name: str) -> list[dict[str, Any]]:
        out = []
        for i in range(100):
            label = i % 2
            blind = {"score": 0.4 + 0.2 * (i % 3 == 0), "ms": 1.0, "error": None, "pred": 0}
            sees = {**blind, "score": 0.9 if label else 0.1} if gain else blind
            out.append(record(i, label, {"closest3-gated": blind, "chunks400": blind, "whole450": sees}))
        return out

    return shard(tmp_path, {name: rows(name) for name in ("a", "b")})


def test_chunk_evidence_applies_the_bar(tmp_path: Path) -> None:
    found = chunk_evidence.compare(evidence_shards(tmp_path, True), 200)
    assert found["whole450"]["auroc"] == 1.0 and found["whole450"]["passes"]
    assert found["dev_b_claims"] == 80
    assert not chunk_evidence.compare(evidence_shards(tmp_path, False), 200)["whole450"]["passes"]


def test_chunk_evidence_refuses_a_missing_claim(tmp_path: Path) -> None:
    with pytest.raises(SystemExit, match="200 of 201"):
        chunk_evidence.compare(evidence_shards(tmp_path, True), 201)

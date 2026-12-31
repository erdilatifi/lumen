import argparse
import io
import json
import random
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "aggrefact"))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "train" / "btm"))

import agreement
import clean_documents
import documents
import generate_documents
import label
import llama
import long_documents
import overlap
import prompted_dev
import prompted_eval
import push
import run as aggrefact_run
import train_documents
import train_gemma

ROOT = Path(push.__file__).parent
SENTENCES = [f"The harbour office number {n} opened in the town of Sample{n} for local traders." for n in range(12)]
CLAIM = "Traders in Sample3 gained a harbour office."


class Judge:
    def __init__(self, supported: float, replies: list[str] | None = None) -> None:
        self.supported, self.replies, self.asked = supported, replies or [], 0

    def yes(self, prompt: str) -> float:
        self.asked += 1
        passage, claim = prompt.split("Claim: ")
        claim = claim.split("\n")[0]
        return self.supported if claim == CLAIM and "Sample3 " in passage else 0.01

    def chat(self, prompt: str, limit: int, temperature: float, seed: int) -> str:
        if self.replies:
            return self.replies[seed % len(self.replies)]
        return CLAIM if "Evidence sentences" in prompt else "Traders in Sample3 lost a harbour office."


def build(writer: Judge, second: Judge, small: Judge) -> tuple[generate_documents.Builder, io.StringIO]:
    out = io.StringIO()
    return generate_documents.Builder(writer, second, small, out), out


def base() -> dict[str, object]:
    return {"group": "0-0", "at": 0, "window": 0, "source": "s", "document": "d", "sentences": SENTENCES}


def rows(out: io.StringIO) -> list[dict]:
    return [json.loads(line) for line in out.getvalue().splitlines()]


def test_a_passage_keeps_sentence_order_and_stays_under_the_word_limit() -> None:
    text = " ".join(SENTENCES * 40)
    found = long_documents.passages([text], random.Random(0), 2)
    assert len(found) == 2
    joined = documents.sentences(text)
    start = 0
    for passage in found:
        assert sum(len(s.split()) for s in passage) <= long_documents.LONGEST
        assert passage == joined[start : start + len(passage)]
        start += len(passage)


def test_a_short_text_gives_no_passage() -> None:
    assert long_documents.passages([" ".join(SENTENCES[:4])], random.Random(0), 3) == []


def test_the_older_generator_still_cuts_short_windows(monkeypatch: pytest.MonkeyPatch) -> None:
    used = []
    monkeypatch.setattr(documents, "collect", used.append)
    documents.main()
    assert used == [documents.windows]


@pytest.mark.parametrize(
    ("scores", "label"), [([0.9, 0.7], 1), ([0.9, 0.69], None), ([0.04, 0.0], 0), ([0.05, 0.0], None)]
)
def test_a_label_needs_both_judges(scores: list[float], label: int | None) -> None:
    assert generate_documents.verdict(scores) == label


def test_the_longest_copied_run_is_counted_in_words() -> None:
    assert generate_documents.longest_copy("He said the red boat sank fast.", "Then the red boat sank slowly.") == 4


def test_removal_takes_the_key_sentence_and_its_repeats() -> None:
    sentences = [
        "Prices rose in May.",
        "The mayor opened a new bridge on Monday.",
        "A new bridge was opened by the mayor.",
        "On Monday the mayor opened a new bridge.",
    ]
    gone = generate_documents.removal("The mayor opened a bridge.", sentences, [0, 1])
    assert 1 in gone and 3 in gone and 0 not in gone


def test_claims_that_start_with_a_pronoun_are_left_out() -> None:
    text = "He opened the new bridge on Monday. The mayor opened the new bridge on Monday. The mayor opened a"
    assert generate_documents.split_claims(text) == ["The mayor opened the new bridge on Monday."]


def test_a_chain_gives_a_supported_claim_its_deletion_and_its_edits() -> None:
    builder, out = build(Judge(0.9), Judge(0.9), Judge(0.9))
    builder.chain({**base(), "chain": "0-0-0"}, [2, 3, 4], random.Random(0))
    items = rows(out)
    assert [(i["kind"], i["label"]) for i in items[:3]] == [("chain", 1), ("deletion", 0), ("swap", 0)]
    assert items[1]["removed"] and 3 in items[1]["removed"]
    assert all(i["evidence"] == [2, 3, 4] and i["chain"] == "0-0-0" and "sentences" not in i for i in items)


def test_a_copied_chain_claim_is_not_kept() -> None:
    builder, out = build(Judge(0.9, [SENTENCES[3]]), Judge(0.9), Judge(0.9))
    builder.chain({**base(), "chain": "0-0-0"}, [2, 3, 4], random.Random(0))
    assert rows(out) == []


def test_natural_sentences_take_the_label_of_the_judges() -> None:
    wrong = "Traders in Sample3 closed the harbour office forever."
    builder, out = build(Judge(0.9), Judge(0.9), Judge(0.9, [f"{CLAIM} {wrong}"]))
    builder.natural({**base(), "chain": None}, random.Random(0))
    items = {i["claim"]: i for i in rows(out) if i["kind"] == "natural"}
    assert items[CLAIM]["label"] == 1 and 3 in items[CLAIM]["evidence"]
    assert items[wrong]["label"] == 0 and items[wrong]["evidence"] is None


def test_a_located_natural_claim_also_gives_a_deletion_and_a_swap() -> None:
    builder, out = build(Judge(0.9), Judge(0.9), Judge(0.9, [CLAIM]))
    builder.natural({**base(), "chain": None}, random.Random(0))
    items = rows(out)
    assert [(i["kind"], i["label"]) for i in items] == [("natural", 1), ("deletion", 0), ("swap", 0)]
    assert 3 in items[1]["removed"] and items[2]["swapped"]


def test_an_unchanged_edit_is_tried_twice_and_counted() -> None:
    builder, out = build(Judge(0.9, [CLAIM]), Judge(0.9), Judge(0.9))
    builder.edit({**base(), "chain": None}, "swap", CLAIM, [3], random.Random(0))
    assert rows(out) == [] and builder.stats == {"swap unchanged": 2}


@pytest.mark.parametrize(
    ("text", "complete"),
    [
        ("The ship had a draught of . She sailed in May.", False),
        ("The party took control of and , a first.", False),
        ("He took the .38 pistol in and out of town.", True),
        ("They pulled in and in and ... then stopped.", True),
    ],
)
def test_a_passage_with_a_hole_is_left_out(text: str, complete: bool) -> None:
    assert generate_documents.whole([text]) is complete


def test_a_claim_is_not_cut_at_an_abbreviation() -> None:
    text = "Andrew Milligan was born in St. Paul in 1929. The contact list was sent to the U.S."
    assert generate_documents.split_claims(text) == ["Andrew Milligan was born in St. Paul in 1929."]


def test_a_natural_sentence_with_split_judges_is_dropped() -> None:
    builder, out = build(Judge(0.9), Judge(0.5), Judge(0.9, [CLAIM]))
    builder.natural({**base(), "chain": None}, random.Random(0))
    assert rows(out) == []


@pytest.mark.parametrize(
    ("script", "modules"),
    [("long_documents.py", ["documents.py"]), ("generate_documents.py", ["llama.py", "generate.py"])],
)
def test_the_kernel_file_runs_without_its_neighbours(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, script: str, modules: list[str]
) -> None:
    arguments = ["push.py", script, "--user", "u", "--slug", "lumen-test", "--out", str(tmp_path), "--set", "SEED = 7"]
    for module in modules:
        arguments += ["--module", module]
    monkeypatch.setattr(sys, "argv", arguments)
    push.main()
    source = (tmp_path / "kernel.py").read_text(encoding="utf-8")
    assert not [m for m in modules if f"\nimport {Path(m).stem}\n" in source]
    monkeypatch.setattr(sys, "path", [p for p in sys.path if p != str(ROOT)])
    for module in modules:
        monkeypatch.delitem(sys.modules, Path(module).stem)
    scope = {"__name__": "kernel"}
    exec(compile(source, "kernel.py", "exec"), scope)
    assert scope["SEED"] == 7


class Masses:
    def __init__(self, yes: float, no: float) -> None:
        self.values, self.prompts = (yes, no), []

    def masses(self, prompt: str) -> tuple[float, float]:
        self.prompts.append(prompt)
        return self.values


def test_the_prompted_run_draws_the_same_claims_as_the_benchmark_runner() -> None:
    assert prompted_dev.chosen(1500) == aggrefact_run.sample([{}] * 1500, 1000, 0)


def test_a_prompted_record_scores_both_prompts_on_the_cut_document() -> None:
    server = Masses(0.2, 0.6)
    row = {"doc": "x" * (prompted_dev.LONGEST + 5), "claim": "Ships sank.", "label": 1}
    record = prompted_dev.record(server, 7, row)
    assert record["cut"] and record["i"] == 7
    assert record["systems"]["parts"]["score"] == pytest.approx(0.25)
    assert all("x" * (prompted_dev.LONGEST + 1) not in p and "Ships sank." in p for p in server.prompts)


def test_a_prompted_claim_without_an_answer_is_marked() -> None:
    entry = prompted_dev.record(Masses(0.0, 0.0), 0, {"doc": "a", "claim": "b", "label": 0})["systems"]["plain"]
    assert entry["score"] is None and entry["error"] and entry["pred"] == 0


def test_a_training_chunk_holds_the_evidence_and_respects_the_limit() -> None:
    rng = random.Random(0)
    for _ in range(50):
        chosen = train_documents.around([4, 6], [10] * 12, 60, rng)
        assert chosen is not None and {4, 5, 6} <= set(chosen) and len(chosen) == 6
    assert train_documents.around([0, 9], [10] * 12, 60, rng) is None


def test_the_teacher_mix_keeps_its_shares() -> None:
    mixed = train_documents.mix(["new"] * 600, ["old"] * 5000, ["own"] * 5000)
    assert [mixed.count(k) for k in ("new", "old", "own")] == [600, 250, 150]


def item(**extra: object) -> dict[str, object]:
    return {
        "group": "0-0",
        "chain": None,
        "source": "wikipedia",
        "kind": "chain",
        "claim": CLAIM,
        "label": 1,
        "judges": [0.9, 0.9],
        "evidence": [2, 3],
        "removed": [],
        **extra,
    }


def test_a_deletion_row_loses_its_sentence_and_points_beside_the_gap() -> None:
    made = clean_documents.row(item(kind="deletion", label=0, removed=[3]), SENTENCES)
    assert SENTENCES[3] not in made["sentences"] and len(made["sentences"]) == 11
    assert made["focus"] == [2]


def test_evidence_follows_the_sentences_and_unplaced_support_has_no_focus() -> None:
    assert clean_documents.row(item(), SENTENCES)["focus"] == [2, 3]
    assert clean_documents.row(item(kind="natural", evidence=None), SENTENCES)["focus"] is None
    near = clean_documents.row(item(kind="natural", evidence=None, label=0), SENTENCES)["focus"]
    assert 3 in near


def test_items_that_repeat_the_benchmark_are_dropped() -> None:
    long = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen"
    rows = [{"claim": c} for c in ("Known claim!", long, "A new claim.")]
    banned = set(clean_documents.runs("zero " + long))
    assert clean_documents.unseen(rows, {("known", "claim")}, banned) == [{"claim": "A new claim."}]


def test_an_item_near_a_floor_claim_takes_its_group_with_it() -> None:
    floor = [{"claim": "The bridge opened in May.", "premise": {"text": "Short."}}]
    rows = [
        {"group": g, "claim": c, "premise": "Text."}
        for g, c in (("a", "The bridge opened in May"), ("a", "Other words entirely."), ("b", "Boats left at noon."))
    ]
    assert [r["group"] for r in overlap.apart(rows, floor)] == ["b"]


def test_the_label_sheet_balances_families_and_hides_the_labels(tmp_path: Path) -> None:
    families = [
        ("chain", 1),
        ("natural", 1),
        ("natural", 0),
        ("deletion", 0),
        ("swap", 0),
        ("negation", 0),
        ("addition", 0),
    ]
    rows = [
        clean_documents.row(
            item(kind=k, label=y, claim=f"{CLAIM} {k} {y} {n}", removed=[3] if k == "deletion" else []), SENTENCES
        )
        for k, y in families
        for n in range(50)
    ]
    source = tmp_path / "rows.jsonl"
    source.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")
    key = tmp_path / "key" / "key.json"
    label.documents(argparse.Namespace(items=source, seed=7, out=tmp_path / "sheet", key=key))
    truth = list(json.loads(key.read_text(encoding="utf-8")).values())
    assert [sum(t["label"] == y for t in truth) for y in (1, 0)] == [80, 120]
    assert sum(t["kind"] == "swap" for t in truth) == 24
    page = (tmp_path / "sheet" / "label-sheet-seed7.html").read_text(encoding="utf-8")
    assert '"label"' not in page and '"kind"' not in page and '"near"' in page


def prompted_shards(folder: Path, split: str = "dev") -> Path:
    folder.mkdir()
    subset, count = "Made-up", 200
    held = ~prompted_eval.score_b2.split(prompted_eval.np.array([subset] * count))
    records = []
    for i in range(count):
        good, wrong = 0.9 if i % 2 else 0.1, 0.1 if i % 2 else 0.9
        flawed = None if i == 0 else good
        records.append(
            {
                "i": i,
                "label": i % 2,
                "cut": i == 1,
                "systems": {
                    "parts": {"score": wrong if held[i] else flawed, "ms": 100.0, "error": None if i else "no answer"},
                    "plain": {"score": good if held[i] else 0.5, "ms": 100.0, "error": None},
                },
            }
        )
    (folder / "a.json").write_text(json.dumps({"split": split, "subset": subset, "records": records}), encoding="utf-8")
    return folder


def test_the_prompt_is_chosen_on_dev_a_even_when_the_other_wins_dev_b(tmp_path: Path) -> None:
    found = prompted_eval.evaluate(prompted_shards(tmp_path / "s"), 200)
    assert found["used"] == "parts" and not found["passes"]
    assert found["prompts"]["plain"]["bacc"] > found["prompts"]["parts"]["bacc"]
    assert found["prompts"]["parts"]["no_answer"] == 1 and found["cut"] == 1


def test_the_prompted_score_needs_every_claim_and_only_dev(tmp_path: Path) -> None:
    with pytest.raises(SystemExit, match="200 of 201"):
        prompted_eval.evaluate(prompted_shards(tmp_path / "s"), 201)
    with pytest.raises(SystemExit, match="dev only"):
        prompted_eval.evaluate(prompted_shards(tmp_path / "t", "test"), 200)


def test_the_large_model_starts_from_the_teacher_and_both_start_at_step_zero(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    folder = tmp_path / "kernel" / train_documents.START / "fp32"
    folder.mkdir(parents=True)
    (folder / "config.json").write_text("{}", encoding="utf-8")
    (folder / "model.safetensors").write_bytes(b"weights")
    monkeypatch.setattr(train_documents.student, "INPUT", tmp_path)
    large, base = train_documents.jobs(5.0)
    assert large["init"] == str(folder) and len(large["init_sha256"]) == 64 and "init" not in base
    assert [j["start"] for j in (large, base)] == [0, 0]


def test_tuning_examples_are_balanced_and_use_the_scored_prompt() -> None:
    made = [{"premise": f"Text {n}.", "claim": f"Claim {n}.", "label": int(n < 70)} for n in range(100)]
    chosen = train_gemma.examples(made, 1000)
    assert len(chosen) == 60 and sum(y for _, y in chosen) == 30
    assert all(text.startswith("Document:\nText ") and "every part of the claim" in text for text, _ in chosen)
    assert len(train_gemma.examples(made, 20)) == 20


def test_two_gpus_split_every_step_without_sharing_an_example() -> None:
    first, second = (train_gemma.share(50, rank, 2) for rank in (0, 1))
    assert len(first) == len(second) == 3 and all(len(b) == train_gemma.MICRO for b in first + second)
    used = [i for step in first + second for i in step]
    assert sorted(used) == list(range(48))


def test_the_rate_warms_up_and_falls_to_nearly_zero() -> None:
    rates = [train_gemma.rate(step, 100) for step in range(100)]
    assert rates[0] < rates[4] == train_gemma.RATE and rates[-1] < 0.01 * train_gemma.RATE
    assert rates[5:] == sorted(rates[5:], reverse=True)


def test_an_answer_of_two_tokens_stops_the_tuning() -> None:
    class Tokens:
        def encode(self, word: str, add_special_tokens: bool) -> list[int]:
            return [1] if word == "no" else [2, 3]

    with pytest.raises(SystemExit, match="one token"):
        train_gemma.answers(Tokens())


def test_a_new_run_knows_the_passages_already_done(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(llama, "INPUT", tmp_path)
    (tmp_path / "document-items-0.jsonl").write_text('{"group": "3-1"}\n{"group": "3-1"}\n{"group": "7-0"}\n')
    assert generate_documents.finished() == {"3-1", "7-0"}


class Ended:
    def poll(self) -> int:
        return -9


def dead_server(monkeypatch: pytest.MonkeyPatch, started: list[int]) -> llama.Server:
    monkeypatch.setattr(llama.Server, "start", lambda self: started.append(1))
    monkeypatch.setattr(llama.time, "sleep", lambda seconds: None)
    monkeypatch.setattr(llama.Path, "read_text", lambda self: "MemAvailable: 1 kB\n")
    server = llama.Server("binary", "model", 0, 9, 1, 1)
    server.process = Ended()
    started.clear()
    return server


def test_a_dead_model_server_is_started_again_a_few_times_only(monkeypatch: pytest.MonkeyPatch) -> None:
    started: list[int] = []
    server = dead_server(monkeypatch, started)
    for _ in range(llama.RESTARTS):
        server.revive()
    assert len(started) == llama.RESTARTS
    with pytest.raises(RuntimeError, match="keeps ending"):
        server.revive()


def test_a_refused_request_revives_the_server_and_is_sent_again(monkeypatch: pytest.MonkeyPatch) -> None:
    started: list[int] = []
    server = dead_server(monkeypatch, started)

    def answer(request: object, timeout: int) -> io.BytesIO:
        if not started:
            raise ConnectionRefusedError
        return io.BytesIO(b'{"ok": 1}')

    monkeypatch.setattr(llama.urllib.request, "urlopen", answer)
    assert server.post("/x", {}) == {"ok": 1}
    assert len(started) == 1


def test_only_binaries_of_the_pinned_commit_are_reused(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    made = tmp_path / "in" / "llama-bin"
    made.mkdir(parents=True)
    (made / "llama-server").write_text("x")
    monkeypatch.setattr(llama, "INPUT", tmp_path / "in")
    monkeypatch.setattr(llama, "BINARIES", tmp_path / "out")
    (made / "commit.txt").write_text("other")
    assert llama.ready() is None
    (made / "commit.txt").write_text(llama.LLAMA_COMMIT)
    assert llama.ready() == str(tmp_path / "out" / "llama-server")


def test_the_agreement_summary_counts_families_and_hard_items():
    made = [
        {"kind": "swap", "label": 0, "score": 0.0},
        {"kind": "swap", "label": 0, "score": 0.9},
        {"kind": "natural", "label": 1, "score": 0.99},
    ]
    found = agreement.summary(made)
    assert found["agreement"] == {"natural 1": [1, 1], "swap 0": [1, 2]}
    assert found["share_of_items_with_loss_over_0.1"] == 0.3333

import os
import random
from collections.abc import Sequence
from pathlib import Path
from typing import Any, cast

import pytest

from lumen_lab.learnsim import s7, s7b
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, split

if os.environ.get("LUMEN_REQUIRE_TORCH"):
    import torch  # noqa: F401

VOCAB = ["[PAD]", "[UNK]", "[CLS]", "[SEP]", ".", *"cache flush stop keys expire logs kept backups run".split(), "zzz"]


def words(text: str) -> int:
    return len(text.split())


def test_windows_keep_every_word_in_order_and_none_is_longer_than_the_room() -> None:
    doc = "one two three. " * 30 + " ".join(f"w{i}" for i in range(25)) + ". last."
    out = s7b.full_windows(doc, 10, words)
    assert " ".join(out).split() == doc.split()
    assert max(map(words, out)) <= 10
    assert out[0] == "one two three. one two three. one two three."


def test_a_word_longer_than_the_room_is_cut_without_losing_characters() -> None:
    doc = "a" * 23 + " end."
    out = s7b.full_windows(doc, 5, len)
    assert "".join(out).replace(" ", "") == doc.replace(" ", "")
    assert max(map(len, out)) <= 5
    assert s7b.full_windows("", 5, len) == [""]


class Scripted:
    def __init__(self) -> None:
        self.seen: list[s7.Pair] = []

    def probabilities(self, pairs: Sequence[s7.Pair], batch: int = 16) -> list[float]:
        self.seen += list(pairs)
        return [0.9 if "zzz" in premise else 0.1 for premise, _ in pairs]


def test_a_claim_scores_the_best_of_all_its_windows() -> None:
    texts = {
        ("a", 0): s7b.Text(("cache", "keys zzz"), "c0"),
        ("a", 1): s7b.Text((), "c1"),
        ("a", 2): s7b.Text(("logs",), "c2"),
    }
    claims = [Claim("a", i, 1, 1, 0.5, 1) for i in range(3)]
    found = s7b.FullLearner.scores(cast(Any, Scripted()), claims, texts)
    assert found == {("a", 0): 0.9, ("a", 1): 0.0, ("a", 2): 0.1}


class FakeCli(LumenCli):
    def __init__(self) -> None:
        self.calls = 0
        self.seen: list[Any] = []

    def calibrate(self, calls: list[dict[str, Any]]) -> list[dict[str, Any]]:
        self.seen += [list(c["stream"]) for c in calls]
        return [{"champion": c["champion"], "queries_used": 0, "rolled_back": False, "alarm": None} for c in calls]

    def fit(self, payload: dict[str, Any]) -> dict[str, Any]:
        return {"decisions": [{"status": "trusted", "supported": i["champion_supported"]} for i in payload["items"]]}

    def cap(self, items: list[dict[str, Any]]) -> dict[str, Any]:
        return {"keep": [True] * len(items)}


class Recording:
    def __init__(self) -> None:
        self.trained: list[list[s7b.Row]] = []

    def reset(self) -> None:
        pass

    def train(self, rows: Sequence[s7b.Row], seed: int) -> None:
        self.trained.append(list(rows))

    def scores(self, claims: Sequence[Claim], texts: dict[s7.Key, s7b.Text]) -> dict[s7.Key, float]:
        return {(c.subset, c.index): random.Random(f"{c.subset}{c.index}{len(self.trained)}").random() for c in claims}


def pool_of(flip_eval: int | None = None) -> dict[str, list[Claim]]:
    rng = random.Random(1)
    pool = {}
    for name in ("a", "b", "c"):
        claims = [Claim(name, i, rng.randrange(2), rng.randrange(2), rng.random(), i // 2) for i in range(80)]
        if flip_eval is not None:
            held = {c.index for c in split({name: claims}, flip_eval)[0].eval}
            claims = [
                Claim(name, c.index, 1 - c.label, c.pred, c.score, c.group) if c.index in held else c for c in claims
            ]
        pool[name] = claims
    return pool


def texts_of(pool: dict[str, list[Claim]]) -> dict[s7.Key, s7b.Text]:
    return {(n, c.index): s7b.Text(("w",), f"{n} {c.index}") for n, claims in pool.items() for c in claims}


def run_fake(pool: dict[str, list[Claim]], seeds: list[int]) -> tuple[Any, ...]:
    cli, learner = FakeCli(), Recording()
    items, summary = s7b.run(pool, cli, learner, texts_of(pool), seeds)
    return items, summary, cli, learner


def test_training_and_calibration_never_see_report_data() -> None:
    pool = pool_of()
    items, _, cli, learner = run_fake(pool, [0])
    collections = split(pool, 0)
    stream = {(c.subset, c.index) for col in collections for c in col.stream}
    used = {(row.claim.split()[0], int(row.claim.split()[1])) for rows in learner.trained for row in rows}
    assert used and used <= stream
    changed, _, other_cli, other = run_fake(pool_of(flip_eval=0), [0])
    assert [i["label"] for i in changed] != [i["label"] for i in items]
    assert other.trained == learner.trained
    assert other_cli.seen == cli.seen
    assert [i["preds"] for i in changed] == [i["preds"] for i in items]


def test_the_item_file_reproduces_the_headline(tmp_path: Path) -> None:
    pool = pool_of()
    items, summary, _, _ = run_fake(pool, [0, 1])
    s7b.save(items, tmp_path / "items.jsonl")
    loaded = s7b.load(tmp_path / "items.jsonl")
    assert loaded == items
    out = s7b.recompute(loaded, [0, 1], list(pool), 1)
    for hypothesis, means in summary["mean_bacc"].items():
        assert out[hypothesis]["mean_bacc"] == pytest.approx(means)
    assert out["h2"]["gain_over_l1_base"] == pytest.approx(
        sum(out["h2"]["per_collection"].values()) / len(out["h2"]["per_collection"])
    )
    assert out["h5"]["collection_seeds"] == 6
    missing = [i for i in loaded if not (i["collection"] == "a" and i["seed"] == 1)]
    short = s7b.recompute(missing, [0, 1], list(pool), 1)
    assert short["h2"]["verdict"] == "inconclusive"
    assert short["h5"]["verdict"] == ("loss" if short["h5"]["collection_seeds_over_cap"]["l1+l3"] else "inconclusive")


def test_the_sign_flip_test_is_exact() -> None:
    assert s7b.sign_flip([1.0] * 11) == {"gain_p": 1 / 2048, "loss_p": 1.0}
    assert s7b.sign_flip([-1.0, -2.0]) == {"gain_p": 1.0, "loss_p": 0.25}


@pytest.mark.parametrize(
    ("gain", "gain_p", "loss_p", "verdict"),
    [
        (1.0, 0.02, 1.0, "win"),
        (0.99, 0.001, 1.0, "tie"),
        (3.0, 0.025, 1.0, "tie"),
        (-1.0, 1.0, 0.02, "loss"),
        (-3.0, 1.0, 0.03, "tie"),
    ],
)
def test_the_h2_decision_rule(gain: float, gain_p: float, loss_p: float, verdict: str) -> None:
    assert s7b.h2_verdict(gain, {"gain_p": gain_p, "loss_p": loss_p}) == verdict


def test_a_run_over_the_memory_limit_cannot_win() -> None:
    items = [
        {
            "hypothesis": h,
            "seed": 0,
            "collection": f"c{n}",
            "index": i,
            "label": i % 2,
            "preds": {a: i % 2 if a == "l1+l3" else 1 for a in s7b.ARMS},
        }
        for h in ("h2", "h5")
        for n in range(11)
        for i in range(4)
    ]
    names = [f"c{n}" for n in range(11)]
    within = s7b.recompute(items, [0], names, s7b.MEMORY_LIMIT)
    over = s7b.recompute(items, [0], names, s7b.MEMORY_LIMIT + 1)
    assert (within["h2"]["verdict"], within["h5"]["verdict"]) == ("win", "win")
    assert (over["h2"]["verdict"], over["h5"]["verdict"]) == ("tie", "tie")


def test_an_h5_loss_is_not_hidden_by_a_missing_cell() -> None:
    items = [
        {
            "hypothesis": h,
            "seed": 0,
            "collection": f"c{n}",
            "index": i,
            "label": 0 if n == 0 else i % 2,
            "preds": {a: 1 if n == 0 else i % 2 for a in s7b.ARMS},
        }
        for h in ("h2", "h5")
        for n in range(11)
        for i in range(4)
    ]
    names = [f"c{n}" for n in range(11)]
    assert s7b.recompute(items, [0], names, 0)["h5"]["verdict"] == "loss"
    safe = [i for i in items if i["collection"] != "c0"]
    assert s7b.recompute(safe, [0], names, 0)["h5"]["verdict"] == "inconclusive"


def test_the_scored_run_starts_from_main_only() -> None:
    text = (Path(__file__).parents[2] / ".github" / "workflows" / "learnsim-linux.yml").read_text(encoding="utf-8")
    job = text[text.index("\n  s7b:\n") :]
    guard = job.index('[ "$GITHUB_REF" = refs/heads/main ]')
    assert guard < job.index("experiments check") < job.index("learnsim s7b")
    assert "if: github.event_name == 'workflow_dispatch' && inputs.s7b" in job


@pytest.fixture
def tiny(tmp_path: Path) -> Path:
    pytest.importorskip("torch")
    tokenizers = pytest.importorskip("tokenizers")
    transformers = pytest.importorskip("transformers")
    import torch

    folder = tmp_path / "base"
    folder.mkdir()
    torch.manual_seed(0)
    config = transformers.DebertaV2Config(
        vocab_size=len(VOCAB),
        hidden_size=32,
        num_hidden_layers=2,
        num_attention_heads=2,
        intermediate_size=64,
        max_position_embeddings=s7b.MAX_TOKENS,
        relative_attention=True,
        position_buckets=8,
        pos_att_type=["p2c", "c2p"],
        type_vocab_size=0,
        pad_token_id=0,
        pooler_hidden_size=32,
        id2label={0: "contradiction", 1: "entailment", 2: "neutral"},
        label2id={"contradiction": 0, "entailment": 1, "neutral": 2},
    )
    transformers.DebertaV2ForSequenceClassification(config).save_pretrained(folder)
    tok = tokenizers.Tokenizer(tokenizers.models.WordLevel({w: i for i, w in enumerate(VOCAB)}, unk_token="[UNK]"))
    tok.pre_tokenizer = tokenizers.pre_tokenizers.Whitespace()
    tok.post_processor = tokenizers.processors.TemplateProcessing(
        single="[CLS] $A [SEP]",
        pair="[CLS] $A [SEP] $B:1 [SEP]:1",
        special_tokens=[("[CLS]", 2), ("[SEP]", 3)],
    )
    tok.save(str(folder / "tokenizer.json"))
    return folder


def test_text_past_the_first_window_reaches_the_model(tiny: Path) -> None:
    learner = s7b.FullLearner(tiny, threads=1)
    doc = "cache flush stop keys. " * 200 + "zzz."
    claim = Claim("a", 0, 1, 1, 0.5, len(doc))
    texts = s7b.texts_for(
        {"a": [claim]},
        {"a": [{"doc": doc, "claim": "logs kept", "label": 1}]},
        {("a", 0): (1, len(doc))},
        learner.base.tokenizer,
    )
    windows = texts[("a", 0)].windows
    assert len(windows) > 1 and "zzz" not in windows[0] and "zzz" in windows[-1]
    seen: list[list[int]] = []

    def record(_: Any, __: Any, kwargs: dict[str, Any]) -> None:
        seen.extend(
            row[mask.bool()].tolist() for row, mask in zip(kwargs["input_ids"], kwargs["attention_mask"], strict=True)
        )

    learner.base.model.deberta.register_forward_pre_hook(record, with_kwargs=True)
    learner.scores([claim], texts)
    assert len(seen) == len(windows)
    assert max(map(len, seen)) <= s7b.MAX_TOKENS
    premises = sum(sum(i not in (2, 3) for i in row) - 2 for row in seen)
    assert premises == 200 * 5 + 2
    assert any(VOCAB.index("zzz") in row for row in seen)


def test_training_uses_the_best_window_and_matches_the_shipped_trainer_on_one_window(tiny: Path) -> None:
    import torch

    from lumen_lab.adapter.data import Example

    rows = [
        s7b.Row((f"{a} {b}",), "logs kept", float(i % 2))
        for i, (a, b) in enumerate([("cache", "flush"), ("stop", "keys"), ("expire", "logs"), ("run", "zzz")] * 5)
    ]
    full = s7b.FullLearner(tiny, threads=1)
    full.train(rows, 3)
    shipped = s7b.FullLearner(tiny, threads=1)
    s7.Learner.train(shipped, [Example(r.windows[0], r.claim, r.label) for r in rows], 3)
    moved = False
    for name, p in full.base.model.named_parameters():
        assert torch.allclose(p, shipped.base.model.get_parameter(name), atol=1e-6), name
        moved = moved or (name.startswith(s7.HEAD) and not torch.equal(p, full.start[name]))
    assert moved
    wide = s7b.Row(("cache", "zzz"), "logs kept", 1.0)
    full.fill([(w, wide.claim) for w in wide.windows])
    chosen = full.best(wide)
    both = full.probabilities([(w, wide.claim) for w in wide.windows])
    assert torch.softmax(chosen, -1)[0, full.base.supported_index].item() == pytest.approx(max(both), abs=1e-6)

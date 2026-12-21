import contextlib
import io
import random
import sys
import tempfile
from functools import partial
from pathlib import Path
from typing import Any

import lean
import worker

SCORE_BOUND = 1e-4
LOGIT_BOUND = 1e-3
LAYER_BOUND = 1e-4
WORDS = (
    "the council measured 4127 river stations before winter while engineers denied that prelvost turbines had failed"
)


def prose(words: int, seed: int) -> str:
    rng = random.Random(seed)
    return " ".join(rng.choice(WORDS.split()) for _ in range(words)) + "."


def hhem() -> None:
    import torch

    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "aggrefact"))
    import run

    built: Any = run.build(["hhem"])["hhem"]
    encoder = built.model.t5.transformer.encoder
    attention = [block.layer[0].SelfAttention for block in encoder.block]
    whole = [own.forward for own in attention]

    seen: list[Any] = []
    built.model.t5.register_forward_hook(lambda _module, _args, out: seen.append(out.logits[0].clone()))

    def score(text: tuple[str, str], cells: int | None) -> tuple[float, Any, int]:
        for own, forward in zip(attention, whole, strict=True):
            own.forward = forward
        if cells is not None:
            lean.blockwise_attention(encoder, cells)
        found = float(built.check(*text).score)
        logits = seen.pop()
        return found, logits, len(logits)

    def worst(cases: list[tuple[int, int | None, int]], blocks: bool = True) -> float:
        gaps, raw, sizes, flips = [], [], [], 0
        for n, (words, left, right) in enumerate(cases):
            text = (prose(words, n), prose(12, 1000 + n))
            (a, before, length), (b, after, _) = score(text, left), score(text, right)
            if (length * length > right) != blocks:
                raise SystemExit(f"{length} tokens do not take the path this case is for")
            gaps.append(abs(a - b))
            raw.append(float((before - after).abs().max()))
            sizes.append(length)
            flips += (a >= run.THRESHOLD) != (b >= run.THRESHOLD)
        print(
            f"lean-check hhem cases={len(cases)} tokens={min(sizes)}-{max(sizes)} blocks={blocks} "
            f"largest_gap={max(gaps):.3g} largest_logit_gap={max(raw):.3g} flips={flips}",
            flush=True,
        )
        if max(gaps) > SCORE_BOUND or max(raw) > LOGIT_BOUND or flips:
            raise SystemExit(f"blockwise attention passed the bound of {SCORE_BOUND} or {LOGIT_BOUND}")
        return max(*gaps, *raw)

    if worst([(words, None, lean.CELLS) for words in (5, 60, 400, 900)], blocks=False) != 0.0:
        raise SystemExit("an item within one block no longer takes the original path")
    worst([(words, None, cells) for words in (40, 200, 700) for cells in (2**6, 2**9, 2**12)])
    worst([(words, None, lean.CELLS) for words in (1800, 2400, 3200)])
    worst([(9000, lean.CELLS, lean.CELLS // 3)])

    def layer(length: int, cells: int, padded: int) -> float:
        own, forward = attention[0], whole[0]
        hidden = torch.randn(1, length, own.d_model, generator=torch.Generator().manual_seed(length)) / 2
        mask = torch.zeros(1, 1, 1, length)
        mask[..., length - padded :] = torch.finfo(mask.dtype).min
        with torch.no_grad():
            before = forward(hidden, mask=mask, query_length=length)[0]
            after = lean.attend(own, own, forward, cells, hidden, mask=mask)[0]
        return float((before - after).abs().max() / before.abs().max())

    cases = [(length, cells, padded) for length in (150, 400, 2100) for cells in (2**8, 2**14) for padded in (0, 9)]
    gaps = {case: layer(*case) for case in cases}
    largest = max(gaps.values())
    print(f"lean-check hhem layer cases={len(cases)} largest_relative_gap={largest:.3g}", flush=True)
    if largest > LAYER_BOUND:
        raise SystemExit(f"blockwise attention passed the relative layer bound of {LAYER_BOUND}")
    text = (prose(700, 7), prose(12, 8))
    reference = score(text, None)[0]
    with torch.no_grad():
        attention[0].relative_attention_bias.weight.copy_(attention[0].relative_attention_bias.weight.roll(1, 0))
    shifted = abs(score(text, 2**12)[0] - reference)
    print(f"lean-check hhem control: shifted position buckets move the score, {shifted > SCORE_BOUND}", flush=True)
    if shifted <= SCORE_BOUND:
        raise SystemExit("the check cannot see a wrong position bias")


def rows(n: int, positive: float) -> list[dict[str, Any]]:
    rng = random.Random(n)
    return [
        {"premise": prose(rng.randint(5, 400), i), "claim": prose(9, i + n), "label": float(rng.random() < positive)}
        for i in range(n)
    ]


def setfit() -> None:
    import torch
    from datasets import Dataset
    from setfit.sampler import ContrastiveDataset

    for n, positive, iterations in ((400, 0.6, 20), (61, 0.9, 20), (12, 0.2, 20), (150, 0.5, 3)):
        train = rows(n, positive)
        texts = [f"{r['premise']} [SEP] {r['claim']}" for r in train]
        labels = [int(r["label"]) for r in train]
        original = Dataset.from_list(list(ContrastiveDataset(texts, labels, False, iterations)))
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
            streamed = lean.pair_dataset(texts, labels, iterations, folder)
            same = original.features == streamed.features and original.to_dict() == streamed.to_dict()
        print(f"lean-check setfit n={n} pairs={len(original)} identical={same}", flush=True)
        if not same:
            raise SystemExit("the streamed pairs differ from SetFit's")
    train, fresh = rows(48, 0.5), [f"{r['premise']} [SEP] {r['claim']}" for r in rows(40, 0.5)]
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder, contextlib.redirect_stdout(io.StringIO()):
        models = [
            worker.setfit(train, 4, 0),
            worker.setfit(train, 4, 0, partial(lean.streamed, folder=folder)),
        ]
        untrained = worker.setfit(train, 1, 0)
    states = [m.model_body.state_dict() for m in (*models, untrained)]
    body = all(torch.equal(states[0][k], states[1][k]) for k in states[0])
    moved = any(not torch.equal(states[0][k], states[2][k]) for k in states[0])
    heads = [(m.model_head.coef_.tolist(), m.model_head.intercept_.tolist()) for m in models]
    preds = [[int(p) for p in m.predict(fresh)] for m in models]
    print(f"lean-check setfit body={body} head={heads[0] == heads[1]} preds={preds[0] == preds[1]} control={moved}")
    if not (body and heads[0] == heads[1] and preds[0] == preds[1]):
        raise SystemExit("training on the streamed pairs gave another model")
    if not moved:
        raise SystemExit("the check cannot see a different training run")


if __name__ == "__main__":
    {"hhem": hhem, "setfit": setfit}[sys.argv[1]]()

from functools import partial
from typing import Any

CELLS = 2**22


def attend(own: Any, relative: Any, whole: Any, cells: int, hidden: Any, mask: Any = None, **rest: Any) -> Any:
    import torch

    batch, length = hidden.shape[:2]
    unusual = rest.get("layer_head_mask") is not None or rest.get("output_attentions") or rest.get("use_cache")
    if length * length <= cells or unusual or own.training or own.pruned_heads:
        return whole(hidden, mask=mask, **rest)
    query, key, value = (
        part(hidden).view(batch, -1, own.n_heads, own.key_value_proj_dim).transpose(1, 2)
        for part in (own.q, own.k, own.v)
    )
    offsets = torch.arange(1 - length, length, dtype=torch.long, device=hidden.device)
    buckets = relative._relative_position_bucket(
        offsets,
        bidirectional=True,
        num_buckets=relative.relative_attention_num_buckets,
        max_distance=relative.relative_attention_max_distance,
    )
    windows = relative.relative_attention_bias(buckets).transpose(0, 1).unfold(1, length, 1)
    attended = torch.empty_like(query)
    rows = max(1, cells // length)
    for start in range(0, length, rows):
        stop = min(length, start + rows)
        scores = torch.matmul(query[:, :, start:stop], key.transpose(3, 2))
        bias = windows[:, length - 1 - torch.arange(start, stop, device=hidden.device)].unsqueeze(0)
        if mask is not None:
            bias = bias + mask[:, :, :, :length]
        scores += bias
        weights = torch.nn.functional.softmax(scores.float(), dim=-1).type_as(scores)
        attended[:, :, start:stop] = torch.matmul(weights, value)
    joined = attended.transpose(1, 2).contiguous().view(batch, -1, own.inner_dim)
    return own.o(joined), None, None


def blockwise_attention(encoder: Any, cells: int = CELLS) -> None:
    relative = encoder.block[0].layer[0].SelfAttention
    for block in encoder.block:
        own = block.layer[0].SelfAttention
        own.forward = partial(attend, own, relative, own.forward, cells)


def pair_indexes(labels: list[int], iterations: int) -> tuple[Any, Any, Any]:
    import numpy

    truth = numpy.asarray(labels)
    need = iterations * len(truth)
    first, second = numpy.triu_indices(len(truth))
    order = numpy.random.RandomState(seed=42).permutation(len(first))
    same = (truth[first] == truth[second])[order]
    chosen = numpy.empty(2 * need, dtype=numpy.int64)
    for offset, wanted in enumerate((True, False)):
        found = order[numpy.flatnonzero(same == wanted)[:need]]
        if len(found) == 0:
            raise IndexError(f"no {'positive' if wanted else 'negative'} pair to train on")
        chosen[offset::2] = found[numpy.arange(need) % len(found)]
    return first[chosen], second[chosen], truth[first[chosen]] == truth[second[chosen]]


def pair_dataset(texts: list[str], labels: list[int], iterations: int, folder: str) -> Any:
    from datasets import Dataset

    def rows() -> Any:
        for a, b, same in zip(*pair_indexes(labels, iterations), strict=True):
            yield {"sentence_1": texts[a], "sentence_2": texts[b], "label": 1.0 if same else 0.0}

    return Dataset.from_generator(rows, cache_dir=folder)


def streamed(trainer: Any, folder: str) -> Any:
    from sentence_transformers import losses

    class Streamed(trainer):
        def get_dataset(self, x: Any, y: Any, args: Any, max_pairs: int = -1) -> Any:
            plain = args.loss is losses.CosineSimilarityLoss and not self.model.multi_target_strategy
            if not plain or max_pairs != -1 or not args.num_iterations:
                raise ValueError("the streamed pairs cover SetFit's default loss with a fixed number of iterations")
            return pair_dataset(list(x), list(y), args.num_iterations, folder), args.loss(self.model.model_body)

    return Streamed

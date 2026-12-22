from __future__ import annotations

import re
import time
from collections.abc import Callable, Collection, Iterable, Sequence
from concurrent.futures import ProcessPoolExecutor
from multiprocessing import get_context
from pathlib import Path
from typing import Any

QUANTISED_OPS = ("MatMul", "Gather")
LAYER = re.compile(r"/layer\.\d+/")


def group_of(node: str) -> str:
    return LAYER.sub("/layer/", node).rsplit("/", 1)[0]


def weighted_nodes(path: Path) -> list[str]:
    import onnx

    model = onnx.load(str(path), load_external_data=False)
    weights = {i.name for i in model.graph.initializer}
    position = {"MatMul": 1, "Gather": 0}
    return [
        node.name
        for node in model.graph.node
        if node.op_type in position
        and len(node.input) > position[node.op_type]
        and node.input[position[node.op_type]] in weights
    ]


def unit_of(node: str) -> str:
    return node.rsplit("/", 1)[0]


def groups(nodes: Iterable[str], key: Callable[[str], str] = group_of) -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    for name in nodes:
        out.setdefault(key(name), []).append(name)
    return dict(sorted(out.items()))


def kept(nodes: Iterable[str], keep: Collection[str], key: Callable[[str], str] = group_of) -> list[str]:
    return [n for n in nodes if key(n) in keep]


def quantise(
    source: Path,
    dest: Path,
    exclude: Sequence[str] = (),
    only: Sequence[str] | None = None,
    reduce_range: bool = False,
    gather: bool = True,
) -> None:
    from onnxruntime.quantization import QuantType, quantize_dynamic

    quantize_dynamic(
        str(source),
        str(dest),
        per_channel=True,
        reduce_range=reduce_range,
        weight_type=QuantType.QInt8,
        op_types_to_quantize=list(QUANTISED_OPS if gather else ("MatMul",)),
        nodes_to_exclude=list(exclude),
        nodes_to_quantize=list(only) if only is not None else None,
    )


def blockwise(
    source: Path,
    dest: Path,
    block: int = 32,
    accuracy: int | None = 4,
    gather: bool = False,
    exclude: Sequence[str] = (),
) -> None:
    import onnx
    from onnxruntime.quantization.matmul_nbits_quantizer import MatMulNBitsQuantizer

    quantiser = MatMulNBitsQuantizer(
        onnx.load(str(source)),
        bits=8,
        block_size=block,
        is_symmetric=True,
        accuracy_level=accuracy,
        nodes_to_exclude=list(exclude),
    )
    quantiser.process()
    if not gather:
        quantiser.model.save_model_to_file(str(dest), False)
        return
    staged = dest.with_suffix(".staged.onnx")
    quantiser.model.save_model_to_file(str(staged), False)
    try:
        quantise(staged, dest, only=[n for n in weighted_nodes(staged) if n not in matmul_nodes(staged)])
    finally:
        staged.unlink(missing_ok=True)


def tables(source: Path, dest: Path, cell: int | None = None) -> None:
    import numpy as np
    import onnx
    from onnx import helper, numpy_helper

    model = onnx.load(str(source))
    graph = model.graph
    weights = {i.name: i for i in graph.initializer}
    nodes: list[Any] = []
    replaced: set[str] = set()
    for node in graph.node:
        name = node.input[0] if node.op_type == "Gather" else ""
        found = weights.get(name)
        if not found or found.data_type != onnx.TensorProto.FLOAT or len(found.dims) != 2 or found.dims[1] < 2:
            nodes.append(node)
            continue
        if any(a.name == "axis" and a.i != 0 for a in node.attribute):
            raise ValueError(f"{node.name} does not look up rows")
        table = numpy_helper.to_array(found)
        shape = (len(table), -1, cell) if cell else table.shape
        cells = table.reshape(shape)
        scale = np.abs(cells).max(axis=-1, keepdims=True) / 127
        scale[scale == 0] = 1
        base, ids, out = f"{name}_rows", node.input[1], node.output[0]
        whole = np.clip(np.rint(cells / scale), -127, 127).astype(np.int8)
        stored = {f"{base}_int8": whole, f"{base}_scale": scale.astype(np.float32)}
        nodes += [
            helper.make_node("Gather", [f"{base}_int8", ids], [f"{base}_picked"], name=f"{base}/picked"),
            helper.make_node("Gather", [f"{base}_scale", ids], [f"{base}_step"], name=f"{base}/step"),
            helper.make_node(
                "Cast", [f"{base}_picked"], [f"{base}_float"], name=f"{base}/float", to=onnx.TensorProto.FLOAT
            ),
        ]
        if cell:
            stored[f"{base}_shape"] = np.array([0, 0, -1], dtype=np.int64)
            nodes += [
                helper.make_node("Mul", [f"{base}_float", f"{base}_step"], [f"{base}_cells"], name=f"{base}/cells"),
                helper.make_node("Reshape", [f"{base}_cells", f"{base}_shape"], [out], name=f"{base}/joined"),
            ]
        else:
            nodes.append(helper.make_node("Mul", [f"{base}_float", f"{base}_step"], [out], name=f"{base}/values"))
        graph.initializer.extend(numpy_helper.from_array(v, k) for k, v in stored.items())
        replaced.add(name)
    if not replaced:
        raise ValueError("no embedding table to convert")
    used = {i for n in nodes for i in n.input}
    left = [i for i in graph.initializer if i.name not in replaced or i.name in used]
    del graph.node[:], graph.initializer[:]
    graph.node.extend(nodes)
    graph.initializer.extend(left)
    onnx.save(model, str(dest))


def matmul_nodes(path: Path) -> set[str]:
    import onnx

    return {n.name for n in onnx.load(str(path), load_external_data=False).graph.node if n.op_type == "MatMul"}


def gap(fp32: Sequence[float], other: Sequence[float]) -> float:
    return max(abs(a - b) for a, b in zip(fp32, other, strict=True))


def timed(probabilities: Callable[[Path], list[float]], path: Path) -> tuple[list[float], float]:
    started = time.perf_counter()
    values = probabilities(path)
    return values, time.perf_counter() - started


def greedy(
    nodes: Sequence[str],
    measure: Callable[[Sequence[str]], float],
    limit: float,
    candidates: Sequence[str],
) -> list[dict[str, Any]]:
    keep: list[str] = []
    steps: list[dict[str, Any]] = [{"keep_fp32": [], "max_gap": measure([])}]
    left = list(candidates)
    while steps[-1]["max_gap"] > limit and left:
        tried = {g: measure(kept(nodes, {*keep, g})) for g in left}
        best = min(tried, key=lambda g: tried[g])
        keep.append(best)
        left.remove(best)
        steps.append({"keep_fp32": list(keep), "max_gap": tried[best], "tried": tried})
    return steps


def in_child(task: Callable[..., Any], *args: Any) -> tuple[Any, int]:
    with ProcessPoolExecutor(max_workers=1, mp_context=get_context("spawn")) as pool:
        result: tuple[Any, int] = pool.submit(measured, task, *args).result()
        return result


def measured(task: Callable[..., Any], *args: Any) -> tuple[Any, int]:
    from lumen_lab.adapter.train import peak_rss

    return task(*args), peak_rss()


def ranked(
    nodes: Sequence[str],
    measure: Callable[[Sequence[str]], float],
    limit: float,
    key: Callable[[str], str] = unit_of,
) -> dict[str, Any]:
    units = list(groups(nodes, key))
    alone = {u: measure(kept(nodes, {u}, key)) for u in units}
    order = sorted(units, key=lambda u: (alone[u], u))
    steps: list[dict[str, Any]] = []
    for i in range(1, len(order) + 1):
        steps.append({"keep_fp32": order[:i], "max_gap": measure(kept(nodes, set(order[:i]), key))})
        if steps[-1]["max_gap"] <= limit:
            break
    return {"alone": alone, "order": order, "steps": steps}

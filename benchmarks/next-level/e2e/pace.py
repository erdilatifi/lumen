import argparse
import hashlib
import json
import statistics
import time
from pathlib import Path

import numpy
import onnxruntime

MODEL = "nli-deberta-v3-xsmall"
SHA256 = "3fac2500c45c75af42c7711de0d1b93d59577456100208be0dc1f9e8811946b6"
THREADS = 2
PAIRS = 8
TOKENS = 192
WARM = 10
ROUNDS = 60


def weights(models):
    for path in sorted((models / MODEL).glob("*.onnx")):
        if hashlib.sha256(path.read_bytes()).hexdigest() == SHA256:
            return path
    raise SystemExit(f"{models / MODEL} does not hold the pinned reference model")


def measure(path):
    options = onnxruntime.SessionOptions()
    options.intra_op_num_threads = THREADS
    options.inter_op_num_threads = 1
    session = onnxruntime.InferenceSession(str(path), options, providers=["CPUExecutionProvider"])
    ids = numpy.arange(PAIRS * TOKENS, dtype=numpy.int64).reshape(PAIRS, TOKENS) % 20000 + 1000
    known = {
        "input_ids": ids,
        "attention_mask": numpy.ones_like(ids),
        "token_type_ids": numpy.zeros_like(ids),
    }
    feed = {i.name: known[i.name] for i in session.get_inputs()}
    times = []
    for _ in range(WARM + ROUNDS):
        started = time.perf_counter()
        session.run(None, feed)
        times.append((time.perf_counter() - started) * 1000)
    return round(statistics.median(times[WARM:]), 2)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--models", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    pace = {"model": MODEL, "threads": THREADS, "median_ms": measure(weights(args.models))}
    args.out.write_text(json.dumps(pace) + "\n")
    print(json.dumps(pace), flush=True)


if __name__ == "__main__":
    main()

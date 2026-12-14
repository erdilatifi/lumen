# lumen-verify

Check each sentence of an answer against the passages it was written from, from Python, with no server, and with no network once the verifier model is on disk.

```python
from lumen_verify import check

report = check(
    "The cache is flushed when the server stops.",
    ["The cache is flushed when the server stops."],
)
print(report["status"])
```

`passages` is a list of strings (ids `p1`, `p2`, ...) or of `{"id", "text"}` dicts. The report is the `lumen-verify/0.1` report as a dict.

The first `check()` starts one `lumen verify --stdio` process over pipes and later calls reuse it. It opens no port. It exits when your Python process ends. Each Python process holds its own verifier model, a peak of 455 to 489 MB with the default `nli-deberta-v3-xsmall` on long passages (`benchmarks/results/verify-baseline.md`); two processes hold two.

## Install

```sh
pip install lumen-verify
```

Python 3.9 or newer, with no dependencies. The wheels for Linux x86_64 and aarch64 (glibc 2.39 or newer), macOS arm64 and Windows x86_64 carry the `lumen` binary and its `configs/`; the sdist carries neither. There is no musl (Alpine) wheel: ONNX Runtime publishes no prebuilt library for it.

## The verifier model

If the model is not on disk, the first `check()` downloads it from Hugging Face, checks every file against a SHA-256 pinned in the binary, prints progress on stderr and then answers. With `assurance="high"` the second model is fetched the same way. The download does not count against `timeout`.

`check(..., offline=True)` or `LUMEN_OFFLINE=1` forbids the download; a missing model then raises `VerifyError` naming the `pull` command. The adapters and the pytest plugin follow `LUMEN_OFFLINE`. For an air-gapped install, run `python -m lumen_verify pull nli-deberta-v3-xsmall` on a machine with a network and copy the models folder (`~/.cache/lumen/models`, or `LUMEN_MODELS_DIR`) across.

The `lumen` binary is found at `lumen_verify/bin/lumen` inside the package, else at `LUMEN_BIN`, else on `PATH`. `python -m lumen_verify` passes any arguments to that binary.

| Exception | When |
| --- | --- |
| `LumenNotFound` | No binary in any of the three places. |
| `SidecarTimeout` | No answer within `timeout` seconds; the first call's timeout covers the model load. |
| `SidecarFailed` | The process died, was restarted once, and died again; the message holds its last 20 stderr lines. |
| `VerifyError` | The request was refused, or the model is missing and was not or could not be downloaded; `kind` and `message` say why. |

## Integrations

Install an extra for the framework you use: `lumen-verify[langchain]`, `[llamaindex]`, `[haystack]`, `[ragas]` or `[deepeval]`. `langchain`, `llamaindex`, `haystack` and `deepeval` need Python 3.10 or newer; on 3.9 those four extras install nothing. LangChain 1.x and Haystack 3.x require 3.10, and `llama-index-core` (through `banks`) and `deepeval` fail to import on 3.9. `ragas` works on 3.9. The package also registers a pytest plugin with an `assert_grounded` fixture, and `from lumen_verify import assert_grounded, ground` works without pytest. Examples and what each adapter was tested against are in the book page `docs/book/src/integrations.md`.

# lumen-verify

Check each sentence of an answer against the passages it was written from, from Python, with no server and no network.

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

The `lumen` binary is found at `lumen_verify/bin/lumen` inside the package, else at `LUMEN_BIN`, else on `PATH`. Download the verifier once with `python -m lumen_verify pull nli-deberta-v3-xsmall`; `python -m lumen_verify` passes any arguments to that binary. The platform wheels carry the binary and its `configs/`; the sdist carries neither.

| Exception | When |
| --- | --- |
| `LumenNotFound` | No binary in any of the three places. |
| `SidecarTimeout` | No answer within `timeout` seconds; the first call's timeout covers the model load. |
| `SidecarFailed` | The process died, was restarted once, and died again; the message holds its last 20 stderr lines. |
| `VerifyError` | The request was refused; `kind` and `message` say why. The process keeps running. |

## Integrations

Install an extra for the framework you use: `lumen-verify[langchain]`, `[llamaindex]`, `[haystack]`, `[ragas]` or `[deepeval]`. The package also registers a pytest plugin with an `assert_grounded` fixture, and `from lumen_verify import assert_grounded, ground` works without pytest. Examples and what each adapter was tested against are in the book page `docs/book/src/integrations.md`.

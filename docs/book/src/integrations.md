# Integrations

`lumen-verify` plugs into pytest and into the common RAG and evaluation libraries. Every adapter calls the same `lumen_verify.ground()` function, so a verdict is the same in all of them: each answer sentence is checked against the passages, and anything that is not `supported` fails. A sentence the verifier abstains on (`uncertain`) fails too unless you pass `allow_uncertain=True`.

The core install has no dependencies. Each adapter is an extra that pulls in only its framework, at the version range below:

| Extra | Import | Framework range |
| --- | --- | --- |
| (none) | `lumen_verify` and the pytest plugin | pytest 8 or later |
| `lumen-verify[langchain]` | `lumen_verify.langchain` | `langchain-core` 1.9.1 to 1.x; 1.7 or later on Python 3.10; needs 3.10 |
| `lumen-verify[llamaindex]` | `lumen_verify.llamaindex` | `llama-index-core` 0.14.26 to 0.14.x; 0.14.16 or later on Python 3.10; needs 3.10 |
| `lumen-verify[haystack]` | `lumen_verify.haystack` | `haystack-ai` 3.5.0 to 3.x; 3.0 or later on Python 3.10; needs 3.10 |
| `lumen-verify[ragas]` | `lumen_verify.ragas` | `ragas` 0.4.4 to 0.4.x |
| `lumen-verify[deepeval]` | `lumen_verify.deepeval` | `deepeval` 4.3.7 to 4.x; needs 3.10 |

The exact versions CI runs are in `sdk/python/uv.lock`. The floors below Python 3.11 are lower because each upstream raised its own Python floor in later releases; `llama-index-core` (through `banks`) and `deepeval` also fail to import on Python 3.9. Each extra is installed from the built wheel and tested on its own in CI on each Python version it supports out of 3.9, 3.10, 3.11 and 3.13, on x86_64 and aarch64 Linux, with the real verifier on its `lexical` backend and no network and no LLM. The framework objects are real and nothing is mocked except the verifier in the unit tests that use a canned report. The examples below are executed by `sdk/python/tests/test_docs_examples.py`.

## pytest

Installing the package registers a `pytest11` plugin. It gives you the `assert_grounded` fixture; the same function is importable as `from lumen_verify import assert_grounded`.

```python
PASSAGE = "The cache is flushed when the server stops."


def test_a_grounded_answer(assert_grounded):
    assert_grounded(PASSAGE, [PASSAGE])


def test_an_ungrounded_answer_names_the_sentence(assert_grounded):
    try:
        assert_grounded("The moon is made of cheese.", [PASSAGE])
    except AssertionError as failure:
        assert "sentence 1 [unsupported]" in str(failure)
        assert "The moon is made of cheese." in str(failure)
    else:
        raise AssertionError("an ungrounded answer must fail")
```

A failure reads:

```text
1 of 2 sentences are not grounded in the passages (status: partial)
sentence 2 [unsupported] score 0.333: "The engine was written in 1999."
    reasons: no_entailing_passage
```

An abstention shows `[abstained]` with its reasons (for example `low_margin`) and the closest passages. Options: `question`, `assurance`, `allow_uncertain`, `min_score` (also fail supported sentences scoring below it) and `timeout`. The call returns a `Grounding` with `grounded`, `score`, `status`, `sentences`, `failures` and the raw `report`.

## LangChain

`GroundingCheck` is a LangChain `Runnable`. Its input is a dict with `answer` and `documents` (or `context`): a list of `Document` objects or strings, and optionally `question`. It returns the input plus `grounding` and `grounded`; with `raise_on_ungrounded=True` it raises `UngroundedAnswer` instead. It composes with `|` and supports `batch`. To check a whole chat model through the verifying proxy instead, see [LangChain](langchain.md).

```python
from langchain_core.documents import Document
from langchain_core.runnables import RunnableLambda

from lumen_verify.langchain import GroundingCheck

docs = [Document(page_content="The cache is flushed when the server stops.", id="notes")]
chain = RunnableLambda(lambda answer: {"answer": answer, "documents": docs}) | GroundingCheck()

good = chain.invoke("The cache is flushed when the server stops.")
bad = chain.invoke("The moon is made of cheese.")
assert good["grounded"] and not bad["grounded"]
print(bad["grounding"].explain())
```

## LlamaIndex

`GroundingEvaluator` is a LlamaIndex `BaseEvaluator`. `passing` is true when every sentence is grounded, `score` is the share of grounded sentences and `feedback` names the failing ones. It runs the verifier in a worker thread under `aevaluate`.

```python
from lumen_verify.llamaindex import GroundingEvaluator

evaluator = GroundingEvaluator()
contexts = ["The cache is flushed when the server stops."]

ok = evaluator.evaluate(query="When?", response=contexts[0], contexts=contexts)
bad = evaluator.evaluate(query="When?", response="The moon is made of cheese.", contexts=contexts)
assert ok.passing and not bad.passing
print(bad.feedback)
```

## Haystack

`GroundingChecker` is a Haystack component with inputs `answer`, `documents` and `query`, and outputs `grounded`, `score`, `status`, `failures` and `report`.

```python
from haystack import Document, Pipeline

from lumen_verify.haystack import GroundingChecker

pipeline = Pipeline()
pipeline.add_component("ground", GroundingChecker())
documents = [Document(content="The cache is flushed when the server stops.")]

out = pipeline.run({"ground": {"answer": "The moon is made of cheese.", "documents": documents}})
assert out["ground"]["grounded"] is False
print(out["ground"]["failures"])
```

## Ragas

`LumenGrounding` is a Ragas single-turn metric. It needs `user_input`, `response` and `retrieved_contexts`, uses no LLM and returns the share of grounded sentences. Ragas sends anonymous usage events unless `RAGAS_DO_NOT_TRACK=true`; the tests set it.

```python
from ragas.dataset_schema import SingleTurnSample

from lumen_verify.ragas import LumenGrounding

sample = SingleTurnSample(
    user_input="When is the cache flushed?",
    response="The moon is made of cheese.",
    retrieved_contexts=["The cache is flushed when the server stops."],
)
assert LumenGrounding().single_turn_score(sample) == 0.0
```

## DeepEval

`LumenGroundingMetric` is a DeepEval `BaseMetric`. The score is the share of grounded sentences, `threshold` (default 1.0) decides success, and `reason` lists the failing sentences. It reads `retrieval_context` (or `context`). DeepEval collects telemetry unless `DEEPEVAL_TELEMETRY_OPT_OUT=YES`; the tests set it.

```python
from deepeval.test_case import LLMTestCase

from lumen_verify.deepeval import LumenGroundingMetric

case = LLMTestCase(
    input="When is the cache flushed?",
    actual_output="The cache is flushed when the server stops.",
    retrieval_context=["The cache is flushed when the server stops."],
)
metric = LumenGroundingMetric()
assert metric.measure(case) == 1.0 and metric.is_successful()
```

## What these adapters do not do

They check an answer you already have against passages you already have. They do not retrieve, generate or call a model other than the verifier. Each `check` starts one verifier process per Python process; see the [Python package](paths/python.md) for its memory use. The score is a share of sentences, not a calibrated probability.

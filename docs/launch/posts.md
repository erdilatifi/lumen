# Launch posts

**DRAFT. Not posted.** These replace `show-hn.md` and `short.md`.

## Before posting

- Release first: the speed figure below was measured on `main`, and the published package predates that change.
- Replace every `{{AGGREFACT_RESULT}}` with the benchmark result and its ledger link, whatever the result is. If it is not merged, delete the line.
- If the project is renamed, change the name and links.
- Turn the Markdown links into plain URLs where a site does not render them, and keep the label type beside each number.
- Add the demo link if the Space is running.
- From `python/`, run `uv run lumen-lab check-claims`.

## Show HN

Title: Show HN: Lumen – check each sentence of an LLM answer against its sources, on CPU

I built `lumen-verify` to find the sentences in an answer that the given documents do not support. A small NLI model runs locally through ONNX; no LLM judges the answer. Each sentence gets a verdict and the passage text behind it.

`pip install lumen-verify`. Code, Apache-2.0: https://github.com/erdilatifi/lumen

It is far from reliable, so here is what was measured:

- Sentence AUROC is 0.720 for the default model on a registered RAGTruth QA sample (human-labelled; [claim 38](../claims-ledger.md#claim-38)).
- It catches 7 of 15 one-word swaps and 15 of 20 negations (model-judged; [claim 14](../claims-ledger.md#claim-14)).
- A pre-registered certification target was missed: 1 error in 50 released answers gives an upper bound of 0.0914, above the 5% target (human-labelled; [claim 58](../claims-ledger.md#claim-58)).

LLM-AggreFact: {{AGGREFACT_RESULT}}

Every number links to a ledger row with its source file and known problems. I would like to hear where the method is wrong.

## r/LocalLLaMA

Title: A local sentence-level grounding check for RAG answers (small ONNX model, CPU, no LLM judge)

`lumen-verify` takes an answer and its passages and marks each sentence supported, partial, unsupported, contradicted or uncertain. It also runs as an OpenAI-compatible proxy, so it can sit in front of a local server.

- Speed with the default model: 6.0 sentences per second on one-claim requests on a 4-core GitHub runner (measured; [claim 80](../claims-ledger.md#claim-80)). That is slow for large batches.
- Sentence AUROC 0.720 on a RAGTruth QA sample (human-labelled; [claim 38](../claims-ledger.md#claim-38)).
- It catches 7 of 15 one-word swaps (model-judged; [claim 14](../claims-ledger.md#claim-14)). Do not treat it as a guarantee.

LLM-AggreFact: {{AGGREFACT_RESULT}}

Code: https://github.com/erdilatifi/lumen

## r/MachineLearning

Title: [P] Sentence-level grounding verification with a small NLI model, with pre-registered targets (two missed)

The project checks each sentence of a retrieval-augmented answer against its passages. What may interest this subreddit is the evaluation: targets registered before the data was read, a ledger row for every public number, and misses reported as misses.

- Sentence AUROC 0.720 for the default backend on the registered RAGTruth QA fit sample; no candidate replaced it under the registered rule (human-labelled; [claim 38](../claims-ledger.md#claim-38), [claim 42](../claims-ledger.md#claim-42)).
- Agreement with one labeller is κ 0.51 over three classes and 0.81 for supported against not, on raw labels (human-labelled; [claim 4](../claims-ledger.md#claim-4)).
- Missed: exact-quote mode released 13 of 70 quotes with context errors (constructed; [claim 29](../claims-ledger.md#claim-29)).
- Missed: certification's upper bound was 0.0914 against a 5% target (human-labelled; [claim 58](../claims-ledger.md#claim-58)).

LLM-AggreFact: {{AGGREFACT_RESULT}}

Method: https://github.com/erdilatifi/lumen/blob/main/docs/method/paper.md. Criticism of the protocol is welcome, and so is a second independent labeller.

## X / Bluesky

Post:

`lumen-verify` marks the sentences in an LLM answer that your documents do not support. Small model, runs on your CPU, Apache-2.0. It makes mistakes, and the measured ones are published. https://github.com/erdilatifi/lumen

Reply:

It catches 7 of 15 one-word swaps and 15 of 20 negations (model-judged; [claim 14](../claims-ledger.md#claim-14)).

Second reply:

LLM-AggreFact: {{AGGREFACT_RESULT}}

## LinkedIn

Retrieval-augmented answers often mix sentences the documents back with sentences they do not. I have published `lumen-verify`, which checks each sentence against its passages on your own machine, so the text does not leave it.

On a registered RAGTruth QA sample its default model reaches a sentence AUROC of 0.720 (human-labelled; [claim 38](../claims-ledger.md#claim-38)). That is useful for flagging sentences to review, not for approving them unread.

LLM-AggreFact: {{AGGREFACT_RESULT}}

The code is Apache-2.0, and every published number links to its evidence: https://github.com/erdilatifi/lumen

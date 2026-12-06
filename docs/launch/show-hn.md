# Show HN draft

**DRAFT. Not posted.**

## Title

Show HN: Lumen – checks each sentence of a RAG answer against its passages

## Text

Lumen is a self-hosted tool that reads an answer sentence by sentence and checks each sentence against the passages it cites. Each sentence gets a verdict (supported, partial, unsupported, contradicted, uncertain) and the passage span that backs it. When the evidence is weak, it says "not found" instead of answering.

It is one Rust binary with SQLite and small CPU models. You can use it four ways: the `lumen verify` command, an OpenAI-compatible proxy that checks answers on the way back, a Python package, or a GitHub Action.

What we measured, with the label type of each number:

- The default verifier, `nli-deberta-v3-xsmall`, reaches a sentence AUROC of 0.720 on a registered RAGTruth QA sample, and no candidate backend beat it under the registered default-backend rule (human-labelled; [claim 38](../claims-ledger.md#claim-38)).
- Against one person's labels, agreement is κ 0.51 over three classes and 0.81 for supported vs not (human-labelled, one labeller; [claim 4](../claims-ledger.md#claim-4)).
- Two pre-registered targets were missed. Exact-quote mode released 13 of 70 quotes with context errors (constructed; [claim 29](../claims-ledger.md#claim-29)). Certification released 50 of 360 answers with 1 error, and the upper bound 0.0914 is above the 5% target (human-labelled; [claim 58](../claims-ledger.md#claim-58)).

Every public number is a row in a claims ledger with its source file and label type, and CI fails when the README states a number without a ledger row. The method write-up regenerates its tables from committed data.

Licence: Apache-2.0. The default relevance cross-encoder, `ms-marco-minilm-l6`, was trained on MS MARCO, whose terms allow non-commercial research use only; for commercial use, remove `verify.relevance_min` from the pipeline and the model never runs. Feedback on the method is most welcome.

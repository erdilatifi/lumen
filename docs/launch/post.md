# Announcement draft

**DRAFT. Not posted.**

## Lumen: sentence-level evidence checks for retrieval-augmented answers

A retrieval-augmented answer is written from passages, but a reader cannot tell which sentences the passages back. Lumen splits the answer into sentences, checks each one against the passages with a small local model, and links each verdict to the span that supports it. When evidence is weak, it abstains.

### Ways to use it

- `lumen verify` on the command line, with exit codes for scripts.
- A proxy in front of any OpenAI-compatible endpoint, which adds the report to each response.
- The `lumen-verify` Python package.
- A GitHub Action that checks answers in CI.

Three assurance presets trade coverage for strictness: `standard`, `high` and `exact`.

### What the evaluation found

- Sentence AUROC 0.720 for the default verifier on the registered RAGTruth QA fit sample (human-labelled; [claim 38](../claims-ledger.md#claim-38)).
- κ 0.51 over three classes and 0.81 supported vs not against labels from one person (human-labelled; [claim 4](../claims-ledger.md#claim-4)).
- The citation re-check agrees with the constructed verdict on 2,511 of 2,511 scored spans (constructed; [claim 69](../claims-ledger.md#claim-69)).
- Target T10 for exact quotes was missed: 13 of 70 released quotes were context errors (constructed; [claim 29](../claims-ledger.md#claim-29)).
- Target T9 for certification was missed: 1 error in 50 released answers, upper bound 0.0914 (human-labelled; [claim 58](../claims-ledger.md#claim-58)).

The [method write-up](../method/paper.md) gives the protocol, the frozen splits and the threats to validity. Its tables are regenerated from committed result files, and a test fails when they drift.

### Try it

The [user guide](https://erdilatifi.github.io/lumen/) has a quickstart for each path.

---
title: lumen-verify
colorFrom: gray
colorTo: gray
sdk: docker
app_port: 7860
license: apache-2.0
short_description: Check each sentence of an answer against its passages
---

# lumen-verify demo

Paste passages and an answer. Each sentence of the answer gets a verdict (`supported`, `partial`, `unsupported`, `contradicted` or `uncertain`) and the passage text behind it. The check runs a small NLI model on CPU; no LLM is called.

The verdicts can be wrong. Measured results and known limits are in the project's [claims ledger](https://github.com/erdilatifi/lumen/blob/main/docs/claims-ledger.md). Do not paste private text.

Code: [erdilatifi/lumen](https://github.com/erdilatifi/lumen). Package: [lumen-verify on PyPI](https://pypi.org/project/lumen-verify/).

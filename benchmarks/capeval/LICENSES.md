# Rival licences and scan verdicts

No licence below forbids evaluation or publishing results. None of these packages is imported by `lumen_lab`, and `python/uv.lock` does not change.

Each package new to this repository was scanned with NVIDIA SkillSpector on 2026-12-16 and every high and critical finding was read by hand. "Compiled binaries" means the scanner flagged the native libraries of the official wheel. Their transitive dependencies were not scanned one by one; they are pinned by hash in `requirements/`.

| Package or model | Version or revision | Licence | Source | Scanner findings and verdict |
| --- | --- | --- | --- | --- |
| crowd-kit | 1.4.2 | Apache-2.0 | https://github.com/Toloka/crowd-kit | none above low |
| MAPIE | 1.6.0 | BSD-3-Clause | https://github.com/scikit-learn-contrib/MAPIE | a test file and an install command in the metadata: false positives |
| scikit-learn | 1.7.2 | BSD-3-Clause | https://github.com/scikit-learn/scikit-learn | `eval` in tests and vendored shims, compiled binaries: false positives |
| NannyML | 0.13.1 | Apache-2.0 | https://github.com/NannyML/nannyml | compiled binaries; it reads a `.env` file from the working directory on import |
| GPTCache | 0.1.44 | MIT | https://github.com/zilliztech/GPTCache | it can run `pip install` through a shell for a missing module: the harness preinstalls what it uses, sets `PIP_NO_INDEX=1` and gives it an environment without pip or the dataset token |
| LightGBM | 4.5.0 | MIT | https://github.com/microsoft/LightGBM | compiled binary: false positive |
| Optuna | 5.1.0 | MIT | https://github.com/optuna/optuna | docstrings: false positives |
| frouros | 0.9.0 | BSD-3-Clause | https://github.com/IFCA-Advanced-Computing/frouros | scanned 2026-12-21: one medium, `pickle.load` in a persistence helper the harness never calls. It needs Python below 3.13, so it has its own environment (`requirements/suite.txt`) for the drift and recipe suites |
| Presidio analyzer, anonymizer | 2.2.366 | MIT | https://github.com/microsoft/presidio | nothing high or critical |
| spaCy | 3.8.21 | MIT | https://github.com/explosion/spaCy | tests, packaging subprocesses, compiled binaries: false positives |
| Faker | 40.69.0 | MIT | https://github.com/joke2k/faker | name lists and `eval` in its documentation builder: false positives |
| PEFT | 0.17.1 | Apache-2.0 | https://github.com/huggingface/peft | ordinary model code: false positives |
| SetFit | 1.1.3 | Apache-2.0 | https://github.com/huggingface/setfit | nothing high or critical |
| sentence-transformers | 5.1.2 | Apache-2.0 | https://github.com/UKPLab/sentence-transformers | nothing high or critical |
| LettuceDetect | 0.2.3 | MIT | https://github.com/KRLabsOrg/LettuceDetect | prompt text and a callback method in parts the harness does not call: false positives |
| AlignScore code | a0936d5 | MIT | https://github.com/yuh-zha/AlignScore | `shell=True`, `eval` and `pickle` in research scripts the harness does not import: not reached |
| venn-abers | 1.5.4 (sdist) | MIT | https://github.com/ip200/venn-abers | the pinned sdist was scanned 2026-12-17: safe, no high or critical finding |
| statsmodels | 0.14.5 | BSD-3-Clause | https://github.com/statsmodels/statsmodels | scanned 2026-12-17: `eval`-style rules in tests and testing helpers, compiled binaries: false positives |
| patsy | 1.0.3 | BSD-2-Clause | https://github.com/pydata/patsy | scanned 2026-12-17: it evaluates model formulas, which is its purpose; the harness passes it none |
| `en_core_web_sm` | 3.8.0 | MIT | https://github.com/explosion/spacy-models | `eval` rules on its vocabulary and binary data files: false positives |
| faiss-cpu | 1.12.0 | MIT | https://github.com/facebookresearch/faiss | compiled binaries: false positives |
| `vectara/hallucination_evaluation_model` | de9a5e6 | Apache-2.0 | https://huggingface.co/vectara/hallucination_evaluation_model | pinned in `benchmarks/aggrefact` |
| MiniCheck | b58b9fa | MIT | https://github.com/Liyan06/MiniCheck | pinned in `benchmarks/aggrefact` |
| `KRLabsOrg/lettucedect-base-modernbert-en-v1` | bbd7783 | MIT | https://huggingface.co/KRLabsOrg/lettucedect-base-modernbert-en-v1 | model weights |
| `yzha/AlignScore` | 8509e78 | MIT | https://huggingface.co/yzha/AlignScore | a pickled checkpoint, loaded at a pinned revision in its own environment |
| `sentence-transformers/all-MiniLM-L6-v2` | 1110a24 | Apache-2.0 | https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2 | model weights |

cleanlab (AGPL-3.0) is not used.

## Redaction benchmark

Licences read from the model and dataset cards on 2026-12-21. Model repositories were scanned with SkillSpector the same day without their weight files: no high or critical finding, and none ships code. The `.bin` weights of the GLiNER models are pickled and cannot be scanned; they are loaded at a pinned revision.

The GLiNER source repository scored critical: every high finding read by hand is a false positive (functions that return model prompts, zero-width placeholders in notebook widget state, a build clean-up line in the release notes). So did the GLiNER2 repository, with the same verdict: subprocess environments in benchmarks and tests, and a shell command quoted as an example text to classify. The rivals run only on CI runners, without secrets.

| Package, model or data | Version or revision | Licence |
| --- | --- | --- |
| Faker (also in `python/uv.lock`, dev group) | 40.69.0 | MIT |
| TAB, data and `evaluation.py` | 558e09e | MIT |
| `gretelai/synthetic_pii_finance_multilingual` | 7b844d1 | Apache-2.0 |
| `en_core_web_lg`, `en_core_web_md` | 3.8.0 | MIT |
| GLiNER | 0.2.30 | Apache-2.0 |
| GLiNER2 | 2.2.0 | Apache-2.0 |
| `urchade/gliner_multi_pii-v1` | 1fcf13e | Apache-2.0 |
| `knowledgator/gliner-pii-edge-v1.0` | 9b7f39b | Apache-2.0 |
| `knowledgator/gliner-pii-base-v1.0` | 61726e0 | Apache-2.0 |
| `fastino/gliner2-privacy-filter-PII-multi` | bb79244 | Apache-2.0 |
| `nvidia/gliner-PII` | bd23e8e | NVIDIA Open Model License; its text has no limit on evaluation or on publishing results |
| `openai/privacy-filter` | 7ffa9a0 | Apache-2.0 |
| `OpenMed/OpenMed-PII-SuperClinical-Small-44M-v1` | a2360d3 | Apache-2.0 |
| PyTorch, CPU build (rival environments) | 2.9.1, 2.16.0 | BSD-3-Clause |
| Transformers (rival environments) | 5.22.2, 5.27.1 | Apache-2.0 |

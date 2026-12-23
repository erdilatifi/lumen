# Models and licences

`lumen pull <id>` downloads ONNX weights, tokenizer and config from Hugging Face at a fixed revision and checks each file against a SHA-256 pinned in the registry (`crates/lumen-models/src/registry.rs`); on a mismatch it writes nothing and stops. Lumen's own code is Apache-2.0; each model keeps the licence of its upstream checkpoint, and the data it was trained on can carry terms of its own. The table lists every model in the registry (`crates/lumen-models/src/registry.rs`); a test fails when a registry entry is missing here.

| id | Hugging Face repo | revision | upstream | licence | training data |
| --- | --- | --- | --- | --- | --- |
| `bge-small-en-v1.5` | `Xenova/bge-small-en-v1.5` | `ea104dacec62c0de699686887e3f920caeb4f3e3` | `BAAI/bge-small-en-v1.5` | MIT | Not disclosed: BAAI names no English fine-tuning set, and its related models' data includes MS MARCO, so the terms cannot be checked (ADR 0019). Used by `m48-default.yaml` and the experiment pipelines, not by `default.yaml` |
| `bge-base-en-v1.5` | `Xenova/bge-base-en-v1.5` | `4d6cd88e18e51a5e020c2c305726d76ada9c03cf` | `BAAI/bge-base-en-v1.5` | MIT | Not disclosed: BAAI names no English fine-tuning set, and its related models' data includes MS MARCO, so the terms cannot be checked (ADR 0019). Used by `m48-default.yaml` and the experiment pipelines, not by `default.yaml` |
| `granite-embedding-small-english-r2` | `onnx-community/granite-embedding-small-english-r2-ONNX` | `1dc7835ba0cb9c76a3618d0bf0c427c97671b3c8` | `ibm-granite/granite-embedding-small-english-r2` | Apache-2.0 | IBM's card states MS MARCO is not used because of its non-commercial licence; pairs are permissively licensed public data, web title-body pairs, IBM-internal data and IBM-generated synthetic data; the encoder was pretrained on GneissWeb. The int8 weights sit in a separate `model_quantized.onnx_data` file, pinned and downloaded beside `model.onnx` |
| `ms-marco-minilm-l6` | `Xenova/ms-marco-MiniLM-L-6-v2` | `a09144355adeed5f58c8ed011d209bf8ee5a1fec` | `cross-encoder/ms-marco-MiniLM-L-6-v2` | Apache-2.0 | MS MARCO, whose terms allow non-commercial research use only. Used by `m48-default.yaml` and the experiment pipelines; `default.yaml` and `commercial.yaml` do not load it |
| `granite-reranker-english-r2` | `keisuke-miyako/granite-embedding-reranker-english-r2-onnx-int8` | `f2baad9a3f22837ad81d4c6e1c39ad683c3f3aea` | `ibm-granite/granite-embedding-reranker-english-r2` | Apache-2.0 | IBM's card states MS MARCO is not used because of its non-commercial licence; training pairs are permissively licensed public data, IBM-internal data and IBM-generated synthetic data, cleared by IBM's data review. The int8 ONNX file is a community conversion; its tokenizer is byte-identical to IBM's and `machine-checks.yml` compares its scores with IBM's PyTorch checkpoint |
| `mxbai-rerank-xsmall-v1` | `mixedbread-ai/mxbai-rerank-xsmall-v1` | `b5c6e9da73abc3711f593f705371cdbe9e0fe422` | same repo | Apache-2.0 | Not disclosed: search queries with search-engine results ranked by an LLM, per Mixedbread's announcement; no dataset is named |
| `jina-reranker-v1-tiny-en` | `jinaai/jina-reranker-v1-tiny-en` | `aca45de6945b5dc6399abcd2a9c55ded5dc9111f` | same repo | Apache-2.0 | Not disclosed: distilled from `jina-reranker-v1-base-en`, whose training data Jina does not name |
| `nli-deberta-v3-xsmall` | `Xenova/nli-deberta-v3-xsmall` | `2a4f614a701367a02d51389039afc998faeda637` | `cross-encoder/nli-deberta-v3-xsmall` | Apache-2.0 | SNLI and MultiNLI |
| `nli-deberta-v3-small` | `Xenova/nli-deberta-v3-small` | `6bc2a55c7c0f7e2bc68de60bb248e523e2612abb` | `cross-encoder/nli-deberta-v3-small` | Apache-2.0 | SNLI and MultiNLI |
| `nli-deberta-v3-xsmall-fp32` | `Xenova/nli-deberta-v3-xsmall` | `2a4f614a701367a02d51389039afc998faeda637` | `cross-encoder/nli-deberta-v3-xsmall` | Apache-2.0 | SNLI and MultiNLI |
| `nli-deberta-v3-small-fp32` | `Xenova/nli-deberta-v3-small` | `6bc2a55c7c0f7e2bc68de60bb248e523e2612abb` | `cross-encoder/nli-deberta-v3-small` | Apache-2.0 | SNLI and MultiNLI |
| `mdeberta-v3-base-xnli` | `MoritzLaurer/mDeBERTa-v3-base-xnli-multilingual-nli-2mil7` | `b5113eb38ab63efdd7f280f8c144ea8b13f978ce` | same repo | MIT | XNLI and machine-translated MultiNLI; see the upstream card |
| `tinyroberta-squad2` | `onnx-community/tinyroberta-squad2-ONNX` | `7c9f69b7e6228375169a4553bcfa6639152e3a69` | `deepset/tinyroberta-squad2` | CC-BY-4.0 | SQuAD 2.0 (CC BY-SA 4.0); credit deepset when you redistribute it |

## Why these models

The default models are chosen so that the data they were trained on does not rule out commercial use. The pipeline before M49 did: its relevance check, `ms-marco-minilm-l6`, has Apache-2.0 weights but was trained on MS MARCO, whose terms allow non-commercial research use only. Its embedder, `bge-small-en-v1.5`, names no English fine-tuning set, so its terms could not be checked. Both were replaced with IBM's granite models, whose cards state that MS MARCO is not used. The verifier stayed, because SNLI and MultiNLI allow commercial use.

The replacements matched the previous models within the paired 95% intervals on every dev set. They cost about 60 to 110 ms more engine time per answer and 133 to 162 MB more peak memory on the 5.8 GB laptop used for the measurement ([ADR 0019](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0019-commercial-default-models.md)).

## Commercial use

`default.yaml` and `commercial.yaml` load `granite-embedding-small-english-r2` as the embedder, `granite-reranker-english-r2` for the relevance check and `--rerank`, and `nli-deberta-v3-xsmall` as the verifier; `assurance: "high"` adds `nli-deberta-v3-small`. IBM's cards for both granite models state that MS MARCO was not used. The two verifiers were fine-tuned on SNLI (CC BY-SA 4.0) and MultiNLI (OANC text, and fiction under CC BY 3.0, CC BY-SA 3.0 or US public domain), whose licences allow commercial use with attribution, and share-alike on the data. [ADR 0019](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0019-commercial-default-models.md) records the audit and the measured cost. Project policy, not legal advice: Lumen relies on each default model's published licence for its weights and takes no legal position on whether the corpora an encoder was pretrained on (DeBERTa-v3, RoBERTa, the bge encoder) carry terms into them; if you have strict compliance needs, get your own legal review ([ADR 0019](https://github.com/erdilatifi/lumen/blob/main/docs/adr/0019-commercial-default-models.md#decision-pretraining-corpora)).

`m48-default.yaml` is the default before M49 (`bge-small-en-v1.5` and `ms-marco-minilm-l6`). Results measured before M49 used it, and it is for non-commercial research use only. An index keeps the embedder it was built with, so existing indexes keep working after the change; only new indexes use the new embedder.

The `hash-256` embedder and the `lexical` reranker and verifier are code, not downloaded weights, and ship under Lumen's Apache-2.0 licence.

A verifier added with `lumen-lab backend-export` records its own `licence` and `source` in `backend.json`; check them before you share the directory. A FactCG directory exported before December 2026 frames its input wrongly and scores at chance; export it again.

## Bring your own checker

`verify.model` can name any checker in `<models folder>/backends/<name>/`, so a stronger model than the shipped one can do the checking. Two kinds are read:

- An ONNX cross-encoder with a `backend.json`, as written by `lumen-lab backend-export --name <candidate> --root <models folder>/backends`. It runs locally like the default verifier.
- An LLM judge with a `judge.json`. Lumen sends the claim and up to eight numbered passages per request to an OpenAI-compatible, Anthropic, Gemini, Azure or Ollama endpoint, asks for a score from 0 to 100 per passage, and reads the scores as entailment probabilities. The rest of the pipeline (premise selection, the margin, the `supported` and `partial` thresholds, the report) is unchanged.

```json
{
  "name": "my-judge",
  "provider": {
    "name": "judge",
    "kind": "openai",
    "base_url": "https://api.example.com/v1",
    "model": "model-name",
    "api_key_env": "JUDGE_API_KEY"
  },
  "supported": 0.5,
  "partial": 0.2,
  "margin": 0.05
}
```

The provider fields are those of `configs/providers.yaml` ([Configuration](./configuration.md)). `supported`, `partial` and `margin` default to 0.5, 0.2 and 0.05; they are not fitted for any model, so fit them on labelled claims of your own. A judge sends document text to the endpoint, so it follows the [LLM policy](./security.md#llm-policy): a `local_only` collection uses it only when it is on this machine, a `no_llm` collection never does, and `--no-llm` or `LUMEN_NO_LLM=1` stops it everywhere. Text a caller sends to be checked belongs to no collection and goes to the judge unless no-LLM mode is on. A judge counts as being on this machine only when every address its host name resolves to is a loopback address (`127.0.0.0/8` or `::1`); `local: true` in `judge.json` and `host.docker.internal` do not count. A request to such a judge never uses a proxy, and it connects only to a loopback address. A redirect is an error and is never followed, and error messages never repeat the judge's reply. Lumen cannot see whether a program on this machine forwards the text elsewhere. Each sentence costs one request per eight passages, so a judge is much slower than the ONNX verifier and is billed by the provider. On the LLM-AggreFact dev split (9,585 claims, run 47918351704, `benchmarks/results/aggrefact-2026-12-08-checkers-dev.md`), the same Lumen pipeline with the exported MiniCheck-RoBERTa-L reaches 70.6% average balanced accuracy and AUROC 0.785 at margin 0.05, HHEM-2.1-Open 69.5% and 0.764, against 65.8% and 0.720 for the default `nli-deberta-v3-xsmall`; they take 7.4 s and 2.2 s per claim at the median against 0.31 s. MiniCheck was trained on ANLI, whose licence (CC BY-NC 4.0) forbids commercial use, and HHEM's training data includes RAGTruth. The FactCG export scores at chance (AUROC 0.482), which points to a broken export, not to the model. These are dev figures, not read on test. Lumen has published no accuracy figure for any LLM judge: measuring one needs an API key that the repository does not hold (open item O51). The `aggrefact` workflow scores one as `lumen@<ref>+judge`: give the endpoint in its `judge` input, for example `{"kind": "openai", "base_url": "https://api.example.com/v1", "model": "model-name"}`, and the key in the repository secret `JUDGE_API_KEY`.

### Weight checks

Each time Lumen loads an ONNX checker from a folder with a `backend.json`, it compares `model.onnx` with `onnx_sha256`. A large ONNX model keeps its weights in a separate file, such as `model.onnx.data`; list each such file under `external_data_sha256` and it is compared too:

```json
{
  "onnx_sha256": "<sha256 of model.onnx>",
  "external_data_sha256": { "model.onnx.data": "<sha256 of model.onnx.data>" }
}
```

If a file differs from its hash, or cannot be read, the checker is not loaded and the error names the file, the expected hash and the hash found. No other checker takes its place. Export the backend again, or copy it again from a good source. One exception: a [promoted adapter](configuration.md) whose `model.onnx` no longer matches the hash pinned at promotion is set aside with a warning, and the shipped checker serves.

An empty `onnx_sha256`, or a file named `model.onnx*` that has no entry under `external_data_sha256`, is loaded without a check and Lumen logs a warning. `lumen-lab backend-export` writes `external_data_sha256` itself; add it by hand to a folder exported before that or made with another tool. A folder without a `backend.json` is not accepted as a checker.

The check reads the files once per load, not once per question. It applies to your own backends; the files of the models in the table above are checked when they are downloaded.

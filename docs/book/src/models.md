# Models and licences

`lumen pull <id>` downloads ONNX weights, tokenizer and config from Hugging Face at a fixed revision and checks each file against a SHA-256 pinned in the registry (`crates/lumen-models/src/registry.rs`); on a mismatch it writes nothing and stops. Lumen's own code is Apache-2.0; each model keeps the licence of its upstream checkpoint, and the data it was trained on can carry terms of its own. The table lists every model in the registry (`crates/lumen-models/src/registry.rs`); a test fails when a registry entry is missing here.

| id | Hugging Face repo | revision | upstream | licence | training data |
| --- | --- | --- | --- | --- | --- |
| `bge-small-en-v1.5` | `Xenova/bge-small-en-v1.5` | `ea104dacec62c0de699686887e3f920caeb4f3e3` | `BAAI/bge-small-en-v1.5` | MIT | BAAI's retrieval training mix; see the upstream card |
| `bge-base-en-v1.5` | `Xenova/bge-base-en-v1.5` | `4d6cd88e18e51a5e020c2c305726d76ada9c03cf` | `BAAI/bge-base-en-v1.5` | MIT | BAAI's retrieval training mix; see the upstream card |
| `ms-marco-minilm-l6` | `Xenova/ms-marco-MiniLM-L-6-v2` | `a09144355adeed5f58c8ed011d209bf8ee5a1fec` | `cross-encoder/ms-marco-MiniLM-L-6-v2` | Apache-2.0 | MS MARCO, whose terms allow non-commercial research use; for commercial use, remove `verify.relevance_min` from the pipeline and do not pass `--rerank`, and the model never runs. The default pipeline runs it on every checked answer to judge relevance (`verify.relevance_min`), not only with `--rerank` |
| `granite-reranker-english-r2` | `keisuke-miyako/granite-embedding-reranker-english-r2-onnx-int8` | `f2baad9a3f22837ad81d4c6e1c39ad683c3f3aea` | `ibm-granite/granite-embedding-reranker-english-r2` | Apache-2.0 | IBM's card states MS MARCO is not used because of its non-commercial licence; training pairs are permissively licensed public data, IBM-internal data and IBM-generated synthetic data, cleared by IBM's data review. The int8 ONNX file is a community conversion; its tokenizer is byte-identical to IBM's and `machine-checks.yml` compares its scores with IBM's PyTorch checkpoint |
| `mxbai-rerank-xsmall-v1` | `mixedbread-ai/mxbai-rerank-xsmall-v1` | `b5c6e9da73abc3711f593f705371cdbe9e0fe422` | same repo | Apache-2.0 | Not disclosed: search queries with search-engine results ranked by an LLM, per Mixedbread's announcement; no dataset is named |
| `jina-reranker-v1-tiny-en` | `jinaai/jina-reranker-v1-tiny-en` | `aca45de6945b5dc6399abcd2a9c55ded5dc9111f` | same repo | Apache-2.0 | Not disclosed: distilled from `jina-reranker-v1-base-en`, whose training data Jina does not name |
| `nli-deberta-v3-xsmall` | `Xenova/nli-deberta-v3-xsmall` | `2a4f614a701367a02d51389039afc998faeda637` | `cross-encoder/nli-deberta-v3-xsmall` | Apache-2.0 | SNLI and MultiNLI |
| `nli-deberta-v3-small` | `Xenova/nli-deberta-v3-small` | `6bc2a55c7c0f7e2bc68de60bb248e523e2612abb` | `cross-encoder/nli-deberta-v3-small` | Apache-2.0 | SNLI and MultiNLI |
| `nli-deberta-v3-xsmall-fp32` | `Xenova/nli-deberta-v3-xsmall` | `2a4f614a701367a02d51389039afc998faeda637` | `cross-encoder/nli-deberta-v3-xsmall` | Apache-2.0 | SNLI and MultiNLI |
| `nli-deberta-v3-small-fp32` | `Xenova/nli-deberta-v3-small` | `6bc2a55c7c0f7e2bc68de60bb248e523e2612abb` | `cross-encoder/nli-deberta-v3-small` | Apache-2.0 | SNLI and MultiNLI |
| `mdeberta-v3-base-xnli` | `MoritzLaurer/mDeBERTa-v3-base-xnli-multilingual-nli-2mil7` | `b5113eb38ab63efdd7f280f8c144ea8b13f978ce` | same repo | MIT | XNLI and machine-translated MultiNLI; see the upstream card |
| `tinyroberta-squad2` | `onnx-community/tinyroberta-squad2-ONNX` | `7c9f69b7e6228375169a4553bcfa6639152e3a69` | `deepset/tinyroberta-squad2` | CC-BY-4.0 | SQuAD 2.0 (CC BY-SA 4.0); credit deepset when you redistribute it |

The `hash-256` embedder and the `lexical` reranker and verifier are code, not downloaded weights, and ship under Lumen's Apache-2.0 licence.

A verifier added with `lumen-lab backend-export` records its own `licence` and `source` in `backend.json`; check them before you share the directory.

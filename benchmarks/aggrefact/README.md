# LLM-AggreFact harness

Scores Lumen and reference checkers on LLM-AggreFact through the `aggrefact` workflow (`.github/workflows/aggrefact.yml`). Dataset text is CC BY-ND and is never committed; shards hold scores and verdicts only.

## Refit the product combiner on a new verifier backend

The product combiner (`crates/lumen-verify/src/combine.rs`) reads one weights file per backend id from `crates/lumen-verify/data/`. A backend with no file is unchanged. When a new NLI backend ships (for example the stage 8 model), refit in three steps. Fit and choose on dev only; the test split is read once, for the final sealed evaluation.

1. Run the product on dev with the signals emitted and no weights for the new backend:

```powershell
gh workflow run aggrefact.yml --ref <branch> -f split=dev -f max_per_subset=1000 -f seed=0 -f 'systems=["lumen@<commit>"]'
```

2. Download the shards of that run into `benchmarks/results/<name>-shards/`, then fit, write the weights file and the leave-one-subset-out report in one command (it refuses to write the file if the keep rule of `docs/prereg/2026-12-09-ship-combiner.md` is not met):

```powershell
python benchmarks/aggrefact/ship.py fit --shards benchmarks/results/<name>-shards --system lumen@<commit> --backend <backend id> --out benchmarks/results/<name>-combiner --model-out crates/lumen-verify/data/combiner-<backend id>.json
```

3. Register the file in `SOURCES` of `combine.rs`, rebuild, run dev again, and check parity:

```powershell
python benchmarks/aggrefact/ship.py parity --before benchmarks/results/<name>-shards --after benchmarks/results/<name>-after-shards --system lumen@<commit> --model crates/lumen-verify/data/combiner-<backend id>.json --out benchmarks/results/<name>-parity
```

The two-sided thresholds and risk-coverage curves are refit with `risk_coverage.py` on the same shards (`--product-shards` for the run that carries the combiner).

# Answer quality: hosted-model rerun (prepared, not run)

Pre-registration: `docs/prereg/2026-11-20-answer-quality.md`, part D. Nothing on this page has been run. It holds the command, the keys and the budget, so that the owner only has to supply a key and start it.

## What it measures

A second generator answers the same dev-tier questions as the M23 runs, and the same judge grades them. The answers are then compared with the M23 dev-tier rows by the part A measures (wrong of returned, coverage at 5% and 10% risk, AURC, all with 95% bootstrap intervals). Part B's gates were not adopted (`answer-quality-error-gates.md`), so part B adds nothing to compare. Every number it produces is model-judged.

- Generator: `anthropic` in `configs/providers.yaml` (`claude-opus-5-5`). Any other hosted provider there works the same way; name it in the run name.
- Judge: `groq` (`qwen/qwen3.8-27b`), the judge of the M23 runs (`m23-heldout-answers.md`). A different judge would make the comparison meaningless.
- Cases: the dev tier of `rust-synth-300-g1` and `rmcp-synth-300-g4`, restricted to split label `test`, the same cases as the M23 dev-tier rows. `--tier dev` opens the tier and logs the read in `benchmarks/splits/*.reads.jsonl`; the confirm and sealed tiers are not touched.

## Before running

1. Wait until no other session writes `.lumen/lumen.db`. The server stores a trace for every answer.
2. Put the keys in the environment: `ANTHROPIC_API_KEY` for the server process (it calls the generator), `GROQ_API_KEY` for the lab process (it calls the judge).
3. Stop Docker and anything else large; the server uses the lite profile.

## Command

From the repository root, in one terminal:

```
cargo run -p lumen-cli -- serve --port 7700
```

From `python/`, in another:

```
uv run lumen-lab stage2 --collection rust --eval-set rust-synth-300 --tier dev --generation 1 --splits test --name rust-synth-stage2-hosted-dev --generator anthropic --judge groq --rpm 2
uv run lumen-lab stage2 --collection rmcp --eval-set rmcp-synth-300 --tier dev --generation 4 --splits test --name rmcp-synth-stage2-hosted-dev --generator anthropic --judge groq --rpm 2
uv run lumen-lab risk-coverage --runs rust-synth-stage2-hosted-dev rmcp-synth-stage2-hosted-dev --name answer-quality-hosted-rerun-results
uv run lumen-lab risk-coverage --name answer-quality-risk-coverage
```

The third line reports the hosted runs; the fourth regenerates the M23 side with the same code, for the side-by-side table. Both use the reviewed judge verdicts in `benchmarks/labels/judge-audit.jsonl` only for the M23 runs; the hosted runs have none, so their verdicts are raw. Say so in the comparison.

A run stops at `--limit` (100) new answers and resumes where it left off, so a quota error costs nothing but time.

## Budget

| Item | Count |
| --- | --- |
| Questions | rust 15, rmcp 87 (dev tier, split label test, not stale) |
| Generator calls | about 102 |
| Judge calls | about 102, plus retries for malformed replies |
| Tokens per call | about 2k to 4k in, 300 out (passages plus question); check the first ten traces before going on |
| Generator tokens | about 0.3 to 0.4 million in, 0.03 million out |
| Judge tokens | about 0.2 million |
| Wall time at `--rpm 2` | about an hour |

Cost: multiply the generator tokens by the provider's current price per token; it is not quoted here because prices change. The Groq free tier allowed 200,000 judge tokens a day during M23, so the judge may run out partway; the run resumes the next day without losing answers.

## What could go wrong

- 15 rust questions give intervals too wide to compare anything; rust is reported, not tested.
- The judge sees only the reference and its span, so it marks true extra details as invented (M23 devlog, row 6). The M23 side was corrected for that by a model-made review and the hosted side would not be, which favours M23. Compare raw against raw as well: run the fourth line with `--judge-audit` pointing at an empty file.
- A stronger generator may answer more, so its coverage rises with its error rate; read the curve, not one point.

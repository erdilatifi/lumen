# Grounding stage 7: cascade of the abstain band to the opt-in judge

Fixed on 2026-12-08. Source: stage 7 of the grounding plan. **Not measured:** the repository has no `JUDGE_API_KEY` secret.

- System `probe@<ref>+cascade`: claims the frozen stage 6 thresholds leave undecided go to the judge named by the workflow's `judge` input. Local-only behaviour does not change.
- Report (`benchmarks/aggrefact/cascade.py <system> <shard dirs>`): coverage with and without the cascade, judge calls per 1,000 claims, the judge's accuracy on the band. The band counts towards certified coverage only if the one-sided 95% Clopper-Pearson lower bound of that accuracy is at least 95%.
- This stage is reported, not kept or dropped. Dev only.

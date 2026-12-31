# Gemma-4-E4B with a prompt, for machines with a GPU (E2)

Written on 2026-12-30, before the model scores any benchmark claim.

**Question.** Is an unchanged Gemma-4-E4B in 4 bits accurate enough to be the checker on stronger machines? A third party measured 75.6 on the full benchmark.

**Run.** `prompted_dev.py`, Google's own 4-bit file, thinking off, one Kaggle session with two T4s. It scores the 9,585 dev claims that every earlier dev run used (up to 1,000 per subset, seed 0). The score is the share of "yes" in the first answer token. A document is cut at 100,000 characters, and the number of cut documents is reported. A claim with no yes or no counts as unsupported.

**Two prompts.** `parts` asks to check every part of the claim. `plain` asks if the claim is supported. The prompt with the higher macro AUROC on dev-A is used. Its threshold is fitted on dev-A. Dev-B decides.

**Pass rule.** Balanced accuracy on dev-B is at least 74.0. The other prompt's dev-B result is reported but cannot pass.

**On a pass,** the model is a candidate for the strongest tier, and the safety floors, speed and memory are measured next. **On a fail,** it is not offered as it is, and tuning it needs its own rule. It stays off in the product either way.

One scored run. A run that crashes before all claims are scored may be repeated with the same settings, or with fewer slots.

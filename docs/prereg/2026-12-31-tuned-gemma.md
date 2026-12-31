# Tuned Gemma-4-E4B, for machines with a GPU (B1)

Written on 2026-12-31, after the [prompted run](../../benchmarks/results/e2-prompted-gemma-2026-12-31/README.md) failed at 72.63 and before any tuning.

**Question.** Does tuning on document items lift Gemma-4-E4B from 72.63 to the level of the strongest tier?

**Data.** The cleaned [document items](2026-12-31-document-items.md), if they pass rules 1 and 2 there. Equal numbers of each label, at most 24,000, one pass, whole passages.

**Tuning** (`train_gemma.py`). QLoRA on Google's unquantised 4-bit-aware weights: rank 16, alpha 32, learning rate 1e-4 with 5% warmup and a cosine fall, 16 examples per step on two T4s, seed 0. The model learns to answer yes or no to the `parts` prompt, the one chosen in the prompted run. The adapter is merged and stored in the same 4-bit format as before.

**Trial.** One short run first. It chooses the number format (16-bit float or bfloat16) by finite loss, then speed. It may lower the number of examples so that the run fits one session. It reads no benchmark claim.

**Measurement.** The same 9,585 dev claims and the `parts` prompt only. The threshold is fitted on dev-A. Dev-B decides. One dev read.

**Pass rule.** Balanced accuracy on dev-B is at least 77.0. The gain over the prompted model is reported with its interval. Safety floors, speed and memory are measured only on a pass.

**On a fail,** the strongest tier stays without its own model until a new rule is written. Using this model to teach a smaller one also needs its own rule.

The result counts only after the label check of the document items passes. The model stays off in the product and is not released without the owner's decision.

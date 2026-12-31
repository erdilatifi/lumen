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

## Trial result, 2026-12-31

Both formats gave finite losses. 16-bit float took about 24 seconds per step and bfloat16 about 111, on the longest items, so the run uses 16-bit float. Memory peaked at 10.0 GB per card. Merge, export and serving worked, and the file is 4.9 GB. After six steps the model already agreed with 98.5% of 200 training items. That may mean the items are easy for this model, so the untuned model is measured on 2,000 of them (`agreement.py`) before the full run. That check reads no benchmark claim and changes no rule.

**The untuned model on 2,000 random items:** it agrees with 1,931 of them (96.6%). Its mean loss is 0.088, and 11% of the items have a loss above 0.1. Most disagreements are supported claims it rejects (43 of 921 natural and 10 of 198 chain items). So these items leave this model little to learn, and a rise from 72.63 to 77.0 is unlikely. The rule stands, but the run comes after the encoder models.

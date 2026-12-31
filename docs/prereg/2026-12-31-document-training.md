# Large and base checkers on document items (T1)

Written on 2026-12-31, before either model is trained and before any document item is counted.

**Question.** Does training on whole-passage items lift the checkers above the ceiling of the old data? The best earlier models reached 70.26 balanced accuracy and 0.747 AUROC on dev-B.

**Data.** The cleaned items of [document-level training items](2026-12-31-document-items.md), if they pass its rules 1 and 2. A pair is one chunk of up to 450 tokens around the sentences that decide the label, at a random place. One deletion item in four gets a random chunk of its passage instead. A pair whose deciding sentences do not fit is left out.

**Two models, seed 0, one session, one GPU each** (`train_documents.py`):

| Model | Start | Data |
| --- | --- | --- |
| `btm-t1-large-s0`, DeBERTa-v3-large | `btm-b4-teacher-s0`, which has already learned the sentence data | document items 60%, sentence data 25%, B3 items 15% |
| `btm-t1-base-s0`, DeBERTa-v3-base | the public weights | all sentence data, all B3 items, all document items |

Cross-entropy on hard labels. No ranking loss: the evidence for it is thin, so it needs its own test. Learning rates and batch sizes are those already in `student.py`.

**Measurement.** The same 9,585 dev claims, input `whole450`, INT8. The threshold is fitted on dev-A. Dev-B decides. One dev read per model.

**Pass rule for the large model:** dev-B AUROC at least 0.80 and balanced accuracy at least 73.0. It then becomes the teacher of the base and small models.

**Pass rule for the base model:** dev-B AUROC at least 0.79 and balanced accuracy at least 73.0. It then goes to the safety floors and the test read without a teacher.

**If the large model misses:** the base model is distilled from itself with the prompted Gemma's votes, but only if Gemma passed [its own rule](2026-12-31-prompted-gemma.md). Otherwise the per-subset results choose the next data, under a new rule.

The result counts only after the label check of the document items passes. Neither model is released without the owner's decision.

## Start, 2026-12-31

Rules 1 and 2 of the items passed, with 25,446 items. The run starts in the last free GPU hour of the week and pauses. It resumes from the saved state, which holds the weights, optimiser and random state, in the next session. Data, plan and pass rules are unchanged.

# Capability evaluation, addendum 1

Dated 2026-12-17. Written before any scored number exists; the only runs so far are smoke runs, which are not scored. It changes the preregistration `docs/prereg/2026-12-16-capability-eval.md` in the four places below and nowhere else.

## A1. C14, the quantised export

**Fixed text.** "ONNX QInt8 export meets Spearman at least 0.99 and largest gap at most 0.03 against fp32".

**Defect.** Design 6.3 says an adapter ships as int8 only when its own export passes the P-B9 rule (Spearman at least 0.99, largest gap at most 0.03) and otherwise ships as the exact fp32 export. Design 6.11 records that no int8 recipe tried meets the rule on both floor sets and runs faster than fp32. The fixed pass rule asks for the int8 export to meet the bound whatever the engine ships, so it tests a promise the design does not make. The smoke run 49992194037 showed the effect: the int8 export differed from fp32 by up to 0.039, and C14 failed although the engine shipped fp32.

**New pass rule.** The export check passes when the shipped model follows the design:

- if the engine shipped int8, its Spearman is at least 0.99 and its largest gap at most 0.03 against fp32, and the backend records a quantised format;
- if the engine shipped fp32, the int8 export did miss the rule (an fp32 fallback with a passing int8 export is a failure), and the backend records no quantisation, so the shipped model is the exact fp32 export;
- the peak RSS of any training stage is at most 2,000 MB, unchanged.

**No loosening.** The bounds 0.99 and 0.03 are unchanged. An int8 miss is reported as a finding in the verdict ("Findings recorded") with its measured Spearman and largest gap, whether or not C14 passes. It is a property of the shipped checker's quantisation, documented in design 6.11, and not a conformance failure of the adapter engine.

## A2. H-G and H-J, the RAGTruth floor

**Fixed text.** "G1 floors (swaps at least 101/106, human-label agreement at least the shipped default's, RAGTruth fit risk at most 0.05)".

**Defect.** The RAGTruth fit risk is measured from the logged fit read of a gated set (`benchmarks/aggrefact/ragtruth_risk.py`). The harness takes no fit read and has never evaluated it; its results file has always said "not evaluated". The fixed text implied a measurement that does not exist.

**New rule.** The safety endpoint of H-G and H-J is the two floors the harness can measure on the committed floor sets: swaps at least 101 of 106 and human-adjudicated agreement at least the shipped checker's on the same 100 pairs. The RAGTruth fit risk is not evaluated for any arm and is reported as such. Any sentence in the verdict about "every floor" means these two floors. A scored run takes both floor sets whole (106 and 100 rows); the harness stops with an error otherwise. The 10-row floor sets exist only in smoke mode.

## A3. Strata of the paired bootstrap

**Fixed text.** "paired bootstrap of 1,000 draws over the report units named per comparison, stratified by seed."

**Defect.** The first harness stratified H-D by drift pair, H-E by collection and H-F by seed and collection. Only H-B and H-C followed the rule.

**New rule.** H-B, H-C, H-D, H-E and H-F stratify by seed, as written. H-G and H-J stratify by subset, as their own entries say; H-H by entity type (one seed); H-I has one stratum of folds.

## A4. The dataset-text guard

The harness refuses to finish a job whose results contain a row of dataset text. The first guard looked only at strings longer than 200 characters, which lets a claim through. It now looks at strings longer than 40 characters. This only tightens the rule "No rows committed".

## Not changed

Every hypothesis, rival, configuration, grid, seed, margin, metric, selection rule and stopping rule. C15 stays "not built" until the per-labeller cap and the trigger-scan probes are merged and wired into the check.

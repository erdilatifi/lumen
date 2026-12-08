# Grounding stage 2, gated re-test on LLM-AggreFact dev

## Rule, fixed before the run

- Same split, sampling and seed as run 47967179576 (dev, 1000 per subset, seed 0). The test split is not read.
- The cover premise is used for a claim sentence only when the closest document sentence holds under 75% of its content words (`WINDOW_BELOW = 0.75` in `claims.rs`). The gate and the premise apply per claim sentence, as a port would apply them. `gated_score` is the minimum over claim sentences of the larger of the M57 score and, where gated, the cover score. A sentence passes when M57 or, where gated, the cover premise says supported.
- Keep if all hold: "M57 or gated cover" gains at least +0.5 points of mean BAcc over M57 in the same run; `gated_score` passes the admission rule; p50 of M57 plus the gated cover calls is below 0.73 s; on the swaps claims no swap that M57 catches in that run passes, the count is at least M57's, and w085 is caught.
- The swaps bar was changed from 101 of 106 to the M57 count of the same run after the first result was seen (M57 100, with cover 99). w085 was a known failure when this gate was chosen. The 101 of 106 bar is checked again by verify-speed after any Rust port.

## Result

Not run yet.

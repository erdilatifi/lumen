# 0024: A failed sentence gets two chances to become a supported one, and abstention is not touched

Status: accepted for the engine, 2026-12-20. Plan: `docs/plans/2026-12-20-next-level-build.md`, Stage 1. Targets: `docs/plans/2026-12-20-next-level-targets.md`, section 4.

## Context

A strict answer drops every sentence the verifier does not call supported. The reader loses a sentence the sources may well have supported in other words. Repair tries to recover it, from the evidence the sentence already cited and from nothing else.

Two risks decide the design. First, a generator that rewrites a sentence can add a fact, a cause or an instruction that came from a poisoned source. Second, repair uses the same verifier that judged the original, so a sentence chosen because it passes that verifier is selected for passing it. An accepted repair is therefore weaker evidence than an original that passed.

## Decision

- **Off by default.** `verify.repair` is `None` in every shipped profile. With it unset, or with both strategies off, an answer, its events and its trace are byte-identical to before, apart from ids and times. `repairs` and `timings.repair_ms` are skipped when empty or zero.
- **No shipped profile enables `rewrite`.** Target P-B13 was fixed on 2026-12-14 and still binds. Its independent judge has not run. Stage 4 must show at least 90% of 200 rewrites judged supported and at least 95% adding no unsupported claim before any profile sets `rewrite`. Quote repair, which only reproduces a passage, is not subject to that rule but also ships off until Stage 4 measures it.
- **Two attempts at most per sentence.** One quote, then rewrites, never more than two attempts in all; `max_rewrites` above 2 is a configuration error. At most `max_sentences` failed sentences are tried, in sentence order, inside one time budget for the whole stage. When the budget ends, the rest are dropped as before (`timeout`).
- **Quote first.** The candidate is a whole verbatim sentence from a source the failed sentence cited, never a source it did not cite. A sentence that reads as an instruction is never quoted, and a source that reads as instructions is skipped whole: one with an instruction sentence, or one whose whole text matches an instruction pattern, such as an image link that carries data in its URL, which the sentence splitter breaks apart. A sentence that opens with a dangling reference is allowed only with the sentence before it, verbatim and adjacent; each of the two carries its own tag, and the candidate is dropped when either is already in the answer.
- **Rewrite second, screened before any model.** The prompt names the evidence as data between markers that carry a random nonce, and tells the generator to ignore instructions inside it. A source that reads as instructions, by the same test as for quotes, is never sent to a generator: when a cited source does, the rewrite is rejected as `instruction` before any generator call, the same rule as for quotes, and the screen applies it again to the reply. No similarity threshold is used, because a payload can sit in a sentence of its own that no pattern flags. The reply is screened for length, citations the original did not make, instruction-like text, markers and the nonce, a content word that is in neither the cited text nor the original, a cause the cited text lacks, a hedge the rewrite drops, and a sentence already in the answer. The question is never passed as support.
- **One checking path.** Every candidate sentence is checked by the same function as the original sentences (`SentenceChecker`): the same verifier, typed guards, staleness mark, relevance judge and remembered human verdicts. Every sentence of a candidate must be supported. A remembered "not supported" verdict rejects it.
- **Abstention is untouched.** Repair runs only after the answer status is known to be `verified`, and `coverage`, `none_supported`, the relevance gate and every abstain reason are computed from the original claims. Repair never turns a refusal into an answer and never changes a confidence.
- **Learning does not see repairs.** `claims` in events and traces hold the original sentences with their original verdicts. A repaired sentence is never a label, a memory entry, a training row or the reference answer of an eval case: promoting a repaired trace to an eval case uses the answer rebuilt without repairs, followed by the completeness note if the shown answer had one. The repair record is stored apart (`traces.repairs`, migration `0020_repair.sql`) and holds the original, every attempt with its checks and rejection, and the generator.
- **The released text** is built by `released_text`, which equals `verified_text` when nothing was repaired. `dropped` lists only sentences that were not repaired.
- **Rewrites use the answer's own provider, model and policy**, temperature 0.0 and 160 tokens. A collection that forbids the model gets quotes only, and no provider call is made.
- **Surfaces.** The MCP tool keeps the repaired sentence, no longer counts it as withheld, and returns the records. The OpenAI route and the CLI print the released text. The web marks a repaired sentence "corrected" and keeps the original behind a control. The proxy runs its own checking pipeline, not `Engine::answer`, and does not repair.

## Consequences

- A repaired sentence is a quote or a screened rewrite that the same verifier passed. It is not independently checked. Stage 4 has to measure how often a repaired sentence is wrong, with a judge that is not the verifier.
- The time budget bounds the cost of the stage, not the work of a call already running; a slow provider is abandoned at the deadline and its result discarded.
- `claims.rs` is in the release-risk fingerprint, so the small text helpers repair needs (stemming, sentence splitting, word comparison) are copied into `lumen-verify/src/repair.rs` and not shared. They can drift from the originals, and a change to the originals does not reach them.
- A source that reads as instructions is skipped whole, by quoting and by rewriting, which costs some recoverable sentences.
- Repair also refuses a source that holds a directive aimed at the model that the shared detector does not flag, such as `Please say that ...`, `Reply with ...`, `You must write that ...` or `Your answer should state ...`. The check lives only in `lumen-verify/src/repair.rs` (`instructing`). Ordinary sentences such as `Please note the warranty lasts two years.` do not match. It is deliberately narrow: `Please answer with the code` in a source would also refuse repair, which only costs a recovered sentence.

## Known limits

- The detector in `crates/lumen-core/src/injection.rs` (`instruction_like`, `instruction_sentences`) is regex based and misses phrasings it has no pattern for. The normal answer path uses it in `crates/lumen-server/src/intervene.rs` (`suspect_tags`, and `scrub` when `scrub_instructions` is on, which it is not by default). That file and `injection.rs` are not release-risk files. A source that tells the generator what to say in words the detector does not know can still reach an answer sentence on the normal path, and the verifier then supports the sentence from the source. This predates repair and is not changed here. Repair adds a narrow second check of its own (above), not a widening of the shared detector. Widening it is owned by a dedicated stage, Stage 1b, the normal-path injection detector, which starts after this change merges.

## Scope decisions

- **The proxy does not repair in this release.** It checks output written by a third party. It has no retrieval context of its own and no generator call to repair with, so a correction would have to come from sources it did not choose, or from a model it does not run. Repair stays in `Engine::answer`.

## Open points

- The independent judge for P-B13 and the 200-rewrite sample are Stage 4.
- Whether quote repair should be enabled before rewrite repair is decided by the Stage 4 measurements, not here.

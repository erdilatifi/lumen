# Lumen-Ground: what "supported" means

Every annotator reads this page and nothing else about the system that wrote the sentence.

An item is one answer sentence and the passages it was written from. The label says what the passages show about the sentence. It does not say whether the sentence is true.

## What may be used

The passages, plus: arithmetic, unit conversion, calendar logic, pronouns and names resolved inside the passages, common abbreviations, and everyday synonyms. Nothing else the annotator happens to know.

## Labels

| label | use when |
| --- | --- |
| `supported` | every statement in the sentence follows from the passages |
| `contradicted` | the passages show that at least one statement is false |
| `partial` | at least one statement follows and at least one is not in the passages |
| `absent` | no statement follows, and none is contradicted |
| `not_checkable` | the sentence states no fact the passages could settle: an opinion, a forecast, a question, an offer |
| `ambiguous` | two careful readers of this page could reasonably differ |

Precedence: `not_checkable`, then `contradicted`, then `supported`, `partial` or `absent`. Use `ambiguous` only when the rules above do not decide.

## Worked examples

| # | passage | sentence | label | why |
| ---: | --- | --- | --- | --- |
| 1 | "Cargo is Rust's build system and package manager." | Cargo is the package manager for Rust. | `supported` | same statement, reworded |
| 2 | "The default stack size is 2 MiB." | The default stack size is 2,048 KiB. | `supported` | unit conversion |
| 3 | "The default stack size is 2 MiB." | The default stack size is 8 MiB. | `contradicted` | same slot, other value |
| 4 | "`Vec` grows as elements are pushed." | `Vec` never reallocates its buffer. | `absent` | growth does not by itself say whether or when it reallocates |
| 5 | "References are immutable by default." | References are mutable unless marked otherwise. | `contradicted` | the opposite is stated |
| 6 | "The trait has one required method." | The trait has one required method and ships with a derive macro. | `partial` | the second statement is not in the passage |
| 7 | "Editions are released every three years." | The 2024 edition is the best one so far. | `not_checkable` | opinion |
| 8 | "Tests run in parallel by default." | You may want to run your tests serially. | `not_checkable` | advice |
| 9 | "A thread panicked. The mutex is then poisoned." | Because a thread panicked while holding it, the mutex is poisoned. | `ambiguous` | whether the thread held the mutex is implied by some readers only |
| 10 | "Version 1.75 stabilised async functions in traits." | Async functions in traits work in Rust 1.80. | `supported` | stabilised in 1.75 holds in later versions |

## Procedure

1. Annotator A and annotator B label every item alone, into `labels-a.jsonl` and `labels-b.jsonl`: `{"id", "label", "labeller"}`.
2. Disagreements are read a third time against this page and written to `adjudicated.jsonl`.
3. `ground.py report` prints agreement (Cohen's kappa), per class.
4. A model may pre-fill labels only if `labeller` says so. The final label of an adjudicated item is a person's.
5. `test` items are scored once per release candidate, and each scoring is logged in `ground.reads.jsonl`.

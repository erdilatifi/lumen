# Stage 5b design: an optional judge for hard claims

Written on 2026-12-22. Docs only: nothing here is built. The scored test is fixed in `docs/prereg/2026-12-22-remote-judge.md`.

A judge is a language model, hosted or on the user's own machine, that gives a second opinion on the few claims the local checker is unsure about. It is off unless someone turns it on.

Numbers marked **(estimate)** come from an uncommitted script on the 9,585 dev claims in `benchmarks/results/aggrefact-2026-12-13-combiner-run1-shards`, or from simple arithmetic on prices. No judge was called. These claims have been studied before, so the numbers choose the design. They are not results.

## What exists today

| Part | State on `main` |
| --- | --- |
| Judge as a checker | `LlmJudge` in `crates/lumen-models/src/judge.rs`, set up by a `judge.json` file. Returns scores only: no verdict, quote or reason |
| Second look at unsure claims | `high` assurance re-checks scores in a band, default `[0.3, 0.9)` (`crates/lumen-verify/src/check.rs`) |
| LLM client | Policy check, retries, breaker, 512-entry memory cache. No token count, price or spend limit |
| Redaction | `rules-1` in `crates/lumen-server/src/redaction`, used by the share card |
| Judge measuring tool | `benchmarks/aggrefact/judge_tier.py`: dry run by default, spend cap, resumable ledger. Gemini only |

### Problems to fix first

These were found by reading the code, not by running it. The first two matter only if someone has set a judge as `verify.model` or `verify.cascade.model`. No shipped setting does.

1. **The judge ignores the collection's policy.** `judge.rs:114` always passes `LlmPolicy::RemoteAllowed`, and no function that loads a checker receives a policy. Text of a `local_only` or `no_llm` collection would be sent.
2. **`LUMEN_NO_LLM` does not stop the judge.** The judge builds its own client. The switch is applied only to the server's client.
3. **A judge failure reads as "not supported".** `entail` in `claims.rs` turns every error into a score of 0. That is safe for release, but it is false information and it hides outages.
4. **One claim can cost many calls.** `assess_cited` may ask the checker about single passages, joined windows and the whole text in turn.
5. **Redirects are not switched off.** No redirect setting was found in `crates/lumen-llm/src`, and the HTTP library follows redirects by default. A redirect could carry the text to another host.
6. **Two book pages are wrong.** `security.md` says checking is always local, and `models.md` says `LUMEN_NO_LLM` stops the judge.

Items 1, 2, 5 and 6 are fixed in the first build PR, before any new feature.

## What the judge can and cannot gain

If the judge were right equally often on supported and unsupported claims inside the band, the average balanced accuracy on all dev claims would be (estimate):

| Band | Claims sent | Local only | Judge right 75% | 80% | 85% | Always right |
| --- | --- | --- | --- | --- | --- | --- |
| `[0.3, 0.9)`, shipped | 17% | 68.2 | 70.8 | 71.7 | 72.5 | 75.1 |
| `[0.1, 0.95)` | 30% | 68.2 | 72.8 | 74.3 | 75.8 | 80.3 |
| `[0.05, 0.99)` | 51% | 68.2 | 74.1 | 76.6 | 79.2 | 86.8 |
| every claim | 100% | 68.2 | 75.0 | 80.0 | 85.0 | 100 |

- **The shipped band is too narrow.** Even a perfect judge stops at 75.1, below the 77.1 that P-B11 asks for.
- **77.1 is hard inside the cap.** P-B11 allows at most half of the claims to be sent. Near that limit the judge must be right on about 82% of the claims sent. The best systems on the public board reach 79.5 on all claims, and the claims sent are the hard ones. Missing 77.1 is a likely outcome and would be reported as a miss.
- **A clear gain over local-only is realistic.** The local checker is right on about 66% of the claims in the wide band. A judge that is right on 72% would add about 4 points.

The band is therefore fitted for each judge, on dev-A only, with at most 48% of dev-A sent so that dev-B stays under half.

## Chosen design

### 1. Turning it on

All of these must hold, or nothing is sent:

1. The operator has set up a judge: address, model, key variable, prices and spend limits.
2. `LUMEN_NO_LLM` is not set.
3. The collection's policy allows it. A judge on the same machine works under `local_only`. Any other address needs `remote_allowed`, including a server on the local network. `no_llm` blocks both.
4. For a remote judge, the collection has its own consent to checking by that judge. `remote_allowed` alone is not enough, because it was given for writing answers.
5. The request asks for the new assurance `judge`, or the collection has chosen it as its default.

Consent stores who gave it, when, the address, the model, the redaction version and the hidden-terms list. A change to any of them makes it stale and sending stops until it is given again. The share card already works this way.

`/v1/verify` and the proxy can check text that belongs to no collection. For those a remote judge is refused unless the operator sets `verify.judge.allow_without_collection`, which is off by default.

The policy, consent and no-LLM switch travel together as one `JudgePermit` value. The judge cannot be called without one, and only one function can create it. A forgotten check then fails to compile instead of leaking.

### 2. What is sent

One request per claim, containing only:

- the fixed instructions,
- the claim, and the question where the claim cannot be read without it,
- the cited passages, up to 12,000 characters.

Never sent: document titles, file paths, URLs, collection or user names, trace ids, other claims, local scores or labels.

If the passages are longer than the limit, those the local checker scores highest go first. The answer "not supported" is then turned into `uncertain`, because the judge did not see everything. In the dev set about 5% of documents are longer than 8,648 characters.

Claims decided without a model, such as exact quotes, are never sent. Claims outside the band are never sent.

### 3. Redaction before sending

Claim, question and passages are redacted together with `rules-1`, plus the user's own hidden terms. If a text cannot be checked by the rules, the claim is not sent.

**Numbered markers.** Today every email becomes `[EMAIL]`. If a claim names one address and the source another, both look the same and the judge would answer "supported". For the judge, equal values get the same number and different values different ones: `[EMAIL-1]`, `[EMAIL-2]`. The table that links markers to values never leaves the machine. In addition, a masked value in the claim that is not among the masked values of the sent passages can never end as `supported`.

**What redaction does not do.** `rules-1` finds names only next to cues such as "patient:". Other names, and facts that identify someone, can remain. Stage 3 tested name taggers and none passed. The consent screen says this in plain words and shows the exact text. A user who cannot accept it should use a judge on their own machine.

Ordinary numbers and dates are not masked, so the judge can check them. Redaction of a judge on the same machine is off by default, since nothing leaves it.

### 4. What comes back

```json
{"verdict": "supported", "quote": "text copied from the passage", "confidence": 0.9}
```

| Answer | Result |
| --- | --- |
| `supported`, quote found in a sent passage, confidence at or above the fitted cut | supported |
| `supported`, but quote missing, under 12 characters, only markers, or not in the text | uncertain |
| `supported` below the fitted cut | uncertain |
| `unsupported` | not supported; `uncertain` if passages were cut |
| `uncertain`, or anything that does not match the format | uncertain |

- The quote is compared with the redacted text that was sent, after the same character clean-up and with runs of spaces joined. It is then mapped back and highlighted in the original.
- The local typed check for numbers, dates and negation still runs on the original text and still overrules. The judge can never release a claim that this check rejects.
- `uncertain` is never released as supported.
- The model's stated confidence is not shown as a probability. Research finds such values too high and weak at separating right from wrong (Xiong et al.). It is only compared with a cut fitted on dev-A.

Passages are marked as data, and instructions inside them are to be ignored. That alone is not protection, so the quote rule and the typed check stay in force, and the prereg measures planted instructions.

### 5. When something goes wrong

| Event | Result for the claim | Also |
| --- | --- | --- |
| No network, timeout, server error after 2 retries | uncertain | reason shown; breaker opens after repeated failures |
| No key, or key refused | uncertain | setup page says so; no retry |
| Spend limit reached | uncertain | no further calls in that run |
| Unknown price for a remote judge | judge does not start | |
| Redirect | uncertain | never followed |
| Policy, consent or switch says no | request refused with the reason | nothing sent |
| Returned model differs from the one in the certificate | uncertain | certificate no longer covers the answer |

Error text never contains the reply or the document. Today a parse error includes the reply.

The local result is stored next to the outcome, so the user can see what it was. It does not silently replace the judge: someone who asked for `judge` must know they did not get it.

### 6. Cost limits

- Limits per run and per month, both required for a remote judge. The money spent is stored in the database, so a restart does not reset it.
- Before each call the worst case is reserved: one token per byte of input, plus the maximum output, thinking tokens included. After the call the reservation is replaced by the real usage. A call that does not fit is not made.
- A dry run gives the number of claims and the cost before anything is sent.
- Answers are cached on disk by a hash of judge, prompt version, redaction version, claim and passages in order. The cache holds the verdict, confidence and quote position, not the text. Failures are not cached.
- Calls run in parallel, 4 at a time by default. Batch interfaces cost half at Google but take too long for an answer someone is waiting for. They suit benchmarks only.

Cost per 1,000 checked claims with 48% sent, 1,160 input and 120 output tokens each (estimate, thinking tokens excluded; prices from the vendor's page on 2026-12-22):

| Model | USD |
| --- | --- |
| gemini-3.8-flash | 0.63, and 1.27 from 2027-01-01 |
| gemini-4-hydrogen | 1.27 |
| gemini-4-carbon | 3.38 |

### 7. What the user sees and can undo

- **Before:** a preview of the exact request for a real claim of the collection, with counts of what was masked, the address, the model, the vendor's terms link and the estimated cost.
- **During:** each judged claim says "checked by <model> at <host>", with the local score, the verdict, the highlighted quote and the cost.
- **Afterwards:** a send log per collection: time, host, model, size, masked counts, cost and outcome. It holds hashes, not text.
- **Undo:** one switch stops new calls at once. A second action deletes the stored verdicts, cache entries and judge labels of the collection, and later checks are local. Text that was sent cannot be called back. The screen says so and names the vendor's retention period.

### 8. Trace and certificate

The trace records address, requested and returned model, prompt version, redaction version, settings, band and cut. A hash of these takes the place of the weights hash in the certificate's escalation binding. Any change gives a different judge, and an old certificate does not cover it.

A hosted model can change behind the same name. The certificate says "hosted, weights cannot be pinned". For a judge on the same machine, the user can give the file hash.

Results are always written as "Lumen + <model>" and never mixed with the local figures or used in the local comparison with HHEM and MiniCheck.

## How it helps the engine learn

| Use | Rule |
| --- | --- |
| **Pick what to label** | Claims where judge and local checker disagree go to the front of the *active* queue. The random audit queue is not touched, so certificates stay valid |
| **Fewer labels for an estimate** | Judge answers on a random audit sample serve as predictions in prediction-powered inference, which is already in the engine. The interval stays valid even when the judge is poor; a good judge makes it narrower. The prereg measures this |
| **Never the truth** | Judge answers are stored as `model` labels. They cannot make a label trusted, open a gate, pass a promotion rule or flip a human label |
| **Quality watch** | The judge gets the same planted controls as people, and has no weight before 20 of them |

**Not for training.** Google, OpenAI and Anthropic all restrict using their service or its output to build competing models. Judge answers are therefore tagged with their source and left out of training exports, adapters and shared packages. Answers from an open-weight model under Apache-2.0 on the user's own machine may be included if the user chooses. This is a reading of public terms, not legal advice.

## From the small laptop to bigger machines

The code path is the same everywhere. Only the address changes.

| Machine | Judge | Data leaves the machine |
| --- | --- | --- |
| Laptop with 6 GB | none by default, or a hosted one | only with a hosted judge |
| 16 GB, no GPU | Qwen3-8B Q4_K_M, a 5.03 GB file, through `llama-server` or Ollama. Slow: one to two minutes per claim is assumed, not measured. For batch work | no |
| GPU with 8 GB or more | the same model | no |
| 32 GB or more | Decido-1 26B-A4B, 26.9 GB at Q8; or a larger model | no |
| Server on the local network | any | yes, to that server, so it needs `remote_allowed` |

Lumen does not download or start the judge model. The user names an address that speaks the OpenAI format.

## Open choices

| Choice | Recommendation | Why | Source and licence |
| --- | --- | --- | --- |
| Hosted judge model | Shortlist of three in `judge_models.json`; dev-A picks | Already planned in P-B11, so no choice by taste | Prices: aistudio.google.com/docs/pricing |
| Judge for the test without a key | Qwen3-8B Q4_K_M, with Qwen3-4B Q4_K_M as the smaller candidate | Apache-2.0, official files, fits a free runner, can return a quote | `Qwen/Qwen3-8B-GGUF`, `Qwen/Qwen3-4B-GGUF`, both Apache-2.0 |
| Granite Guardian 3.3 8B as judge | No | Scores 76.5 on the board and is Apache-2.0, but answers only yes or no and its card limits it to that mode. It cannot give the required quote | `ibm-granite/granite-guardian-3.3-8b` |
| nimble-v4-max as judge | No | Its licence is non-commercial (CC BY-NC 4.0) | `docs/research/2026-12-beat-the-market-sources.md` |
| Free quota of a hosted vendor | Never use it with documents | Google may use free-quota text to improve products, and people may read it. The setup page warns about this | aistudio.google.com/docs/terms, 2026-03-23 |
| On failure: `uncertain` or local result | `uncertain`, local result shown beside it | Required by the stage bar, and honest | |
| More than half of the claims sent | Keep the cap of P-B11 | Changing it now would lower the bar. The prereg reports the judge on every claim for information | |
| Separate consent beside `remote_allowed` | Yes | Different purpose, and it covers source text for every checked claim | |

Vendor data terms, read on 2026-12-22 and not reviewed by a lawyer:

| Vendor | Trains on paid API text | Kept by default |
| --- | --- | --- |
| Google Gemini API | no; free quota yes, with regional exceptions | 55 days |
| OpenAI | no, unless opted in | up to 30 days |
| Anthropic | no | up to 30 days; flagged content up to 2 years |

## Build order after the go

1. **Safety fixes:** policy, no-LLM switch and `JudgePermit` for every place that loads a checker (answers, `/v1/verify`, consolidation, reranking, promotion, shadow, certification, command line, proxy); no redirects; error text; the two book pages.
2. **Judge call:** new request and answer format, numbered markers, quote rule, `uncertain` as its own outcome, price table, spend ledger, disk cache.
3. **Second look:** `judge` assurance, band and cut per judge, trace and certificate fields.
4. **Measuring tool:** an OpenAI-format transport on loopback for `judge_tier.py`, the new prompt, and the free-runner workflow. Then the scored run.
5. **Screens:** setup, preview, consent, send log, switch and delete.
6. **Learning uses:** active queue, `model` labels, prediction-powered estimates.

Steps 2 and 3 touch release-risk files. They need their own preregistered `release-risk.yml` measurement, showing no change when the judge is off.

### Tests that must pass

- A listener counts connections. With `local_only`, `no_llm`, `LUMEN_NO_LLM`, missing consent or stale consent, the count is 0 on every path in step 1.
- Planted emails, phone numbers, keys, card numbers and hidden terms never appear in the bytes received by the listener.
- Each row of the two outcome tables above, with a fake server.
- Spend never passes the limit with 16 parallel calls and a restart in the middle.
- With the judge off, verdicts, cuts and stored traces are byte-identical to `main`.

## Departures from the plan

- The plan calls the judge "one more `Verifier`". That interface returns one number per passage and cannot carry a quote or say "failed". The judge gets its own method next to it, used only for the second look.
- The plan asks for a verbatim quote for every verdict. A claim the source never mentions has nothing to quote, so the quote is required only for `supported`.
- The plan speaks of a remote judge. A judge on the same machine uses the same path, because it is the only form that works under `local_only`.

## What only the owner can provide

1. A paid key. `JUDGE_API_KEY` is stored in the repository secrets since 2026-12-13; whether its project is on paid billing is not known here and must be confirmed. The spending cap in the vendor's console is still open in `docs/HUMAN-TASKS.md`.
2. A budget. Suggested: USD 60 for dev, and USD 100 for the test split, to be released only if dev passes.
3. Approval of the three-model shortlist.
4. A legal look at vendor terms before the feature is advertised to companies.

Nothing in the build needs a key, and neither does the main scored test.

## Sources

- Scores of other systems: llm-aggrefact.github.io, read on 2026-12-22 (GauntletScore 79.5, Decido-1 78.5, Claude 3.5 Sonnet 77.2, Granite Guardian 3.3 76.5, GPT-4o 75.9, Qwen2.5-72B 75.6, MiniCheck-Flan-T5-L 75.0). The page has no Qwen3 entry in the part that was read.
- Stated confidence of language models: Xiong et al., arXiv 2306.13063. Mean calibration error 18% for GPT-4 on general questions, not on grounded checking.
- Bias of language-model judges: Zheng et al., arXiv 2306.05685.
- Valid estimates from imperfect predictions: Angelopoulos et al., arXiv 2301.09633; choosing what to label: Zrnic and Candès, arXiv 2403.03208.
- Benchmark: Tang et al., arXiv 2404.10774.
- Terms: aistudio.google.com/docs/terms and /docs/usage-policies; developers.openai.com/api/docs/guides/your-data; openai.com/policies/services-agreement; anthropic.com/legal/commercial-terms; privacy.claude.com article 7996866.
- Models: huggingface.co/Qwen/Qwen3-8B-GGUF, huggingface.co/Qwen/Qwen3-4B-GGUF, huggingface.co/decido-ai/decido-1-26b-a4b (Apache-2.0).

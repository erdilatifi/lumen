# Capability evaluation, addendum 2

Dated 2026-12-17. Written after the scored run 50022315527 at `main` 92ca6f5 and before any rerun. In that run three jobs produced no measurement: `compare (labels)` and `compare (memory)` were cancelled at their 30- and 60-minute timeouts with no output after the harness step started, and `compare (adapter)` was killed at its 330-minute timeout (exit 143) after training Lumen's three adapter modes and before any rival ran. None of the three wrote a results file, so no outcome of H-B, H-E, H-G or H-J was seen. This addendum changes job budgets and how the adapter job is laid out on runners. It changes no endpoint, data, rival, configuration, grid, seed, margin, metric, statistic, selection rule, pass rule or safety rule.

## B1. Why the jobs ran out of time

Profiled with `cProfile` on smoke data and timed on full-size inputs with stub text, so no score was computed.

- **labels (H-B).** Each of the 120 Crowd-Kit requests (5 seeds, 2 gaps, 3 adversary settings, selection and report data, two vote variants) started a new Python process that imported pandas and Crowd-Kit, then fitted MajorityVote, Wawa, DawidSkene, GLAD and MACE one after another. MACE (10 restarts, 50 iterations, the Crowd-Kit defaults) and GLAD took most of the fitting time. The requests ran one at a time on one of the four CPUs.
- **memory (H-E).** Each of the 111 GPTCache requests (one per seed, slice and collection) downloaded the all-MiniLM-L6-v2 ONNX model from the Hugging Face Hub into a new temporary directory and built a new ONNX session. On smoke data this setup was 97% of the job's time (318 of 329 seconds for 95 cache events). At full size the job also makes one `/v1/verify` call per distinct edited repeat (at most 3,274), each running the shipped NLI checker over a full AggreFact document; this costs 0.6 to 1.3 seconds a call on a 4-core laptop.
- **adapter (H-G, H-J).** One runner trained Lumen's head, BitFit and LoRA modes in turn (about 2 hours each for BitFit and LoRA under the 4-CPU cap, from the run's log), then would have run four static checkers over about 5,000 dev-B rows and trained plain LoRA and SetFit. That sequence cannot fit in one GitHub-hosted job, whose hard limit is 6 hours.

## B2. Harness changes that keep every number the same

- **labels.** The requests go to the Crowd-Kit worker in batches of 16, and the worker fits them in 4 processes. Each method is seeded exactly as before inside its own fit, so the posteriors are the same. On the smoke data the results file is identical to the one from 92ca6f5 apart from timing fields and the name of the smoke-only repeat check (`classic:labels` is now `classic:labels_batch`).
- **memory.** The GPTCache worker downloads the pinned model once per job into one cache directory, builds the ONNX session once per process, remembers each text's embedding within a process, and replays the requests in batches of 16 across 4 processes. Each request still gets its own fresh caches, so the answers are the same. On the smoke data the results file is identical to the one from 92ca6f5 apart from timing fields. On three full-size requests (3,394 events), the answers of the batched and parallel worker are identical to those of the 92ca6f5 worker.
- **Progress.** Every job prints a line at each stage change and every 60 seconds, with the stage, the items done against the total and the elapsed time. Every results file records the wall time of each stage under `provenance.stage_seconds`. A job that times out from now on shows how far it got.

Measured effect on the laptop, smoke data: labels 257 s to 121 s (with the smoke-only repeat check, which fits every request twice), memory 193 s to 47 s.

## B3. New job budgets

| Job | Old timeout | New timeout | Basis |
| --- | --- | --- | --- |
| labels | 30 min | 120 min | after B2, the 120 Crowd-Kit requests at full size took 1,897 seconds (32 minutes) on a 4-core laptop, timed on the requests alone with no score computed; the Lumen side took under 3 minutes; before B2 the same requests ran one at a time in a fresh interpreter each |
| memory | 60 min | 300 min | Lumen side 4 minutes and GPTCache about 23 minutes on one process at full size; up to 3,274 NLI checks of edited documents at 0.6 to 1.3 seconds each; the runner's speed relative to the laptop is not known, so the budget allows about three times the laptop estimate |

Both stay under GitHub's 6-hour job limit. A job that still times out is "not run (budget)", as the preregistration says.

## B4. The adapter job runs as preregistered shards

The adapter comparison runs as ten jobs, each with its own runner and a 330-minute timeout (the shipped-checker shard: 120 minutes), and a combining job:

- `lumen-head`, `lumen-bitfit`, `lumen-lora`: each trains one Lumen mode from the same base, trusted labels, rehearsal pack, Fisher file and seed, runs the promotion gates on it, and, if it passes the floor sets, scores dev-B and the floor sets with it.
- `shipped`: the shipped checker on dev-B and the floor sets.
- `hhem`, `minicheck-roberta`, `lettucedetect`, `alignscore`: one static checker each.
- `plain_lora`, `setfit`: one learned rival each.

Each shard writes `adapter-shard-<name>.json` with its predictions (integers, no text). The combining job then computes H-G and H-J exactly as before. Lumen's arm is the first mode in the order head, BitFit, LoRA that passes the floor sets, or the shipped checker if none does; this is the rule the single job applied, and because each mode trains from the base on its own, training them on separate runners gives the same models. `modes_tried` lists the modes up to the chosen one, as before. C14 runs in the combining job against the combined `adapter-export.json`.

A shard that writes no file is reported as such: a missing rival shard makes that rival "not run (budget)" with a pointer to its job log; a missing Lumen or shipped shard makes H-G and H-J "not run (budget)".

Basis for 330 minutes: in run 50022315527 the head mode's gates ran 56 minutes after the step started (inputs, simulation, base download, shipped scoring, training), and BitFit and LoRA training took 1 hour 58 minutes and 1 hour 59 minutes. Rival shards never started in that run, so their time is not measured; each now has a runner to itself and the most time a free runner allows with a margin for setup.

## B5. NannyML CBPE in H-D

Not changed, recorded so it is not read as a harness gap. In run 50022315527 the CBPE arm is "not run (error)": NannyML's calibration check makes a stratified 10% test split, which needs at least about 20 labelled rows with both classes, and the preregistered reference period (the audit-labelled claims of the first stream before the switch) holds 3 to 13 rows in each of the 15 drift runs. Giving CBPE a larger reference would change the data, which this addendum does not do. H-D is measured against Page-Hinkley.

## Rerun

The next scored run evaluates a new `main` commit and runs every job, as a new evaluation. No file of run 50022315527 is replaced; its results stay with that run.

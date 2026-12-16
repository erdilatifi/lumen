# Plan: keep a GPU busy every day across free services (2026-12)

Status: plan, 2026-12-16. A build session implements it (section 7). Nothing here changes the model recipe, the data or a keep rule of the beat-the-market plan.

## Why

The beat-the-market training (stages B4 and B12) ran on the free Kaggle quota only. That quota ran out on 2026-12-15 and resets on 2026-12-19, so no GPU worked for four days. The launch is planned for late December. The owner's rules stay as they are:

- free compute only, no paid GPU;
- one account per service, created by the owner, and no second Kaggle account;
- secrets are typed by the owner, into each service's own secret store;
- dataset rows and trained weights are never committed, and only dev and train splits are read.

This plan adds Modal, Lightning AI and Google Colab next to Kaggle. One trainer runs on all four. Checkpoints go to one private store, so any service can continue a run where another stopped.

## What each service gives (read on 2026-12-16)

Figures come from each service's own pages, read on 2026-12-16. Third-party summaries disagree with several of them, so they are not used. Where a page is unclear, the plan uses the lower figure and the owner checks the real figure in the dashboard after sign-up.

| | Kaggle | Modal (Starter) | Lightning AI (Free) | Colab (free) |
| --- | --- | --- | --- | --- |
| GPU | T4 x2 or one P100 | T4 at $0.000150/s (about $0.54/h); L4, A10 and larger also listed | T4 16 GB at $0.55/h or $0.88/h (two price lists; the labels did not survive the fetch) | T4 when available; "GPU types vary over time" |
| Free amount | weekly quota, "30 hours or sometimes higher", resets weekly | $30 of compute credit a month | free credits a month; 1 credit = $1 | none guaranteed; "not guaranteed and not unlimited" |
| Usable T4-hours | 30 a week | about 39 a month at 2 cores and 16 GiB ($0.76/h with CPU and memory, see below) | 17 to 27 a month if the grant is 15 credits | 0 counted; gaps only |
| Longest run | 12 h per session or Save & Run All | 24 h per call (`timeout`) | T4 session "Unlimited" on Free; a Studio sleeps after 2 or 10 min idle | at most 12 h, often less |
| Interruption | runs to the 12 h limit | GPU functions are always preemptible; Modal sends "an interrupt signal" and restarts the call on the same input | interruptible machines get 30 s (GCP) to 2 min (AWS) notice; a job stops and must be restarted by hand | runtime can end at any time; idle timeout not published |
| Launch without a browser | yes, `kaggle kernels push` | yes, `modal run --detach` | yes for jobs, `lightning job run` (free-plan eligibility not stated; checked in the smoke run) | no: the owner presses Run all |
| Secret store | Kaggle notebook Secrets add-on | `modal secret create` or the dashboard, read as environment variables | teamspace secrets (UI or SDK), read as environment variables | the Colab Secrets panel |
| Account rule | "may not have, control, or operate under more than one active Kaggle account" | not read | "You can only get credits for 1 account" | bans "using multiple accounts to work around access or resource usage restrictions" |

Modal's hourly figure includes the CPU and memory of the container. The pricing page lists CPU at $0.0000131 per physical core per second and memory at $0.00000222 per GiB per second. At 2 cores and 16 GiB that is $0.094/h and $0.128/h, so a T4 hour costs about $0.76 and $30 buys about 39 hours. The owner's brief said about 50. That figure counts the GPU alone.

Lightning's credit grant could not be read reliably. The pricing table seems to say 40 credits a month for Free. The billing FAQ gives no number, and the owner's brief says about 15. The plan budgets 15 until the dashboard shows the real grant.

Sources:

- Kaggle: [notebooks](https://www.kaggle.com/docs/notebooks) (12 h execution, T4 x2 and P100, 20 GB of `/kaggle/working` output, another notebook's output as input), [GPU tips](https://www.kaggle.com/docs/efficient-gpu-usage) (weekly quota), [datasets](https://www.kaggle.com/docs/datasets) (200 GB of private datasets), [terms](https://www.kaggle.com/terms) (effective 2025-06-22, one account).
- Modal: [pricing](https://modal.com/pricing), [budgets](https://modal.com/docs/guide/budgets), [billing](https://modal.com/docs/guide/billing) ("you must have a payment method on file"), [GPU](https://modal.com/docs/guide/gpu), [preemption](https://modal.com/docs/guide/preemption), [timeouts](https://modal.com/docs/guide/timeouts), [secrets](https://modal.com/docs/guide/secrets).
- Lightning AI: [pricing](https://lightning.ai/pricing), [billing FAQ](https://lightning.ai/docs/platform/overview/faq/billing), [FAQ](https://lightning.ai/docs/platform/overview/faq), [interruptible machines](https://lightning.ai/docs/platform/build/ai-studio/interruptible-machines), [jobs](https://lightning.ai/docs/platform/inference/batch-jobs/submit-jobs), [secrets](https://lightning.ai/docs/platform/build/ai-studio/managed-secrets), [auto-sleep](https://lightning.ai/docs/platform/build/ai-studio/auto-sleep), [Drive](https://lightning.ai/docs/platform/data/drive).
- Colab: [FAQ](https://research.google.com/colaboratory/faq.html).
- Hugging Face: [storage limits](https://huggingface.co/docs/hub/storage-limits), [tokens](https://huggingface.co/docs/hub/security-tokens), [upload guide](https://huggingface.co/docs/huggingface_hub/guides/upload), [`HfApi.create_commit`](https://huggingface.co/docs/huggingface_hub/package_reference/hf_api).
- Google Drive: [storage](https://support.google.com/drive/answer/2375123), [upload limits](https://knowledge.workspace.google.com/admin/drive/storage-and-upload-limits-for-google-workspace).

Two facts limit the plan:

- **Modal needs a payment method on file to use a GPU.** "Free only" therefore depends on the budget cap. The workspace usage limit is set to $30, so the spend limit after credits is $0. Modal "stops workloads that would incur additional out-of-pocket charges". The owner enters the card and sets the limit; no session does either.
- **Colab free does not promise background runs.** The FAQ says Colab "prioritizes users who are actively programming in a notebook" and lists background execution under paid plans. Colab is used only while the owner has the tab open.

## 1. One portable trainer

The training code stays as it is: `benchmarks/train/btm/student.py` and `train_b2.py` on the batch-2 branch. Today they hard-code `/kaggle/working` and `/kaggle/input`, and they resume from a `state.pt` found under `/kaggle/input`. The portable layer wraps them without changing the loop's arithmetic.

**Environment detection** (`benchmarks/train/portable/env.py`):

| Service | Detected by | Work dir | Scratch |
| --- | --- | --- | --- |
| Kaggle | `KAGGLE_KERNEL_RUN_TYPE` is set | `/kaggle/working` | `/kaggle/temp` |
| Modal | `MODAL_TASK_ID` is set | `/root/work` | container disk |
| Lightning | `LIGHTNING_CLOUD_PROJECT_ID` or `/teamspace` exists | `/teamspace/studios/this_studio/work` or the job dir | `/tmp` |
| Colab | `COLAB_RELEASE_TAG` is set, or `google.colab` imports | `/content/work` | `/content` |
| local | none of the above | a temp dir | CPU only, used by the tests |

The build session confirms each variable name in the smoke run (section 7) and records what it saw. `env.py` returns one `Env` record: the service name, the paths, the GPU name and count, and a `secret(name)` reader. On Kaggle, that reader uses `kaggle_secrets.UserSecretsClient`. On Colab it uses `google.colab.userdata`. Elsewhere it uses `os.environ`. The trainer reads paths only from `Env`, never from constants.

**Same dependencies everywhere.**

- `benchmarks/train/portable/requirements.txt` pins exact versions with hashes: `torch`, `transformers`, `tokenizers`, `datasets`, `huggingface_hub`, `onnx`, `onnxruntime`, `sentencepiece`, `numpy`, `pandas`, `pyarrow`.
- Every service installs it with `pip install --require-hashes -r` before training. Kaggle's image is updated "about every two weeks", so its preinstalled packages are not trusted.
- The torch build is pinned to one CUDA wheel that runs on T4 (sm_75) on all four services.
- `train.json` records `pip freeze`, the driver and CUDA versions, and the GPU name.

**Same hardware class.** Every run uses one T4 per job, in fp16 autocast, as today. Kaggle's T4 x2 runs two jobs side by side, one per GPU, which is how `student.run` works now. A larger GPU on Modal is not used. A different GPU would change the timing, and with fp16 it could also change the numbers.

**Deterministic seeds.** The data order is already fixed. It comes from `SEED_DATA`, the job's `seed` and `SEED_FLIP`, and the `plan` hash (repo, revision, rate, batches, targets) guards it. Two things are added:

- `state.pt` also stores the Python, NumPy, torch CPU and CUDA RNG states. After a resume, dropout draws the same masks as a run that never stopped. Old `state.pt` files without them still load, and the run's `train.json` records `rng_restored: false`.
- `torch.backends.cudnn.benchmark = False` and `torch.use_deterministic_algorithms(True, warn_only=True)`. Warnings are logged, not fatal, so the recipe does not change.

**What stays comparable.** On CPU, a run that is stopped and resumed gives bit-identical weights to one that never stopped. A test proves it (section 7). On GPUs, kernels can differ between driver versions, so two services can drift by rounding. The smoke run measures that drift: the loss at step 200 on Kaggle and on Modal, from the same checkpoint. The finished model is judged only by the existing keep rules on dev, never by "it matched another service".

## 2. Shared checkpoints and resume

**Recommended store: one private Hugging Face model repository** (for example `<owner>/lumen-train-state`), plus one private dataset repository for the training data (section 3).

| | Hugging Face private repo | Google Drive | Kaggle private dataset |
| --- | --- | --- | --- |
| Free space | 100 GB private | 15 GB, shared with Gmail and Photos | 200 GB private |
| Unattended access from Modal and Lightning | yes, one token | needs an OAuth refresh token or a service account in every service | needs the owner's Kaggle API key in every service |
| Token scope | a fine-grained token with write on named repos only | whole Drive, unless a separate app is set up | the whole Kaggle account |
| Atomic lock | `create_commit(parent_commit=...)` fails if the branch moved | none | none (a new version every time) |
| Hash on file | LFS pointers carry the SHA-256 | MD5 only | none exposed |
| Write speed | 5 GB in minutes | 750 GB a day limit, slow single stream | a new dataset version takes minutes and blocks |

Hugging Face is the only option with a token limited to two repositories and a compare-and-swap commit. Drive is too small for the teacher: its `state.pt` is about 5 GB, and two kept copies plus the data pass 15 GB. A Kaggle dataset would put the owner's full Kaggle key into Modal and Lightning.

**Layout in the repository:**

```
runs/<run-name>/lock.json        holder, service, started, heartbeat, expires
runs/<run-name>/latest.json      step, file, sha256, plan, deps hash, service, time
runs/<run-name>/state-<step>.pt  model, optimiser, schedule, scaler, rng, plan, step
runs/<run-name>/done/            fp32/, model.onnx, tokenizer, train.json once finished
```

**Checkpoint rules:**

- A checkpoint is written every 30 minutes of wall time, at a step boundary.
- A checkpoint is also written on SIGTERM or SIGINT, and when the run nears its time limit (`stop_at`, as today), on Kaggle, Colab and Modal.
- The signal handler only sets a flag. The loop sees it at the next step, saves, uploads, releases the lock and exits with a non-zero code. Modal then restarts the call, and the restart resumes.
- The grace period is not published for Modal, and Lightning gives 30 s to 2 min. The teacher's 5 GB upload does not fit in that time. A save on a signal is therefore best effort, and the 30-minute checkpoint bounds the loss to about 30 minutes of GPU time.
- Upload runs in a background thread, so training goes on while a checkpoint uploads. A new checkpoint waits until the previous upload has finished.
- The two newest `state-*.pt` files are kept and older ones are deleted. Deleted files still count against storage while history refers to them, so `super_squash_history` runs once a day on the state repository.

**Resume.**

1. On start, the trainer reads `latest.json`.
2. It downloads the named file and checks its SHA-256 against `latest.json` and against the LFS pointer. A mismatch stops the run and changes nothing.
3. It checks `plan` as today, then loads the file.
4. With no `latest.json`, it falls back to today's `/kaggle/input` search. The paused teacher is then picked up once, and then copied to the store (section 5, step 0).

**Lock.** Two services must never train the same run.

- **Acquire.** Read `lock.json` and the branch head. If the lock is missing, or its `expires` has passed, commit a new lock with `parent_commit` set to the head just read. If that commit fails because the head moved, read again and decide again. A lock held by someone else ends the attempt: the job prints the holder and exits 0.
- **Heartbeat.** Every 5 minutes, re-commit `lock.json` with a new `expires` 20 minutes ahead, again with `parent_commit`. If a heartbeat fails because someone else holds the lock, the trainer stops at once without writing a checkpoint. Its work since the last checkpoint is lost, which is safe.
- **Checkpoint commit.** It writes `state-<step>.pt`, `latest.json` and the renewed `lock.json` in one `create_commit`, so a checkpoint can only land while this holder owns the lock.
- **Release.** On a clean exit, `lock.json` is set to expired. A hard kill leaves the lock to expire within 20 minutes.
- **Jobs on one machine.** Kaggle's two workers take locks on different run names, so they never block each other.

## 3. Data handling

- **Where the rows live.** Training rows go in one private Hugging Face dataset repository (for example `<owner>/lumen-train-data`). They are never committed to `erdilatifi/lumen`. This covers the B3 clean items, the floor-filtered sets and the written `g`, `b4` and `d` JSONL files. SNLI, MultiNLI, VitaminC and Open-Jev are still downloaded from their own Hub repositories at the pinned revisions already in `train_b2.py`. Today the B3 items sit in Kaggle kernel outputs, and step 0 of the runbook copies them once.
- **Manifest.** The data repository holds a `manifest.json`. It lists each source, its revision, licence, split and row count, and a `research_only` flag.
- **Decido-1 labels.** Arm `t` (`teacher_items`) and any row labelled by Decido-1 are marked `research_only: true`. A run that reads such rows writes `research_only: true` into its `train.json` and `latest.json`. The build adds a check to the packaging step (R3 or B9) that refuses an export marked `research_only`. Per the owner's decision of 2026-12-13, shipped models never learn from Decido-1's labels. Distillation in B4 uses the DeBERTa-v3-large teacher, which is trained on gold labels only, so its soft labels are allowed.
- **Splits.** The loaders accept split names only from an allow-list: `train` for SNLI, MultiNLI, VitaminC and Open-Jev, and `validation_matched` for the MultiNLI check set. Any other name stops the run. AggreFact is not read by the trainer. Dev scoring stays in `score_b2.py` and the `aggrefact` workflow on dev. The test split and the lock split are never read here.
- **Licence check.** The rows used are those the beat-the-market plan's B0 cleared:
  - SNLI (CC BY-SA 4.0);
  - MultiNLI (mostly OANC);
  - VitaminC (CC BY-SA 3.0);
  - Open-Jev (CC0, its WANLI part CC BY 4.0);
  - B3 items generated from Wikinews, Wikipedia, the Rust docs and rmcp.

  Private storage and private training do not "Share" the rows. The CC 4.0 licences define Share as "to provide material to the public" ([CC BY-ND 4.0 legal code](https://creativecommons.org/licenses/by-nd/4.0/legalcode.en)). This holds even for a No-Derivatives source, as long as the repository stays private and no adapted rows are published. Whether a model trained on a given source may ship is decided by B0 and ADR 0019 before B9, not by this plan. ADR 0019 takes no legal position, and neither does this plan.

  Service terms: this session read the account rules and Colab's list of disallowed activities, and training a classifier is not on it. It did not read the content-licence clauses of the Modal, Lightning and Hugging Face terms of service. The owner reads them before the first upload; section 6 lists this.

## 4. Secrets

The repository never holds a token. Nor do logs or chat. The trainer reads tokens only through `Env.secret()`, never prints them, and sets `HF_HUB_DISABLE_PROGRESS_BARS=1` so no URL with a signed query ends up in a log. The owner types every value.

| Where | Secret name | Holds | Set by |
| --- | --- | --- | --- |
| Hugging Face | (the token itself) | one fine-grained token, `repo.write` on the two private repositories only | owner, Settings → Access Tokens |
| Kaggle | `HF_TOKEN` | that token | owner, notebook editor → Add-ons → Secrets, attached to each training notebook |
| Modal | Secret `lumen-train-hf`, key `HF_TOKEN` | that token | owner, modal.com/secrets (or `modal secret create` typed by the owner) |
| Lightning | teamspace secret `HF_TOKEN` | that token | owner, Teamspace settings → Secrets |
| Colab | `HF_TOKEN`, notebook access on | that token | owner, the key icon in the left bar |
| Laptop | Modal CLI token | written by `modal token new` (browser sign-in) | owner runs it once |
| Laptop | Lightning CLI login | written by `lightning login` (browser sign-in) | owner runs it once |
| Laptop | Kaggle API token | exists already | none |

Non-secret settings are plain environment variables, set in the launch scripts: `LUMEN_TRAIN_STATE_REPO`, `LUMEN_TRAIN_DATA_REPO` and `LUMEN_RUN`. No GitHub Actions secret is added, because training does not run from CI.

**Modal spending cap.** At modal.com/settings/usage, set the workspace usage limit to $30, which leaves a spend limit of $0 after credits. Do this before the first `modal run`. The smoke run checks that the dashboard shows it.

## 5. Rotation runbook

**Order each week:** Kaggle first, because its quota resets on Saturday 2026-12-19, then 2026-12-26. When the quota page shows it spent, Modal runs unattended. Lightning comes next, and Colab fills gaps only when the owner is at the screen. Several services can run at once on different run names; the lock forbids only two on the same run.

**Step 0, once:** copy the paused state into the store.

- A Kaggle CPU kernel (no GPU quota) takes `lumen-btm-b4-teacher-r2` as input.
- It uploads `btm-b4-teacher-s0/state.pt` (step 18,755 of 23,590) and `btm-g-base-f3-s3/state.pt` (step 5,093 of 12,642).
- It writes their `latest.json` with SHA-256, and copies the B3 items into the data repository.

Positions are from the batch-2 hand-over notes.

**Who presses what:**

| Action | Kaggle | Modal | Lightning | Colab |
| --- | --- | --- | --- | --- |
| Start a run | session: `python benchmarks/train/portable/launch.py kaggle --run <name>` (writes the kernel folder, then `kaggle kernels push`) | session: `modal run --detach benchmarks/train/portable/modal_app.py --run <name>` | session: `lightning job run <name> "..." --machine T4` if the free plan allows jobs; else the owner starts a T4 Studio and pastes one command | owner: open `benchmarks/train/portable/colab.ipynb` from GitHub, Runtime → T4, Run all, keep the tab open |
| Attach secret | owner, once per notebook (the smoke run checks whether it survives an API push) | owner, once | owner, once | owner, once |
| Restart after interruption | session pushes again | automatic (Modal restarts the input) | session re-runs the job command | owner presses Run all |
| See progress | `kaggle kernels status`, then the log | `modal app logs` | `lightning job logs --follow` | the notebook |
| See spend | Kaggle quota in account settings | Modal usage page | Lightning billing page | none |

The orchestrating session reads `latest.json` and `lock.json` once a day, or when a run reports. It starts the next run on whichever service has quota. It never polls in a loop.

**Hours needed.** These are estimates, not measurements:

| Work left | T4-hours | Basis |
| --- | --- | --- |
| B4 teacher, 4,835 steps left | 1.5 | batch-2 note: 7,838 steps in about 1.8 h |
| B4 extra seeds (f3-s3 rest, f6-s2, f6-s3) | 8 to 12 | base-size runs; the time per step is not recorded |
| B4 distillation into the students | 6 to 12 | B4's own estimate of 20 to 30 h, minus the teacher already done |
| B12 QLoRA tier | 30 to 50 | B12's own estimate |
| One redesign reserve (each stage may use one) | 15 to 35 | half of the above |
| **Total** | **about 60 to 110** | |

**Hours available,** with Colab counted as zero:

| Window | Kaggle | Modal | Lightning | Cumulative |
| --- | --- | --- | --- | --- |
| 2026-12-16 to 12-18 | 0 (spent) | up to 39 (December credit) | 17 to 27 | 39 to 66 |
| 2026-12-19 to 12-25 | 30 | (December credit continues) | | 69 to 96 |
| 2026-12-26 to 12-31 | 30 | January credit from 2027-01-01 | January grant | 99 to 126 |

Whether Kaggle's T4 x2 uses the weekly quota at one or two hours per wall-clock hour is not stated on the pages read. The owner's quota page shows it after the first run of the week.

**Expected finish.** B12 trains on B4's data and starts after B4, so the stages run in order. In the central case (about 85 T4-hours), the last B12 run finishes around 2026-12-26, which leaves a few days to measure and release. In the high case (110 hours, both redesigns used), it finishes around 2026-12-30, still within the free budget. If B12 alone needs more than 50 hours, the orchestrator tells the owner before spending January credit. The beat-the-market plan already requires asking before any paid compute.

**A GPU every day.**

| Date | Kaggle | Modal | Lightning | Colab |
| --- | --- | --- | --- | --- |
| 12-16 to 12-18 | step 0 (CPU) | teacher resume, then f3-s3 | f6-s2 (interruptible) | f6-s3 if the owner is in |
| 12-19 to about 12-22 | distillation students, two at a time | B4 leftovers | | |
| about 12-22 to 12-25 | B12 QLoRA | B12 (if Kaggle is spent) | B12 evaluation | gaps |
| 12-26 to 12-31 | B12 finish, redesign if needed | January credit only if needed | January grant | gaps |

## 6. Owner checklist

| Service | Account | Verification | Spending cap | Secrets to add | How runs start |
| --- | --- | --- | --- | --- | --- |
| Hugging Face | existing | none | not needed; private repos are free up to 100 GB | create two private repos, then one fine-grained token with write on those two only | n/a |
| Kaggle | existing | phone (already done; GPUs need it) | none; the quota stops by itself | `HF_TOKEN` in the Secrets add-on of each training notebook | CLI by the session |
| Modal | new, one account | a payment method on file is required to use a GPU (per Modal's docs); the owner enters it | usage limit $30, so the spend limit is $0, at modal.com/settings/usage, **before** the first run | Secret `lumen-train-hf` with key `HF_TOKEN`; then `modal token new` on the laptop | CLI by the session, unattended |
| Lightning AI | new, one account | a non-virtual phone number | not needed on Free (credits only); note the monthly grant shown | teamspace secret `HF_TOKEN`; then `lightning login` on the laptop | CLI by the session if free jobs work; else one click in a Studio |
| Colab | existing Google account | none | not needed | `HF_TOKEN` in the Secrets panel, notebook access on | owner clicks Run all, tab stays open |
| All | read the content and licence clauses of the Modal, Lightning and Hugging Face terms before the first upload | | | | |

## 7. Build brief (for the build session)

**Branches.** The portable layer is generic and lands on `main` in its own PR. Its hook into `student.py` and `train_b2.py` lands on the batch-2 training branch, because those scripts are not on `main` and the kernels are pushed from there. The batch-2 session is told before either change.

**Files:**

- `benchmarks/train/portable/__init__.py`
- `env.py`: detection, paths, `secret()`.
- `store.py`: Hub client with `acquire`, `heartbeat`, `release`, `save_checkpoint` (background upload, one commit with `latest.json` and the lock), `latest`, `fetch` (SHA-256 check), `prune` and `squash`.
- `checkpoint.py`: `Checkpointer(every=1800)` with a signal flag, plus the RNG state save and restore.
- `data.py`: split allow-list, manifest reader, `research_only` propagation.
- `requirements.txt`: hashed pins.
- `launch.py`: writes the Kaggle kernel folder (reuses `push.py`'s module inlining) and calls `kaggle kernels push`; also launches Lightning jobs.
- `modal_app.py`: one function on `gpu="T4"`, `cpu=2`, `memory=16384`, `timeout=86400`, with Secret `lumen-train-hf`.
- `colab.ipynb`: three cells (install, read the secret, run).
- `copy_state.py`: step 0.
- `README.md`: the runbook in short.
- Hook in `student.train`: paths from `Env`, resume through `store.latest()` and then `/kaggle/input`, a `Checkpointer.maybe(step)` call at the step boundary, and the RNG state in `state.pt`. No other change in `train`: same loss, scaler, schedule and batches.
- Packaging guard: refuse an export whose `train.json` has `research_only: true`.

**Tests** (in `python/tests/` or `benchmarks/train/portable/tests/`, CPU only, under a minute, no network):

1. **Resume equals no resume.** Use a tiny model (a 2-layer BERT config built in code, random weights) on 64 synthetic pairs. One run goes 40 steps straight through. Another stops at step 17 by a simulated SIGTERM and resumes from the saved file. The weights, optimiser state and loss sequence must be bit-identical.
2. **Old state file.** A `state.pt` without RNG keys loads and records `rng_restored: false`.
3. **Plan mismatch.** Changing one target stops the resume with the existing message.
4. **Lock.** A fake store implements `parent_commit` semantics. Two holders race: exactly one acquires. An expired lock can be taken. A heartbeat by a holder that lost the lock stops training without writing.
5. **Hash check.** A corrupted download is refused, and nothing is loaded.
6. **Splits.** `test`, `lock` and any AggreFact name are refused.
7. **research_only.** It propagates from the manifest to `train.json`, and the packaging guard refuses it.
8. **Secrets.** `Env.secret()` output never appears in captured logs. The test checks this with a sentinel value.

**Smoke run per service** (owner secrets in place, about 15 minutes of GPU each):

- Run `smoke-<service>`: `deberta-v3-small` on 2,000 pairs, checkpoint every 2 minutes, then a forced stop and a resume on the same service.
- Then resume the Kaggle smoke checkpoint on Modal, and record the loss at step 200 on each.
- Check that the lock blocks a second start of the same run name.
- Record for each service: the detected environment variables, whether the Kaggle secret survives an API push, whether Lightning free jobs run from the CLI, the Modal budget shown, and the real T4-hour cost.
- Write the results to `benchmarks/train/portable/smoke-2026-12.md`, with no data rows.

**Done when:**

- the tests pass in CI;
- each of the four services completes its smoke run, or the blocker is recorded with the owner's action that clears it;
- the teacher resumes from the store on a non-Kaggle service and reaches its next checkpoint;
- the runbook in `README.md` matches what was done;
- no token, dataset row or weight is in the diff or in any log committed.

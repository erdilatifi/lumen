# Plan: keep a GPU busy every day across free services (2026-12)

Status: plan, 2026-12-16, revised 2026-12-17 (Modal dropped, MCP server added). `python/lumen_lab/trainmcp/` implements the launch side and the lock (section 7); the trainer work is still to do. Nothing here changes the model recipe, the data or a keep rule of the beat-the-market plan.

## Why

The beat-the-market training (stages B4 and B12) ran on the free Kaggle quota only. That quota ran out on 2026-12-15 and resets on 2026-12-19, so no GPU worked for four days. The launch is planned for late December. The owner's rules stay as they are:

- free compute only, no paid GPU (the one later exception is paid-product training, see the commercial-use decision below);
- one account per service, created by the owner, and no second Kaggle account;
- secrets are typed by the owner, into each service's own secret store;
- dataset rows and trained weights are never committed, and only dev and train splits are read;
- trained weights are private (owner, 2026-12-17): they are not published, so nobody can copy the capability. Checkpoints and finished models stay in private repositories and private kernels.

This plan uses Kaggle first, Lightning AI second and Google Colab third. One trainer runs on all three. Modal was in the 2026-12-16 version and is dropped: the owner reported on 2026-12-17 that it is not working. Checkpoints go to one private store, so any service can continue a run where another stopped.

## What each service gives (read on 2026-12-16 and 2026-12-17)

Figures come from each service's own pages. Third-party summaries disagree with several of them, so they are not used. Where a page is unclear, the plan uses the lower figure and the owner checks the real figure in the dashboard after sign-up.

| | Kaggle | Lightning AI (Free) | Colab (free) |
| --- | --- | --- | --- |
| GPU | T4 x2 (`NvidiaTeslaT4`) | T4 16 GB, listed at $0.55/h | T4 when available; "GPU types vary over time" |
| Free amount | weekly quota; `kaggle quota` shows what is left | free credits a month, number not published for Free; 1 credit = $1 | none guaranteed |
| Usable T4-hours | 30 a week | 17 to 27 a month if the grant is 15 credits | 0 counted; gaps only |
| Longest run | 12 h per session or Save & Run All | Jobs: T4 "session limit" is "Unlimited"; Studios "require restart every 4 hours" | at most 12 h, often less |
| Concurrent GPUs | two, on one T4 x2 kernel | "Up to 2 concurrent GPUs" | one |
| Launch without a browser | yes, the official `kaggle` API | yes, the official `lightning-sdk` (whether Free may run Jobs is not stated) | no: an open notebook tab |
| Secret store | Kaggle notebook Secrets add-on | teamspace secrets | the Colab Secrets panel |
| Account rule | "may not have, control, or operate under more than one active Kaggle account" | no clause found; one account anyway | bans "using multiple accounts to work around access or resource usage restrictions" |

Lightning's credit grant could not be read. The pricing page's "Free credits" row shows numbers for the paid plans only, and the billing FAQ gives none. The plan budgets 15 until the dashboard shows the real grant.

### What the terms say about automated use and purpose

| Service | What the terms say | What the plan does |
| --- | --- | --- |
| Kaggle [terms](https://www.kaggle.com/terms) and [AUP](https://www.kaggle.com/aup) (effective 2025-06-22) | No crawling or scraping of pages, "through use of manual or automated means". The AUP bans cryptomining, "server farming" and "activity unrelated to ML data science". Use is limited to "your own internal, personal, non-commercial use". | Only Kaggle's own API and CLI, only training, no polling loops. See the open point below. |
| Lightning AI [terms](https://lightning.ai/legal/terms-and-conditions) | 2.5(g) lists scraping pages with automated software as a harmful act, forbids use "in any way not expressly permitted", and forbids "commercial activities and/or sales without Lightning AI's prior written consent". Your training data and models stay yours (4.2). | Only the documented SDK and CLI. See the open point below. |
| Colab [FAQ](https://research.google.com/colaboratory/faq.html) and [terms](https://research.google.com/colaboratory/tos_v5.html) | The free tier forbids, among others, SSH and remote desktops, "bypassing the notebook UI to interact primarily via a web UI" and distributed computing workers. No rule names agents or MCP clients. The FAQ says Colab "prioritizes users who are actively programming in a notebook". | Only Google's own [colab-mcp](https://github.com/googlecolab/colab-mcp), on a notebook the owner has open and is watching. No tunnel, server or SSH. |

### colab-mcp supply chain (decision 2026-12-17)

The build reported that colab-mcp's `uv.lock` holds outdated packages with advisories, and that what `uvx` downloads was not scanned. Both were checked on 2026-12-17 against OSV, and SkillSpector scanned the pinned source (`b85ab6ec`, tag v1.0.2).

- **The lock is not what runs.** `uvx --from git+...` installs from `pyproject.toml` and ignores `uv.lock`. The lock has 24 packages with advisories (`authlib`, `pyjwt`, `tornado`, `starlette`, `mcp` 1.26.0 and others) and SkillSpector's CRITICAL and HIGH findings are exactly these. None is installed by `uvx`.
- **What `uvx` installs.** A fresh resolution gives 115 packages. One has advisories: `fastmcp` 2.14.5, which colab-mcp pins with `==`. Its advisories are GHSA-vv7q-7jx5-f767 (OpenAPI provider SSRF and path traversal, critical), GHSA-rww4-4w9c-7733 (OAuth proxy missing consent check, high) and GHSA-m8x7-r2rg-vh5g (command injection in the Gemini CLI install command, moderate). All three are fixed in 3.2.0.
- **Reachable?** No. colab-mcp's source uses `FastMCP`, a proxy and middleware over stdio, plus its own local WebSocket (token and origin checked). It uses no OpenAPI provider, no OAuth proxy and no `fastmcp install`.
- **No newer commit.** Upstream `main` is `b9ab3899`, a README change after v1.0.2. It still pins `fastmcp==2.14.5`, so there is nothing newer to pin.
- **`--with` or an override to a patched `fastmcp` does not work.** A plain `--with fastmcp>=3.2` conflicts with the `==` pin. Forcing `fastmcp` 3.2.0 with an overrides file installs and answers `initialize`, but `Context.set_state` became a coroutine in 3.x and colab-mcp calls it without `await`, so the session token and port are never stored and the notebook connection cannot work.
- **SkillSpector, read by hand.** 38 findings: 31 are the dependency advisories above (in `uv.lock` and `pyproject.toml`); 6 "credential access" hits are package names in `uv.lock`; one "hidden artifact" is the repository's own `.githooks/pre-commit`, which `uvx` never runs. The scan found nothing in `src/` (no subprocess, `eval`, or outbound call beyond opening Colab in the browser).

**Decision: use colab-mcp, pinned to `b85ab6ec`, with `uvx --exclude-newer 2026-12-17T00:00:00Z`.** The date freezes the library resolution to the one scanned, so a later release cannot enter unreviewed. The only advisory in that set is unreachable in this use. Hold colab-mcp instead if upstream ships a version that no longer pins `fastmcp==2.14.5`: then bump the commit, rescan and move the date. Recheck on 2027-01-15.

**Commercial use (owner, 2026-12-17).** The free tiers in this plan are used for open-source and research work only. Weights trained on them never go into a paid product. Weights for a paid product are trained later, on compute whose terms allow commercial use, which likely means paying for it. No permission is requested from Kaggle or Lightning. Keeping weights private does not change any of this: the terms are about what the service is used for, not about publication.

One point is still open before B9: a checker that ships to users' machines can be copied from there, so a model stays private only if it runs on machines the owner controls.

Sources:

- Kaggle: [notebooks](https://www.kaggle.com/docs/notebooks) (12 h execution, 20 GB of `/kaggle/working` output, another notebook's output as input), [GPU tips](https://www.kaggle.com/docs/efficient-gpu-usage) (weekly quota), [datasets](https://www.kaggle.com/docs/datasets) (200 GB of private datasets), [kaggle-cli](https://github.com/Kaggle/kaggle-cli) (`quota`, `kernels push`, `machine_shape`).
- Lightning AI: [pricing](https://lightning.ai/pricing), [billing FAQ](https://lightning.ai/docs/platform/overview/faq/billing), [Python Job reference](https://lightning.ai/docs/platform/developers/reference/python/job), [authentication](https://lightning.ai/docs/platform/developers/reference/python/auth), [secrets](https://lightning.ai/docs/platform/build/ai-studio/managed-secrets).
- Colab: [FAQ](https://research.google.com/colaboratory/faq.html), [colab-mcp](https://github.com/googlecolab/colab-mcp).
- Hugging Face: [storage limits](https://huggingface.co/docs/hub/storage-limits), [tokens](https://huggingface.co/docs/hub/security-tokens), [upload guide](https://huggingface.co/docs/huggingface_hub/guides/upload), [`HfApi.create_commit`](https://huggingface.co/docs/huggingface_hub/package_reference/hf_api).
- Google Drive: [storage](https://support.google.com/drive/answer/2375123), [upload limits](https://knowledge.workspace.google.com/admin/drive/storage-and-upload-limits-for-google-workspace).

One fact limits the plan: **Colab free does not promise background runs.** The FAQ lists background execution under paid plans. Colab is used only while the owner has the tab open.

### Considered and not used

- Google TPU Research Cloud: considered, deferred by owner (2026-12-17).

## 1. One portable trainer

The training code stays as it is: `benchmarks/train/btm/student.py` and `train_b2.py` on the batch-2 branch. Today they hard-code `/kaggle/working` and `/kaggle/input`, and they resume from a `state.pt` found under `/kaggle/input`. The portable layer wraps them without changing the loop's arithmetic.

**Environment detection** (`benchmarks/train/portable/env.py`):

| Service | Detected by | Work dir | Scratch |
| --- | --- | --- | --- |
| Kaggle | `KAGGLE_KERNEL_RUN_TYPE` is set | `/kaggle/working` | `/kaggle/temp` |
| Lightning | `LIGHTNING_CLOUD_PROJECT_ID` or `/teamspace` exists | `/teamspace/studios/this_studio/work` or the job dir | `/tmp` |
| Colab | `COLAB_RELEASE_TAG` is set, or `google.colab` imports | `/content/work` | `/content` |
| local | none of the above | a temp dir | CPU only, used by the tests |

The build session confirms each variable name in the smoke run (section 7) and records what it saw. `env.py` returns one `Env` record: the service name, the paths, the GPU name and count, and a `secret(name)` reader. On Kaggle, that reader uses `kaggle_secrets.UserSecretsClient`. On Colab it uses `google.colab.userdata`. Elsewhere it uses `os.environ`. The trainer reads paths only from `Env`, never from constants.

**Same dependencies everywhere.**

- `benchmarks/train/portable/requirements.txt` pins exact versions with hashes: `torch`, `transformers`, `tokenizers`, `datasets`, `huggingface_hub`, `onnx`, `onnxruntime`, `sentencepiece`, `numpy`, `pandas`, `pyarrow`.
- Every service installs it with `pip install --require-hashes -r` before training. Kaggle's image is updated "about every two weeks", so its preinstalled packages are not trusted.
- The torch build is pinned to one CUDA wheel that runs on T4 (sm_75) on all three services.
- `train.json` records `pip freeze`, the driver and CUDA versions, and the GPU name.

**Same hardware class.** Every run uses one T4 per job, in fp16 autocast, as today. Kaggle's T4 x2 runs two jobs side by side, one per GPU, which is how `student.run` works now. A larger GPU is not used. A different GPU would change the timing, and with fp16 it could also change the numbers.

**Deterministic seeds.** The data order is already fixed. It comes from `SEED_DATA`, the job's `seed` and `SEED_FLIP`, and the `plan` hash (repo, revision, rate, batches, targets) guards it. Two things are added:

- `state.pt` also stores the Python, NumPy, torch CPU and CUDA RNG states. After a resume, dropout draws the same masks as a run that never stopped. Old `state.pt` files without them still load, and the run's `train.json` records `rng_restored: false`.
- `torch.backends.cudnn.benchmark = False` and `torch.use_deterministic_algorithms(True, warn_only=True)`. Warnings are logged, not fatal, so the recipe does not change.

**What stays comparable.** On CPU, a run that is stopped and resumed gives bit-identical weights to one that never stopped. A test proves it (section 7). On GPUs, kernels can differ between driver versions, so two services can drift by rounding. The smoke run measures that drift: the loss at step 200 on Kaggle and on Lightning, from the same checkpoint. The finished model is judged only by the existing keep rules on dev, never by "it matched another service".

## 2. Shared checkpoints and resume

**Recommended store: one private Hugging Face model repository** (for example `<owner>/lumen-train-state`), plus one private dataset repository for the training data (section 3).

| | Hugging Face private repo | Google Drive | Kaggle private dataset |
| --- | --- | --- | --- |
| Free space | 100 GB private | 15 GB, shared with Gmail and Photos | 200 GB private |
| Unattended access from Lightning | yes, one token | needs an OAuth refresh token or a service account in every service | needs the owner's Kaggle API key in every service |
| Token scope | a fine-grained token with write on named repos only | whole Drive, unless a separate app is set up | the whole Kaggle account |
| Atomic lock | `create_commit(parent_commit=...)` fails if the branch moved | none | none (a new version every time) |
| Hash on file | LFS pointers carry the SHA-256 | MD5 only | none exposed |
| Write speed | 5 GB in minutes | 750 GB a day limit, slow single stream | a new dataset version takes minutes and blocks |

Hugging Face is the only option with a token limited to two repositories and a compare-and-swap commit. Drive is too small for the teacher: its `state.pt` is about 5 GB, and two kept copies plus the data pass 15 GB. A Kaggle dataset would put the owner's full Kaggle key into Lightning.

**Layout in the repository:**

```
runs/<run-name>/lock.json        holder, service, started, heartbeat, expires
runs/<run-name>/latest.json      step, file, sha256, plan, deps hash, service, time
runs/<run-name>/state-<step>.pt  model, optimiser, schedule, scaler, rng, plan, step
runs/<run-name>/done/            fp32/, model.onnx, tokenizer, train.json once finished
```

**Checkpoint rules:**

- A checkpoint is written every 30 minutes of wall time, at a step boundary.
- A checkpoint is also written on SIGTERM or SIGINT, and when the run nears its time limit (`stop_at`, as today).
- The signal handler only sets a flag. The loop sees it at the next step, saves, uploads, releases the lock and exits with a non-zero code. The next start resumes.
- Interruptible Lightning machines give 30 s to 2 min; the MCP server asks for non-interruptible ones. The teacher's 5 GB upload does not fit in that time. A save on a signal is therefore best effort, and the 30-minute checkpoint bounds the loss to about 30 minutes of GPU time.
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
- **Who takes it.** `python/lumen_lab/trainmcp/jobside.py` implements this lock. The MCP server takes it before it starts a job, and its runner inside the job heartbeats it, stops the script if it is lost and releases it. A trainer started this way does not take its own: it commits checkpoints through `jobside.Lock.commit` with the holder in `LUMEN_LOCK_HOLDER`. A notebook run by hand (Colab) takes the same lock through the same class.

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

  Service terms: this session read the account rules and Colab's list of disallowed activities, and training a classifier is not on it. The Lightning clauses are summarised above; it did not read the content-licence clauses of the Hugging Face terms. The owner reads them before the first upload; section 6 lists this.

## 4. Secrets

The repository never holds a token. Nor do logs or chat. The trainer reads tokens only through `Env.secret()`, never prints them, and sets `HF_HUB_DISABLE_PROGRESS_BARS=1` so no URL with a signed query ends up in a log. The owner types every value.

| Where | Secret name | Holds | Set by |
| --- | --- | --- | --- |
| Hugging Face | (the token itself) | one fine-grained token, `repo.write` on the two private repositories only | owner, Settings → Access Tokens |
| Kaggle | `HF_TOKEN` | that token | owner, notebook editor → Add-ons → Secrets, attached to each training kernel |
| Lightning | teamspace secret `HF_TOKEN` | that token | owner, Teamspace settings → Secrets |
| Colab | `HF_TOKEN`, notebook access on | that token | owner, the key icon in the left bar |
| Laptop | `HF_TOKEN` or `hf auth login` | that token | owner, once |
| Laptop | Kaggle API token | exists already | none |
| Laptop | Lightning CLI login | written by `lightning login` (browser sign-in) | owner runs it once |

Non-secret settings are plain environment variables: `LUMEN_TRAIN_STATE_REPO`, `LUMEN_TRAIN_DATA_REPO`, `LUMEN_RUN` and `LIGHTNING_TEAMSPACE`. No GitHub Actions secret is added, because training does not run from CI. The setup steps are in [the server's README](../../python/lumen_lab/trainmcp/README.md).

No service needs a payment card in this plan, and none is added.

## 5. Rotation runbook

**Order each week:** Kaggle first, because its quota resets on Saturday 2026-12-19, then 2026-12-26. When `kaggle quota` shows it spent, Lightning runs next. Colab fills gaps only when the owner is at the screen. Several services can run at once on different run names; the lock forbids only two on the same run.

**Step 0, once:** copy the paused state into the store.

- A Kaggle CPU kernel (no GPU quota) takes `lumen-btm-b4-teacher-r2` as input.
- It uploads `btm-b4-teacher-s0/state.pt` (step 18,755 of 23,590) and `btm-g-base-f3-s3/state.pt` (step 5,093 of 12,642).
- It writes their `latest.json` with SHA-256, and copies the B3 items into the data repository.

Positions are from the batch-2 hand-over notes.

**Who presses what:**

| Action | Kaggle | Lightning | Colab |
| --- | --- | --- | --- |
| Start a run | session: the `lumen-train` MCP, `submit` | session: the same `submit`; if Free may not run Jobs, the owner starts a T4 Studio and pastes one command | session through colab-mcp on a notebook the owner opened, or the owner presses Run all |
| Attach secret | owner, once per kernel (the smoke run checks whether it survives an API push) | owner, once | owner, once |
| Restart after interruption | session submits again | session submits again | owner presses Run all |
| See progress | `status`, `logs` | `status`, `logs` | the notebook |
| Stop | `stop`: a flag in the lock, honoured within about a minute | `stop` | the notebook |
| See spend | `providers_status` | Lightning billing page | none |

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

| Window | Kaggle | Lightning | Cumulative |
| --- | --- | --- | --- |
| 2026-12-16 to 12-18 | 0 (spent) | 17 to 27 (December grant) | 17 to 27 |
| 2026-12-19 to 12-25 | 30 | | 47 to 57 |
| 2026-12-26 to 12-31 | 30 | (January grant from 2027-01) | 77 to 87 |

Without Modal the margin is gone. The low estimate (60 hours) fits by about 2026-12-28. The central case (about 85) fits only if Lightning's grant is at the top of its range, and finishes at the turn of the year. The high case (110) does not fit in December: the rest moves to January's quota, or a redesign is dropped. The orchestrator tells the owner as soon as B12's time per step is measured.

Whether Kaggle's T4 x2 uses the weekly quota at one or two hours per wall-clock hour is not stated on the pages read. `kaggle quota` shows it after the first run of the week.

**A GPU every day.**

| Date | Kaggle | Lightning | Colab |
| --- | --- | --- | --- |
| 12-17 to 12-18 | step 0 (CPU) | teacher resume, then f3-s3 | f6-s2 if the owner is in |
| 12-19 to about 12-22 | distillation students, two at a time | B4 leftovers | |
| about 12-22 to 12-25 | B12 QLoRA | B12 evaluation | gaps |
| 12-26 to 12-31 | B12 finish, redesign if needed | January grant after 12-31 | gaps |

## 6. Owner checklist

| Service | Account | Verification | Secrets to add | How runs start |
| --- | --- | --- | --- | --- |
| Hugging Face | existing | none | create two private repos, then one fine-grained token with write on those two only | n/a |
| Kaggle | existing | phone (already done; GPUs need it) | `HF_TOKEN` in the Secrets add-on of each training kernel | the MCP server |
| Lightning AI | new, one account | a non-virtual phone number | teamspace secret `HF_TOKEN`; `lightning login` on the laptop; `LIGHTNING_TEAMSPACE` | the MCP server if free Jobs work; else one click in a Studio |
| Colab | existing Google account | none | `HF_TOKEN` in the Secrets panel, notebook access on | colab-mcp with the tab open, or Run all |
| All | before the first upload, read the Hugging Face content terms | | | |

## 7. Build brief (for the build session)

**Already built** (on `main`): `python/lumen_lab/trainmcp/`, the MCP server with the lock, the in-job runner, Kaggle and Lightning launch, status, logs, outputs and stop, tested with fakes. It replaces `launch.py`, and `store.py` uses its `jobside.Lock` rather than a second lock.

**Branches.** The portable layer is generic and lands on `main` in its own PR. Its hook into `student.py` and `train_b2.py` lands on the batch-2 training branch, because those scripts are not on `main` and the kernels are pushed from there. The batch-2 session is told before either change.

**Files:**

- `benchmarks/train/portable/__init__.py`
- `env.py`: detection, paths, `secret()`.
- `store.py`: `save_checkpoint` (background upload, one commit with `latest.json` through `jobside.Lock.commit`), `latest`, `fetch` (SHA-256 check), `prune` and `squash`.
- `checkpoint.py`: `Checkpointer(every=1800)` with a signal flag, plus the RNG state save and restore.
- `data.py`: split allow-list, manifest reader, `research_only` propagation.
- `requirements.txt`: hashed pins.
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
- Then resume the Kaggle smoke checkpoint on Lightning, and record the loss at step 200 on each.
- Check that the lock blocks a second start of the same run name.
- Record for each service: the detected environment variables, whether the Kaggle secret survives an API push, whether Lightning Free may run Jobs, the grant shown, and the real T4-hour cost.
- Write the results to `benchmarks/train/portable/smoke-2026-12.md`, with no data rows.

**Done when:**

- the tests pass in CI;
- each of the three services completes its smoke run, or the blocker is recorded with the owner's action that clears it;
- the teacher resumes from the store on a non-Kaggle service and reaches its next checkpoint;
- the runbook in `README.md` matches what was done;
- no token, dataset row or weight is in the diff or in any log committed.

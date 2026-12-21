# Portable trainer

The layer of [the multi-cloud plan](../../../docs/plans/2026-12-multicloud-training.md) that lets one run move between Kaggle and Colab. Jobs are started by the [`lumen-train` MCP server](../../../python/lumen_lab/trainmcp/README.md).

| File | Does |
| --- | --- |
| `env.py` | Which service, where to write, how to read a secret |
| `store.py` | Lock, heartbeat, background upload, the two newest checkpoints, hash check, daily history squash |
| `checkpoint.py` | A save every 30 minutes and on SIGTERM, with the random state, so a resume is exact |
| `data.py` | Split allow-list, manifest, the research-only mark and the packaging guard |
| `smoke.py` | The smoke run, on synthetic pairs |
| `copy_state.py` | Step 0: the paused Kaggle state into the private repositories |
| `colab.ipynb` | Colab, by hand |

Tests: `python/tests/test_portable.py` (CPU, needs torch and transformers).

`btm/student.py` uses this layer. It shares checkpoints and finished files when `LUMEN_TRAIN_STATE_REPO` is set, and otherwise keeps `state.pt` in the work directory only. To push a kernel by hand, give `push.py` the modules in this order:

```
--module ../../../python/lumen_lab/trainmcp/jobside.py --module ../portable/checkpoint.py --module ../portable/env.py \
--module ../portable/store.py --module ../portable/data.py --module student.py --module distil.py
```

Tests of the hook: `python/tests/test_student_hook.py`.

## Before anything runs (owner)

1. Create two private Hugging Face repositories: a model one for state and a dataset one for rows. Read the content terms first.
2. Make one fine-grained token with write on those two only, and run `hf auth login` on the laptop.
3. Add it as the `HF_TOKEN` secret in each service (Kaggle: Add-ons, Secrets, on each training kernel).
4. Set `LUMEN_TRAIN_STATE_REPO` and `LUMEN_TRAIN_DATA_REPO`.

## Jobs

Both use the `submit` tool, with these modules in `include` (the job is flat, so they sit next to the script).

- **Smoke run:** `run` `smoke-kaggle`, `entry_script` `smoke.py`, `include` `checkpoint.py`, `env.py`, `store.py`, `requirements.txt` as `requirements`. `config_values` `{"stop_after": 50}` stops it at step 50; submit again without it to resume.
- **Step 0:** `entry_script` `copy_state.py`, `include` `env.py`, `store.py`, `options` `{"gpu": false, "kernel_sources": [...]}` with `lumen-btm-b4-teacher-r2` and the B3 kernel as inputs. A CPU kernel has `torch` preinstalled, so no `requirements` file. It leaves a run that already has a checkpoint in the store untouched.

A run stopped by a signal exits non-zero and reports as failed. Submit it again; it resumes from the last checkpoint.

## Not yet verified

No job has run on a real service. The environment variable names in `env.py`, whether a Kaggle secret survives an API push, and the GPU drift between services are all for the smoke run to record.

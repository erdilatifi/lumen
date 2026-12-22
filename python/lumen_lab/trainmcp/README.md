# Training MCP

A local stdio MCP server that starts checker training on the free T4s of Kaggle. The plan it serves is [the multi-cloud training plan](../../../docs/plans/2026-12-multicloud-training.md).

| Tool | What it does |
| --- | --- |
| `providers_status` | Which services are set up, and the Kaggle GPU hours left. |
| `submit` | Starts a script on `kaggle` under a run name, with a config and a time limit (3 h by default, 12 h at most). Refuses a repeat of a rejected experiment. |
| `status`, `logs` | The service's state, the run's lock holder, and the last log lines with tokens removed. |
| `fetch_outputs` | Downloads the finished files into `.lumen/trainmcp/<run>`, or into a folder under `.lumen/trainmcp/`. Nothing is ever run. |
| `stop` | Stops the job. Kaggle has no stop call, so the job stops itself at its next lock check, within about a minute. |

## What leaves the laptop

`submit` uploads the entry script, the `include` files and the requirements file, and nothing else. Each must lie under the folder the server was started in, and none may sit in a hidden folder or be a hidden file (`.ssh`, `.kaggle`, `.env`), so a prompt-injected agent cannot send credentials away. A file that holds a token pattern is refused as well.

## No silent repeats

For a run whose result a preregistration judges, pass `experiment`: `{"subsystem": "checker", "config": "experiment.json"}`. The config is a JSON object with at least `data` and `model`, and it stays on the laptop. `submit` compares it with `benchmarks/experiments.jsonl` before it takes the lock, and an experiment that was already rejected with the same subsystem, config, data and model stops with `blocked: <id>`. To run it again, add `rerun_of` with that id and `prereg` with the path of a new preregistration, tracked by git, that names the id. A run without `experiment` is not checked.

## One run, one writer

`submit` takes the lock `runs/<run>/lock.json` in the private Hugging Face state repository before it starts anything. Inside the job, a runner heartbeats that lock and kills the script if the lock is lost. A second `submit` for the same run, from anywhere, is refused. A lock left by a killed job expires in 20 minutes (60 for a job that never started).

The state repository must be private, and the lock refuses one that is not: trained weights are never published.

The guarantee covers what goes through the lock. A training script writes its checkpoints like this, and never with a plain upload:

```python
import os
from pathlib import Path

import jobside

run = os.environ["LUMEN_RUN"]
lock = jobside.Lock(
    jobside.HubStore(os.environ["LUMEN_TRAIN_STATE_REPO"]),
    run,
    os.environ["LUMEN_LOCK_HOLDER"],
    os.environ["LUMEN_SERVICE"],
)
if not lock.commit({"state-100.pt": Path("state.pt"), "latest.json": Path("latest.json")}):
    raise SystemExit("another job holds this run")
```

The script reads its settings from the JSON file in `LUMEN_CONFIG` and writes finished files to `LUMEN_OUTPUT_DIR`. When it exits with 0, the runner uploads that folder to `runs/<run>/done/`.

## One-time setup

Only the owner does this. No token is ever typed into a chat, a config value or a file in this repository.

Install the clients, from `python/`:

```
uv sync --frozen --extra trainmcp
```

### Hugging Face (needed by every service)

1. Sign in at huggingface.co and create a private model repository, for example `<you>/lumen-train-state`.
2. Under [Settings → Access Tokens](https://huggingface.co/settings/tokens), create a fine-grained token with write access to that repository (and the data repository) only.
3. On the laptop, run `hf auth login` and paste the token there, or set `HF_TOKEN` in your user environment.
4. Set `LUMEN_TRAIN_STATE_REPO` to the repository's name.

### Kaggle

1. Use your one existing account. It must be phone-verified for GPUs.
2. Under [Settings → API](https://www.kaggle.com/settings/api), create a token.
3. Put it in `~/.kaggle/access_token`, or in the `KAGGLE_API_TOKEN` environment variable. An older `~/.kaggle/kaggle.json` also works.
4. If `submit` says Kaggle reported no user name, set `KAGGLE_USERNAME`.
5. In the Kaggle editor of each training kernel (`lumen-<run>`), open Add-ons → Secrets and attach `HF_TOKEN`. A kernel exists only after its first push, so the first job of a new run name may stop with "not configured". Attach the secret and submit again.

### Register the server

Add this to the MCP configuration of your agent, with your own path and names. It holds no secret.

```json
{
  "mcpServers": {
    "lumen-train": {
      "command": "uv",
      "args": ["run", "--frozen", "--extra", "trainmcp", "--directory", "<path to lumen>/python", "python", "-m", "lumen_lab.trainmcp"],
      "env": {
        "LUMEN_TRAIN_STATE_REPO": "<you>/lumen-train-state"
      }
    }
  }
}
```

### Colab (not wrapped)

Colab is driven by Google's own [colab-mcp](https://github.com/googlecolab/colab-mcp), registered next to this server. It edits and runs cells of a notebook open in your browser. The configuration below is pinned to the v1.0.2 release:

```json
{
  "mcpServers": {
    "colab-mcp": {
      "command": "uvx",
      "args": ["--exclude-newer", "2026-12-17T00:00:00Z", "--from", "git+https://github.com/googlecolab/colab-mcp@b85ab6ec5206e06fdd289ff4ff3f9c4ee767b422", "colab-mcp"],
      "timeout": 30000
    }
  }
}
```

On a slow machine `uvx` can take longer than the 30 seconds a client waits for a server to start. Then install it once with `uv tool install --compile-bytecode --exclude-newer 2026-12-17T00:00:00Z "git+https://github.com/googlecolab/colab-mcp@b85ab6ec5206e06fdd289ff4ff3f9c4ee767b422"` and register the installed `colab-mcp` executable with no arguments.

`uvx` ignores colab-mcp's own `uv.lock` and resolves its libraries when it installs. `--exclude-newer` freezes that resolution to the set that was scanned on 2026-12-17. The one known advisory in that set, `fastmcp` 2.14.5, is assessed in [the plan](../../../docs/plans/2026-12-multicloud-training.md#colab-mcp-supply-chain-decision-2026-12-17). Do not override `fastmcp` to 3.x: colab-mcp then stops setting its session state.

Rules on the free tier:

- Keep the tab open and stay at the screen. Colab gives priority to users who are active in the notebook.
- Never add a tunnel, a web server or SSH to the runtime. The free tier forbids them.
- Add `HF_TOKEN` in the Secrets panel (the key icon) with notebook access on.
- A notebook run takes the same lock through `jobside.Lock`, so it cannot collide with a Kaggle job.

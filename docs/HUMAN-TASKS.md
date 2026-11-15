# Owner tasks

Everything else is built and measured. These items need a person: judgement, an account, a quota that resets, or a change to this machine or the repository. Commands run from the repository root unless a `cd` says otherwise; `uv run lumen-lab` can be replaced by `.venv/Scripts/lumen-lab.exe` inside `python/`. Details for most items are in `docs/RUNBOOK.md`.

Total: about 13 hours of attention, plus a few days of everyday MCP use.

- [x] **Push and run the quality gate once** — pushed, and `eval-gate.yml` passed on `main` on 2026-11-14.

- [ ] **Turn on GitHub Pages for the docs site** (2 minutes). `docs/book/` is the user guide (mdBook); `.github/workflows/docs.yml` publishes it on every push to `main` that touches it, but Pages is not enabled yet, so the first run fails at `configure-pages`. In Settings → Pages set the source to **GitHub Actions**, or:
  ```
  gh api -X POST repos/erdilatifi/lumen/pages -f build_type=workflow
  gh workflow run docs.yml
  ```
  The site appears at <https://erdilatifi.github.io/lumen/>; add that link to the repository description.

- [ ] **Judge answers with an LLM (stage 2)** (about four hours of background running, once Gemini's daily quota has reset, around 09:00 CET). Status 2026-11-14: rust 11 of 86 test questions answered by Gemini and judged by Groq (10 correct, 1 partial); the other 75 rust rows and all 148 rmcp rows fell back to extractive and are retried automatically. Earlier rows that Groq both answered and judged were removed. Gemini (`gemini-3.5-flash-lite`) answers and Groq (`qwen/qwen3.8-27b`) judges, so every answer comes from one model and no model judges itself; keep `--rpm 1` on Groq (8,000 tokens per minute):
  ```
  cd python && uv run lumen-lab stage2 --collection rust --eval-set rust-synth-300 --name rust-synth-stage2 --generator gemini --judge groq --splits test --limit 300 --rpm 1
  uv run lumen-lab stage2 --collection rmcp --eval-set rmcp-synth-300 --name rmcp-synth-stage2 --generator gemini --judge groq --splits test --limit 300 --rpm 1
  ```
  Re-run it on later days; it resumes and retries answers that fell back to extractive mode. Reasoning models such as `openai/gpt-oss-20b` need a larger judge token budget than the 200 tokens used now.

- [x] **Review the synthetic test sets** — done by Claude, not the owner (`docs/devlog/M2.md`, "Test-set review"): 60 cases, 22% rejected, verdicts stored on the cases. Optional for the owner: open Lab → Test sets and overturn any verdict you disagree with.

- [ ] **Write 60 real questions** (4–5 hours). A stand-in exists: `rust-learner-60`, 60 learner-style questions written by Claude, recall 0.78 hybrid (`docs/devlog/M2.md`). Questions from a real user remain the final exam for corpus A; never used for training. Ask each in the web app (Ask), then:
  ```
  ./target/release/lumen lab promote <trace id> --eval-set rust-real-60
  ```
  Fix each gold span in Lab → Test sets, then run:
  ```
  cd python && uv run lumen-lab stage1 --collection rust --eval-set rust-real-60 --name rust-real-stage1 --rerank
  ```

- [ ] **Label 100 claims** (about 2 hours). A blind second labelling by Claude is done (`benchmarks/labels/claims-llm.jsonl`, xsmall κ 0.68, `docs/devlog/M4.md`); human labels are still what ADR 0012 waits for.
  ```
  cd python && uv run lumen-lab label
  cd python && uv run lumen-lab bakeoff --claims ../benchmarks/labels/claims-human.jsonl --name verifier-bakeoff-human
  ```

- [x] **Run the corpus-adapted fine-tune** — done on this laptop's CPU instead of Kaggle (`docs/devlog/M5.md`, third run): dense recall@2k gains 3 to 5 points, hybrid at most 2, all inside the intervals. Installed as the opt-in pipeline `adapted`; the default is unchanged.

- [ ] **Use Lumen through MCP every day for the M3 gate** (a few working days). Done: the repository is indexed as the `local_only` collection `lumen` and registered with `claude mcp add --transport http lumen http://127.0.0.1:7700/mcp`. Left: use it, and note in `docs/devlog/M3.md` what you asked, what helped and what failed.

- [ ] **Build the Docker image** (about 45 minutes, mostly the build). The image has never been built here. First cap WSL memory, or the Rust build inside it can take half the laptop's RAM: create `%UserProfile%\.wslconfig` with
  ```
  [wsl2]
  memory=2GB
  ```
  and run `wsl --shutdown`. Start Docker Desktop and accept its terms. Port 7700 must be free (stop `lumen serve`). Then:
  ```
  docker compose -f deploy/docker-compose.yml up --build
  docker compose -f deploy/docker-compose.yml exec lumen lumen ingest /corpora/rust-book --collection rust
  ```
  Update `docs/RUNBOOK.md` §7, which still says the image has not been built here.

- [ ] **Describe the public repository** (5 minutes). It is already public, nothing local-only is tracked, and Actions may open pull requests. The description is still the old tagline and there are no topics:
  ```
  gh repo edit --description "Ask questions about your own documents and code, and get answers you can check" --add-topic rag --add-topic rust --add-topic retrieval --add-topic evaluation
  ```

- [ ] **Record the demo video** (about 1 hour). Two minutes: ask → evidence-linked answer → Observatory replay → leaderboard.
  ```
  cd python && uv run lumen-lab export-replay rust
  pnpm --dir web build:replay
  ```
  Serve `web/dist` from any static host, record, and link the video and the replay demo in the README.

- [ ] **Explain-back at every gate** (about 30 minutes per gate, 3–4 hours for M0–M6). For each `docs/devlog/M<n>.md` and its ADRs, explain the design and the numbers aloud without notes. Anything you cannot explain gets simplified or documented before the gate counts as closed.

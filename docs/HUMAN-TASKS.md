# Owner tasks

Everything else is built and measured. These items need a person: judgement, an account, a quota that resets, or a change to this machine or the repository. Commands run from the repository root unless a `cd` says otherwise; `uv run lumen-lab` can be replaced by `.venv/Scripts/lumen-lab.exe` inside `python/`. Details for most items are in `docs/RUNBOOK.md`.

Total: about 13 hours of attention, plus a few days of everyday MCP use.

- [x] **Push and run the quality gate once** — pushed, and `eval-gate.yml` passed on `main` on 2026-11-14.

- [x] **Turn on GitHub Pages for the docs site** — source set to GitHub Actions on 2026-11-15; `docs.yml` published the guide at <https://erdilatifi.github.io/lumen/>. The link is the repository's website.

- [x] **Judge answers with an LLM (stage 2)** — finished 2026-11-17 (`docs/devlog/M16.md` §5). Gemini answers, Groq qwen judges. rust: 240 judged; rmcp: 219 judged. Of the answers the app showed, 87% (rust) and 84% (rmcp) were judged correct and 2.8% and 5.4% incorrect. Those shares leave out answers to questions labelled unanswerable. On the held-out test split (M23, `benchmarks/results/m23-heldout-answers.md`) the current pipeline returns 2.4% (rust) and 5.0% (rmcp) wrong answers at 73% and 79% coverage after a hand audit of labels and judge verdicts. Checked against the source, six of the seven "incorrect" verdicts on train were reference or judge errors. Most lost answers were correct answers held back; verifier and prompt fixes raised shown-correct on dev from 13 (v2) to 19 (v3) to 24 (v4, `docs/devlog/M17.md`) of 44, with none incorrect and held-correct down from 17 to 12; v4 vs v3 is not significant (p 0.23). To measure again, on dev only, with the next free name:
  ```
  cd python && uv run lumen-lab stage2 --collection rust --eval-set rust-synth-300 --name rust-synth-stage2-v5 --generator gemini --judge groq --splits dev --limit 300 --rpm 4
  ```

- [x] **Review the synthetic test sets** — done (`docs/devlog/M2.md`, "Test-set review"): 60 cases, 22% rejected, verdicts stored on the cases. Optional for the owner: open Lab → Test sets and overturn any verdict you disagree with.

- [x] **Write 60 real questions** — done 2026-11-20 (`docs/devlog/M2.md`, "Owner questions"). Set `rust-real-60`, spans in `benchmarks/labels/rust-real-60.jsonl`; two answers corrected against the source, one question unanswerable from the corpus. Recall@2k: shipped default 0.755, `adapted/hybrid` 0.848 (+0.094, p 0.033).

- [x] **Decide the default rust pipeline** — switched to `adapted` on 2026-11-20 (+9 points recall on the owner's questions; warm queries 54–71 ms). Switching back is one request (`docs/RUNBOOK.md` §5, step 5).

- [x] **Label 100 claims** — done 2026-11-20 (`docs/devlog/M4.md`). 24 labels corrected in adjudication with the originals kept; xsmall κ 0.68 (3-class) and 0.74 (binary), hosted judge 0.83. ADR 0012 accepted.

- [x] **Run the corpus-adapted fine-tune** — done on this laptop's CPU instead of Kaggle (`docs/devlog/M5.md`, third run): dense recall@2k gains 3 to 5 points, hybrid at most 2, all inside the intervals. Installed as the opt-in pipeline `adapted`; the default is unchanged.

- [ ] **Use Lumen through MCP every day for the M3 gate** (a few working days). Done: the repository is indexed as the `local_only` collection `lumen` and registered with `claude mcp add --transport http lumen http://127.0.0.1:7700/mcp`. Left: use it, and note in `docs/devlog/M3.md` what you asked, what helped and what failed.

- [x] **Build the Docker image** — built and smoke-tested on 2026-11-17 (`docs/RUNBOOK.md` §7): 229 MB, rust-book ingested in the container, a query answered in 542 ms. One thing for you: `docker compose` refuses `.env` while it has a line holding only `;`. Delete that line to use compose.

- [x] **Describe the public repository** — description and topics set with `gh repo edit` on 2026-11-17.

- [x] **Decide on Docling**: declined 2026-11-19. The SkillSpector scan was clean (all 21 HIGH findings are false positives, `docs/devlog/M16.md`). Not installed: the full install pulls torch (several GB), too heavy for a 6 GB laptop; open item 24 is dropped.

- [ ] **Decide on the stray rmcp index** `01a1e533c3ad76f4b9e43ef2e3c47cb2` (1 minute): a 5.7 MB `recursive-256-32+context` index on the `rmcp` collection, not its default. Keep it, or delete it with `cargo run -p lumen-cli -- index rm 01a1e533c3ad76f4b9e43ef2e3c47cb2` (stop the server on port 7700 first); `index list` shows every index and marks the defaults.

- [ ] **Record the demo video** (about 1 hour). Two minutes: ask → evidence-linked answer → Observatory replay → leaderboard.
  ```
  cd python && uv run lumen-lab export-replay rust
  pnpm --dir web build:replay
  ```
  Serve `web/dist` from any static host, record, and link the video and the replay demo in the README.

- [ ] **Explain-back at every gate** (about 30 minutes per gate, 3–4 hours for M0–M6). For each `docs/devlog/M<n>.md` and its ADRs, explain the design and the numbers aloud without notes. Anything you cannot explain gets simplified or documented before the gate counts as closed.

## Grounding plan (2026-12-08)

- [ ] **Label Lumen-Ground** (about 25 hours for 500 items, two annotators). Rules: `benchmarks/labels/ground/definition.md`. Add answers from two more corpora with `python benchmarks/labels/ground/ground.py add <answers.jsonl> --corpus <name>`.
- [ ] **Stage 8 is stopped**: the program-built data failed the looser 2% label check on a fresh sample (6 of 200 wrong, mostly deletion negatives that a kept sentence still restates). Either close stage 8, or approve a new variant (a tighter deletion filter) with its own pre-registration; human labels of the training items would replace the model-session self-check.
- [ ] **Add the `JUDGE_API_KEY` repository secret** and choose the judge, to measure the stage 7 cascade (paid per call).
- [ ] **Re-label 50 claims of the stage 0 autopsy** blind (`benchmarks/aggrefact/autopsy-owner-ids.json`), if not yet done.

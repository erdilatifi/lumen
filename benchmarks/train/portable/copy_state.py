"""Step 0: copy the paused Kaggle training state into the private Hugging Face repositories, once.

A trainmcp entry script for a Kaggle CPU kernel with `lumen-btm-b4-teacher-r2` and the B3 kernel as inputs.
"""

from __future__ import annotations

import os
from pathlib import Path

try:
    from . import env, store
except ImportError:
    import env  # type: ignore[import-not-found,no-redef]
    import store  # type: ignore[import-not-found,no-redef]

RUNS = ("btm-b4-teacher-s0", "btm-g-base-f3-s3")


def one(folder: Path, name: str) -> Path:
    found = sorted(folder.rglob(name))
    if len(found) != 1:
        raise SystemExit(f"expected one {name} under the inputs, found {len(found)}")
    return found[0]


def copy(run: str, state: Path, session: store.Session) -> None:
    import torch

    if session.latest():
        print(f"lumen: {run} already has a checkpoint in the store; left as it is", flush=True)
        return
    loaded = torch.load(state, map_location="cpu", weights_only=True, mmap=True)
    session.save(state, int(loaded["step"]), {"plan": loaded["plan"]})
    session.wait()


def copy_items(items: Path, repo: str) -> None:
    from huggingface_hub import HfApi

    api = HfApi()
    if not api.repo_info(repo, repo_type="dataset").private:
        raise SystemExit(f"{repo} is not private; dataset rows must stay private")
    api.upload_file(path_or_fileobj=items, path_in_repo="b3/items.jsonl", repo_id=repo, repo_type="dataset")


def main() -> None:
    found = env.detect()
    if found.inputs is None:
        raise SystemExit("step 0 runs on Kaggle, where the paused state is")
    states = {run: one(found.inputs, f"{run}/state.pt") for run in RUNS}
    items = [p for p in found.inputs.rglob("items.jsonl") if "btm-b3" in str(p)]
    if len(items) != 1:
        raise SystemExit(f"expected one B3 items file, found {len(items)}")
    for run, state in states.items():
        session = store.open_run(run, found.service)
        if session is None:
            raise SystemExit(f"{run} is held; step 0 stopped")
        try:
            copy(run, state, session)
        finally:
            session.close()
    copy_items(items[0], os.environ.get("LUMEN_TRAIN_DATA_REPO") or found.secret("LUMEN_TRAIN_DATA_REPO"))


if __name__ == "__main__":
    main()

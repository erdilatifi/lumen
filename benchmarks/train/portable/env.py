from __future__ import annotations

import importlib.util
import os
import subprocess
import tempfile
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Env:
    service: str
    work: Path
    scratch: Path
    inputs: Path | None
    gpu: str | None
    gpus: int

    def secret(self, name: str) -> str:
        if self.service == "kaggle" and not os.environ.get(name):
            from kaggle_secrets import UserSecretsClient  # type: ignore[import-not-found]

            return str(UserSecretsClient().get_secret(name))
        if self.service == "colab" and not os.environ.get(name):
            from google.colab import userdata  # type: ignore[import-not-found]

            return str(userdata.get(name))
        value = os.environ.get(name)
        if not value:
            raise KeyError(f"secret {name} is not set")
        return value


def service(environ: Mapping[str, str]) -> str:
    if environ.get("KAGGLE_KERNEL_RUN_TYPE"):
        return "kaggle"
    if environ.get("COLAB_RELEASE_TAG") or _has("google.colab"):
        return "colab"
    return "local"


def _has(module: str) -> bool:
    try:
        return importlib.util.find_spec(module) is not None
    except ModuleNotFoundError:
        return False


def _gpus() -> list[str]:
    try:
        found = subprocess.run(
            ["nvidia-smi", "--query-gpu=name", "--format=csv,noheader"], capture_output=True, text=True, check=True
        )
    except (OSError, subprocess.CalledProcessError):
        return []
    return found.stdout.strip().splitlines()


def detect(environ: Mapping[str, str] | None = None) -> Env:
    environ = os.environ if environ is None else environ
    name = service(environ)
    inputs: Path | None = None
    if name == "kaggle":
        work, scratch, inputs = Path("/kaggle/working"), Path("/kaggle/temp"), Path("/kaggle/input")
    elif name == "colab":
        work, scratch = Path("/content/work"), Path("/content")
    else:
        work = Path(environ.get("LUMEN_WORK_DIR") or tempfile.mkdtemp(prefix="lumen-work-"))
        scratch = work / "scratch"
    for folder in (work, scratch):
        folder.mkdir(parents=True, exist_ok=True)
    gpus = _gpus()
    return Env(name, work, scratch, inputs, gpus[0] if gpus else None, len(gpus))

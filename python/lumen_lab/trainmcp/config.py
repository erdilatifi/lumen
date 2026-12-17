"""Which services are set up. Only the presence of a credential is read, never its value."""

from __future__ import annotations

import os
from collections.abc import Mapping
from pathlib import Path


class NotConfigured(Exception):
    pass


def kaggle_missing(env: Mapping[str, str], home: Path) -> str | None:
    folder = Path(env.get("KAGGLE_CONFIG_DIR") or home / ".kaggle")
    if (
        env.get("KAGGLE_API_TOKEN")
        or (env.get("KAGGLE_USERNAME") and env.get("KAGGLE_KEY"))
        or any((folder / name).is_file() for name in ("access_token", "kaggle.json", "credentials.json"))
    ):
        return None
    return "set KAGGLE_API_TOKEN, or put the token in ~/.kaggle/access_token"


def lightning_missing(env: Mapping[str, str], home: Path) -> str | None:
    saved = (home / ".lightning" / name for name in ("login.json", "credentials.json"))
    if not (env.get("LIGHTNING_API_KEY") or env.get("LIGHTNING_AUTH_TOKEN") or any(p.is_file() for p in saved)):
        return "run `lightning login`, or set LIGHTNING_API_KEY"
    if not env.get("LIGHTNING_TEAMSPACE"):
        return "set LIGHTNING_TEAMSPACE to owner/teamspace"
    return None


def hub_missing(env: Mapping[str, str], home: Path) -> str | None:
    cache = Path(env.get("HF_HOME") or home / ".cache" / "huggingface")
    token = Path(env.get("HF_TOKEN_PATH") or cache / "token")
    if not (env.get("HF_TOKEN") or token.is_file()):
        return "run `hf auth login`, or set HF_TOKEN"
    if not env.get("LUMEN_TRAIN_STATE_REPO"):
        return "set LUMEN_TRAIN_STATE_REPO to the private state repository"
    return None


CHECKS = {"kaggle": kaggle_missing, "lightning": lightning_missing}


def require(provider: str, env: Mapping[str, str] | None = None, home: Path | None = None) -> None:
    env = os.environ if env is None else env
    home = home or Path.home()
    if provider not in CHECKS:
        raise NotConfigured(f"unknown provider {provider!r}; use kaggle or lightning (Colab has its own MCP)")
    for name, missing in ((provider, CHECKS[provider](env, home)), ("Hugging Face", hub_missing(env, home))):
        if missing:
            raise NotConfigured(f"{name} is not configured: {missing}")

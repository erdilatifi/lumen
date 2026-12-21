from __future__ import annotations

import json
import os
import re
import tempfile
from pathlib import Path
from typing import Any, Protocol


class Provider(Protocol):
    def quota(self) -> str: ...
    def ref(self, run: str, holder: str, options: dict[str, Any]) -> str: ...
    def submit(self, ref: str, script: str, max_seconds: int, options: dict[str, Any]) -> None: ...
    def status(self, ref: str) -> str: ...
    def logs(self, ref: str) -> str: ...
    def outputs(self, ref: str, dest: Path) -> list[str]: ...
    def stop(self, ref: str) -> bool: ...


class Kaggle:
    def __init__(self, api: Any = None) -> None:
        self._api = api

    @property
    def api(self) -> Any:
        if self._api is None:
            from kaggle.api.kaggle_api_extended import KaggleApi

            api = KaggleApi()
            api.authenticate()
            self._api = api
        return self._api

    def quota(self) -> str:
        response = self.api.quota_view()
        gpu = response.gpu_quota
        if gpu is None:
            return "no GPU quota reported"
        total = gpu.total_time_allowed.total_seconds() / 3600
        left = max(0.0, total - gpu.time_used.total_seconds() / 3600)
        return f"{left:.1f} of {total:.0f} GPU hours left this week, resets {response.quota_refresh_time} UTC"

    def ref(self, run: str, holder: str, options: dict[str, Any]) -> str:
        user = os.environ.get("KAGGLE_USERNAME") or self.api.get_config_value("username")
        if not user:
            raise ValueError("Kaggle did not report a user name; set KAGGLE_USERNAME")
        slug = str(options.get("kernel") or f"lumen-{run}")
        if not re.fullmatch(r"[a-z0-9][a-z0-9-]{3,48}[a-z0-9]", slug):
            raise ValueError("a Kaggle kernel name is 5 to 50 characters of a-z, 0-9 and hyphens")
        return f"{user}/{slug}"

    def submit(self, ref: str, script: str, max_seconds: int, options: dict[str, Any]) -> None:
        try:
            current = self.status(ref).lower()
        except Exception:
            current = ""
        if any(state in current for state in ("running", "queued", "new_script", "cancel_requested")):
            raise ValueError(f"kernel {ref} is still {current}; a push would replace it")
        gpu = bool(options.get("gpu", True))
        metadata = {
            "id": ref,
            "title": ref.split("/", 1)[1],
            "code_file": "kernel.py",
            "language": "python",
            "kernel_type": "script",
            "is_private": True,
            "enable_gpu": gpu,
            "enable_internet": True,
            **({"machine_shape": "NvidiaTeslaT4"} if gpu else {}),
            "dataset_sources": list(options.get("datasets") or []),
            "kernel_sources": list(options.get("kernel_sources") or []),
            "competition_sources": [],
        }
        with tempfile.TemporaryDirectory() as folder:
            Path(folder, "kernel.py").write_text(script, encoding="utf-8", newline="\n")
            Path(folder, "kernel-metadata.json").write_text(json.dumps(metadata, indent=2), encoding="utf-8")
            response = self.api.kernels_push(folder, timeout=str(max_seconds))
        error = getattr(response, "error", None)
        if error:
            raise RuntimeError(f"Kaggle refused the kernel: {error}")

    def status(self, ref: str) -> str:
        response = self.api.kernels_status(ref)
        state = str(getattr(response.status, "name", response.status))
        return f"{state}: {response.failure_message}" if response.failure_message else state

    def logs(self, ref: str) -> str:
        return str(self.api.kernels_logs(ref))

    def outputs(self, ref: str, dest: Path) -> list[str]:
        files: list[str] = []
        token = None
        while True:
            page, token = self.api.kernels_output(ref, str(dest), quiet=True, page_token=token)
            files.extend(str(f) for f in page)
            if not token:
                return files

    def stop(self, ref: str) -> bool:
        return False

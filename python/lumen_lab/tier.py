from __future__ import annotations

import json
import os
import shutil
import subprocess
from collections.abc import Mapping
from dataclasses import dataclass
from typing import Any

from lumen_lab.adapter import gate, model
from lumen_lab.learnsim.cli_runner import find_binary

TIERS = ("lite", "standard", "workstation", "server")
ACCELS = ("none", "cuda")
BASES = ("xsmall", "small", "base", "large")
TIMEOUT = 60


@dataclass(frozen=True)
class Envelope:
    ram_mb: int
    cpus: int
    parallel_jobs: int
    base: str
    modes: tuple[str, ...]
    precision: str
    labels_cap: int
    rehearsal_cap: int
    candidates: int
    trigger_tokens: int


LITE_MODES = ("head", "bitfit", f"lora{model.RANK}")
LARGE_MODES = (*LITE_MODES, "lora16", "lora32", "full")

ENVELOPES = {
    "lite": Envelope(5_800, 4, 1, "xsmall", LITE_MODES, "fp32", 2_000, 2_000, 1, gate.TRIGGER_TOKENS),
    "standard": Envelope(
        9_000, 4, 1, "small", (*LITE_MODES, "lora16"), "fp16_on_cuda", 5_000, 5_000, 1, gate.TRIGGER_TOKENS
    ),
    "workstation": Envelope(20_000, 8, 2, "base", LARGE_MODES, "fp16_on_cuda", 20_000, 20_000, 3, 12),
    "server": Envelope(40_000, 16, 4, "large", LARGE_MODES, "fp16_on_cuda", 50_000, 20_000, 5, 48),
}


@dataclass(frozen=True)
class Tier:
    name: str
    envelope: Envelope
    accelerator: str = "none"
    accelerator_name: str = ""
    vram_mb: int | None = None


def from_json(report: Mapping[str, Any]) -> Tier:
    body = report["envelope"]
    envelope = Envelope(
        ram_mb=body["ram_mb"],
        cpus=body["cpus"],
        parallel_jobs=body["parallel_jobs"],
        base=body["base"],
        modes=tuple(body["modes"]),
        precision=body["precision"],
        labels_cap=body["labels_cap"],
        rehearsal_cap=body["rehearsal_cap"],
        candidates=body["candidates"],
        trigger_tokens=body["trigger_tokens"],
    )
    accel = report["accelerator"]
    return Tier(report["effective_class"], envelope, accel["kind"], accel.get("name") or "", accel.get("vram_mb"))


def cuda_device() -> tuple[str, int] | None:
    if not shutil.which("nvidia-smi"):
        return None
    try:
        import torch
    except ImportError:
        return None
    if not torch.cuda.is_available():
        return None
    return torch.cuda.get_device_name(0), int(torch.cuda.get_device_properties(0).total_memory >> 20)


def profile_report(binary: str, env: Mapping[str, str]) -> dict[str, Any] | None:
    try:
        done = subprocess.run(
            [binary, "profile", "--json"], env=dict(env), capture_output=True, text=True, timeout=TIMEOUT, check=False
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    if done.returncode != 0:
        return None
    found: dict[str, Any] = json.loads(done.stdout)
    return found


def read(
    tier: str = "auto",
    accel: str = "auto",
    binary: str | None = None,
    environ: Mapping[str, str] | None = None,
) -> Tier:
    env = dict(os.environ if environ is None else environ)
    if tier != "auto":
        env["LUMEN_PROFILE"] = tier
    wanted = accel if accel != "auto" else env.get("LUMEN_ACCEL", "auto").strip().lower()
    device = None if wanted == "none" else cuda_device()
    if wanted == "cuda" or device:
        env["LUMEN_ACCEL"] = "cuda"
    elif wanted == "none":
        env["LUMEN_ACCEL"] = "none"
    if binary is None:
        try:
            binary = find_binary()
        except FileNotFoundError:
            binary = None
    report = profile_report(binary, env) if binary else None
    if report:
        found = from_json(report)
    else:
        named = env.get("LUMEN_PROFILE", "").strip().lower()
        name = named if named in TIERS else "lite"
        found = Tier(name, ENVELOPES[name])
    name = found.name if tier == "auto" else tier
    kind = "none" if wanted == "none" or (wanted == "auto" and (not device or name == "lite")) else "cuda"
    return Tier(
        name,
        found.envelope if name == found.name else ENVELOPES[name],
        kind,
        device[0] if device and kind == "cuda" else "",
        device[1] if device and kind == "cuda" else None,
    )

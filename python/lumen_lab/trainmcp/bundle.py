"""Packs a job into one Python script, the form both services accept without an upload step."""

from __future__ import annotations

import base64
import gzip
import json
import re
from pathlib import Path
from typing import Any

SECRET_VALUE = re.compile(r"\b(hf_[A-Za-z0-9]{30,}|KGAT_[A-Za-z0-9]{16,}|lit_sa_[A-Za-z0-9_-]{16,})")
SECRET_KEY = re.compile(r"(?i)(^|_)(token|secret|password|passwd|api_?key|credentials?|key)($|_)")
RESERVED = {"jobside.py", "job.json", "entry.py", "config.json", "requirements.txt"}

TEMPLATE = """\
import base64, gzip, pathlib, sys, tempfile
FILES = {files}
work = pathlib.Path(tempfile.mkdtemp(prefix="lumen-job-"))
for name, data in FILES.items():
    (work / name).write_bytes(gzip.decompress(base64.b64decode(data)))
sys.path.insert(0, str(work))
import jobside
code = jobside.main(work)
if code:
    sys.exit(code)
"""


def check_config(value: object, where: str = "config") -> None:
    """A config is uploaded with the job, so it must never carry a credential."""
    if isinstance(value, dict):
        for key, item in value.items():
            if SECRET_KEY.search(str(key)):
                raise ValueError(f"{where}.{key} looks like a credential; put it in the service's secret store")
            check_config(item, f"{where}.{key}")
    elif isinstance(value, list):
        for item in value:
            check_config(item, where)
    elif isinstance(value, str) and SECRET_VALUE.search(value):
        raise ValueError(f"{where} holds a token; put it in the service's secret store")


def _read(path: Path) -> bytes:
    data = path.read_bytes()
    if SECRET_VALUE.search(data.decode("utf-8", errors="ignore")):
        raise ValueError(f"{path.name} holds a token; remove it before submitting")
    return data


def bundle(job: dict[str, Any], entry: Path, include: list[Path], requirements: Path | None) -> str:
    check_config(job["config"])
    files = {
        "jobside.py": Path(__file__).with_name("jobside.py").read_bytes(),
        "job.json": json.dumps(job, sort_keys=True).encode(),
        "entry.py": _read(entry),
    }
    for path in include:
        if path.name in RESERVED or path.name in files:
            raise ValueError(f"{path.name} is a reserved or repeated file name")
        files[path.name] = _read(path)
    if requirements:
        files["requirements.txt"] = _read(requirements)
    packed = {k: base64.b64encode(gzip.compress(v, mtime=0)).decode() for k, v in files.items()}
    return TEMPLATE.format(files=repr(packed))

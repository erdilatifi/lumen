import os
import subprocess
import sys
import tempfile
from pathlib import Path

MODEL = "nli-deberta-v3-xsmall"
FACT = "The cache is flushed when the server stops."
SCRIPT = f"""
from lumen_verify import VerifyError, check
try:
    print(check({FACT!r}, [{FACT!r}])["status"])
except VerifyError as error:
    print(error)
    raise SystemExit(3)
"""

models = Path(tempfile.mkdtemp())
data = Path(tempfile.mkdtemp())
weights = models / MODEL / "model.onnx"


def run(offline: bool) -> subprocess.CompletedProcess[str]:
    env = {**os.environ, "LUMEN_MODELS_DIR": str(models), "LUMEN_DATA_DIR": str(data)}
    env.pop("LUMEN_OFFLINE", None)
    if offline:
        env["LUMEN_OFFLINE"] = "1"
    done = subprocess.run(
        [sys.executable, "-c", SCRIPT], env=env, cwd=data, capture_output=True, text=True
    )
    print(f"offline={offline} exit={done.returncode}\n{done.stdout}{done.stderr}", flush=True)
    return done


refused = run(offline=True)
assert refused.returncode == 3 and f"lumen pull {MODEL}" in refused.stdout
assert not weights.exists()

fetched = run(offline=False)
assert fetched.returncode == 0 and fetched.stdout.strip() == "supported"
assert f"downloading {MODEL} once" in fetched.stderr
assert "percent=" in fetched.stderr
assert weights.is_file()

cached = run(offline=True)
assert cached.returncode == 0 and cached.stdout.strip() == "supported"
assert "downloading" not in cached.stderr

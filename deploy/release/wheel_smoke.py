import os
import sys
import tempfile
from pathlib import Path

import lumen_verify
from lumen_verify._sidecar import binary

bundled = Path(lumen_verify.__file__).parent / "bin"
assert Path(binary()).parent == bundled, binary()
assert (bundled / "configs" / "pipelines" / "default.yaml").is_file()
for name in ("LICENSE", "THIRD-PARTY-LICENSES.txt"):
    assert (bundled / name).is_file() and (bundled / name).stat().st_size > 0, name
assert "LUMEN_BIN" not in os.environ

work = Path(tempfile.mkdtemp())
(work / "configs" / "pipelines").mkdir(parents=True)
(work / "configs" / "pipelines" / "default.yaml").write_text(
    "name: default\nembedder: hash-256\nrerank:\n  model: lexical\nverify:\n  model: lexical\n"
)
os.environ.update(
    LUMEN_CONFIGS_DIR=str(work / "configs"),
    LUMEN_MODELS_DIR=str(work / "models"),
    LUMEN_DATA_DIR=str(work / "data"),
)
fact = "The cache is flushed when the server stops."
report = lumen_verify.check(fact, [fact])
verdicts = [sentence["verdict"] for sentence in report["sentences"]]
assert verdicts == ["supported"], report
print(f"wheel smoke on Python {sys.version_info.major}.{sys.version_info.minor}: {verdicts}")

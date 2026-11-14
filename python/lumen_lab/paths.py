from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CORPORA_FILE = ROOT / "benchmarks" / "corpora.yaml"
DATA = ROOT / "data"
CORPORA_DIR = DATA / "corpora"
RUNS = ROOT / "python" / "runs"

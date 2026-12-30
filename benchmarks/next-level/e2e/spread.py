import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import run

run.args = argparse.Namespace(
    lumen=Path(sys.argv[2]).resolve(), models=Path(sys.argv[3]).resolve(),
    corpus=Path(sys.argv[4]), work=Path(sys.argv[5]).resolve(), duration="60s",
)
data = run.args.work / "data"
if sys.argv[1] == "index":
    run.prepare()
    llm = run.mock()
    print(run.ingest(data, run.args.corpus, "rust")["seconds"])
    llm.stop()
    raise SystemExit
llm = run.mock()
running = run.server(data, LUMEN_LATENCY_BUDGET_MS=sys.argv[6])
answers = [run.ask("rust", q + s) for s in run.SUFFIXES for q in run.BASE_QUESTIONS]
warm = run.spread([a["wall_ms"] for a in answers])
out = {"warm": warm, "system": run.request("GET", "/v1/system")[1]}
for vus in (1, 4, 16):
    out[vus] = run.load(vus)
running.stop()
llm.stop()
Path(sys.argv[7]).write_text(json.dumps(out))

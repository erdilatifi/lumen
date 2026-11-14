import argparse
import json
import os
import sys
import time
from pathlib import Path
from typing import Any

from lumen_lab import calibrate, corpora, gate, latency, runner, testset
from lumen_lab.client import Lumen
from lumen_lab.llm import Llm, providers
from lumen_lab.paths import ROOT, RUNS


def documents(client: Lumen, collection: str) -> list[testset.Doc]:
    out = []
    for d in sorted(client.get(f"/v1/collections/{collection}/documents"), key=lambda d: str(d["uri"])):
        detail = client.get(f"/v1/documents/{d['id']}")
        out.append(testset.Doc(d["id"], d["uri"], detail["text"]))
    return out


def cmd_corpora(args: argparse.Namespace) -> None:
    for corpus in corpora.load_corpora():
        if args.names and corpus.name not in args.names:
            continue
        record = corpora.fetch(corpus)
        files = record["files"]
        assert isinstance(files, dict)
        print(f"{corpus.name}: {len(files)} files at {corpus.commit[:12]}")


def cmd_latency(args: argparse.Namespace) -> None:
    report = latency.measure(args.url, args.collection, Path(args.out), args.rounds)
    print(latency.table(report))


def cmd_testset(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    docs = documents(client, args.collection)
    rejected: dict[str, int] = {}
    if args.provider:
        provider = providers()[args.provider]
        public = {c.name for c in corpora.load_corpora()} | set(args.public)
        if not provider.is_local and args.collection not in public:
            sys.exit(f"refusing to send collection '{args.collection}' to hosted provider {provider.name}")
        llm = Llm(provider, rpm=args.rpm)
        cases, rejected = testset.llm_cases(docs, llm, args.size, progress=lambda n: print(f"\r{n}", end=""))
        source = "synthetic"
    else:
        foreign = documents(client, args.foreign) if args.foreign else []
        cases = testset.template_cases(docs, foreign, args.size)
        source = "template"
    description = json.dumps({"source": source, "size": len(cases), "rejected": rejected})
    eval_set: dict[str, Any] = client.post(
        "/v1/eval-sets", {"collection": args.collection, "name": args.name, "description": description}
    )
    client.put(f"/v1/eval-sets/{eval_set['id']}/cases", [c.payload() for c in cases])
    kinds = {k: sum(c.kind == k for c in cases) for k in testset.KINDS}
    print(f"\neval set {eval_set['id']} ({source}): {len(cases)} cases {kinds} rejected {rejected}")


def cmd_stage1(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    sets = client.get("/v1/eval-sets", collection=args.collection)
    eval_set = next(s for s in sets if s["name"] == args.eval_set or s["id"] == args.eval_set)
    source = json.loads(eval_set.get("description") or "{}").get("source", "unknown")
    indexes = [i for i in client.indexes(args.collection) if i["status"] == "ready"]
    arms = runner.arms_for(indexes, tuple(args.modes))
    if args.rerank:
        best = next(a for a in arms if a.mode == "hybrid")
        arms.append(runner.Arm(f"{best.pipeline}/hybrid+rerank", best.index_id, best.pipeline, rerank=True))

    def progress(arm: str, done: int, total: int) -> None:
        print(f"\r{arm}: {done}/{total}", end="", file=sys.stderr)

    detail = runner.stage1(client, args.collection, eval_set, arms, source, args.name, args.notes, progress)
    table = runner.leaderboard(detail)
    out = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(f"# {args.name}\n\n{table}\n", encoding="utf-8")
    print(f"\n{table}\n\nwritten to {out}")


def cmd_gate(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    sets = client.get("/v1/eval-sets", collection=args.collection)
    eval_set = next(s for s in sets if s["name"] == args.eval_set or s["id"] == args.eval_set)
    cases = [c for c in client.get(f"/v1/eval-sets/{eval_set['id']}/cases") if c["gold_spans"]]
    index = next(i for i in client.indexes(args.collection) if i["status"] == "ready")
    arm = runner.Arm("gate/hybrid", index["id"], index.get("pipeline") or "default")
    rows = runner.run_arm(client, args.collection, arm, cases, RUNS / "gate" / f"{int(time.time())}.jsonl")
    question = {c["id"]: c["question"] for c in cases}
    current = {question[r["case_id"]]: r["recall_at_budget"] for r in rows if "recall_at_budget" in r}
    baseline_path = Path(args.baseline)
    if args.update:
        meta = {"eval_set": eval_set["name"], "pipeline": arm.pipeline, "questions": len(current)}
        gate.save(baseline_path, current, meta)
        print(f"baseline written: {len(current)} questions, recall {sum(current.values()) / len(current):.3f}")
        return
    verdict = gate.compare(current, gate.load(baseline_path))
    report = verdict.markdown()
    print(report)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as sink:
            sink.write(report + "\n")
    if not verdict.passed:
        sys.exit(1)


def cmd_calibrate(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    experiment = next(e for e in client.get("/v1/experiments") if args.experiment in (e["name"], e["id"]))
    detail = client.get(f"/v1/experiments/{experiment['id']}")
    result = next(r for r in detail["results"] if r["config_name"] == args.config)
    rows = calibrate.examples(result["per_case"])
    fitted = calibrate.calibrate(rows, args.target_risk)
    floor = client.get("/v1/calibration")["retrieval_floor"]
    source = (
        f"conformal risk control on {experiment['data_source']} retrieval labels "
        f"({experiment['name']}, {args.config}); answers not judged by an LLM"
    )
    body = calibrate.payload(fitted, args.target_risk, floor, source)
    client.put("/v1/calibration", body)
    out = ROOT / "benchmarks" / "results" / f"{experiment['name']}-calibration.json"
    out.write_text(json.dumps(body, indent=1) + "\n", encoding="utf-8")
    m = fitted.model
    c = fitted.chosen
    print(f"fit on {fitted.fit_cases}, calibrated on {fitted.calibration_cases}")
    print(f"z = {m.bias:.2f} + {m.w_top:.2f}*top + {m.w_gap:.2f}*gap + coverage term")
    print(f"threshold {c.threshold:.3f}: coverage {c.coverage:.1%}, risk {c.risk:.1%}, ", end="")
    print(f"conformal bound {c.risk_upper:.1%} (target {args.target_risk:.0%})")
    print(f"written to {out}")


def main() -> None:
    parser = argparse.ArgumentParser(prog="lumen-lab")
    parser.add_argument("--url", default="http://127.0.0.1:7700")
    sub = parser.add_subparsers(required=True)

    p = sub.add_parser("corpora", help="fetch the pinned benchmark corpora into data/corpora")
    p.add_argument("names", nargs="*")
    p.set_defaults(func=cmd_corpora)

    p = sub.add_parser("latency", help="measure per-stage retrieval latency against a running server")
    p.add_argument("--collection", default="rust")
    p.add_argument("--rounds", type=int, default=3)
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "latency" / "m1.json"))
    p.set_defaults(func=cmd_latency)

    p = sub.add_parser("testset", help="generate an eval set (LLM with --provider, else labelled template fallback)")
    p.add_argument("--collection", required=True)
    p.add_argument("--name", required=True)
    p.add_argument("--size", type=int, default=300)
    p.add_argument("--provider")
    p.add_argument("--rpm", type=float, default=20.0)
    p.add_argument("--foreign", help="collection whose passages become unanswerable questions (template mode)")
    p.add_argument("--public", nargs="*", default=["rust"], help="collections allowed to reach hosted providers")
    p.set_defaults(func=cmd_testset)

    p = sub.add_parser("stage1", help="retrieval metrics for every ready index and mode, uploaded as an experiment")
    p.add_argument("--collection", required=True)
    p.add_argument("--eval-set", required=True)
    p.add_argument("--name", required=True)
    p.add_argument("--modes", nargs="+", default=["hybrid", "dense", "bm25"])
    p.add_argument("--rerank", action="store_true")
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_stage1)

    p = sub.add_parser("gate", help="CI quality gate: paired bootstrap of recall against a committed baseline")
    p.add_argument("--collection", required=True)
    p.add_argument("--eval-set", required=True)
    p.add_argument("--baseline", default=str(ROOT / "benchmarks" / "gate" / "baseline.json"))
    p.add_argument("--update", action="store_true", help="write the baseline instead of comparing")
    p.set_defaults(func=cmd_gate)

    p = sub.add_parser("calibrate", help="fit abstention confidence and pick its threshold with conformal risk control")
    p.add_argument("--experiment", required=True)
    p.add_argument("--config", default="default/hybrid")
    p.add_argument("--target-risk", type=float, default=0.05)
    p.set_defaults(func=cmd_calibrate)

    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()

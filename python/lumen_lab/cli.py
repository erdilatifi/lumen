import argparse
import io
import json
import os
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

from lumen_lab import (
    calibrate,
    claims,
    corpora,
    external,
    gate,
    holdout,
    latency,
    optimize,
    parity,
    projection,
    replay,
    runner,
    stage2,
    testset,
    training,
    trust,
)
from lumen_lab.client import Lumen
from lumen_lab.llm import Llm, providers
from lumen_lab.paths import ROOT, RUNS

LABEL_NOTES = {
    "human": "Labels written by hand.",
    "llm": "Labels written by an LLM without seeing the construction labels; not human labels.",
    "construction": "Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.",
}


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
    built = [i for i in client.indexes(args.collection) if i["status"] == "ready"]
    ready = sorted(built, key=lambda i: i["created_at"])
    indexes = list({i.get("pipeline"): i for i in ready}.values())
    if args.indexes:
        indexes = [i for i in indexes if i.get("pipeline") in args.indexes]
    arms = runner.arms_for(indexes, tuple(args.modes))
    base = next(a for a in arms if a.mode == "hybrid")
    if args.rerank:
        arms.append(runner.Arm(f"{base.pipeline}/hybrid+rerank", base.index_id, base.pipeline, rerank=True))
    for name in args.pipelines:
        arms.append(runner.Arm(f"{base.pipeline}/{name}", base.index_id, base.pipeline, rerank=None, override=name))

    def progress(arm: str, done: int, total: int) -> None:
        print(f"\r{arm}: {done}/{total}", end="", file=sys.stderr)

    detail = runner.stage1(
        client, args.collection, eval_set, arms, source, args.name, args.notes, progress, tuple(args.splits)
    )
    table = runner.leaderboard(detail)
    out = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(f"# {args.name}\n\n{table}\n", encoding="utf-8")
    print(f"\n{table}\n\nwritten to {out}")


def cmd_gate(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    sets = client.get("/v1/eval-sets", collection=args.collection)
    eval_set = next(s for s in sets if s["name"] == args.eval_set or s["id"] == args.eval_set)
    cases = [c for c in runner.scored(client.cases(eval_set["id"])) if c["gold_spans"]]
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
    fitted = calibrate.calibrate(calibrate.examples(result["per_case"]), args.target_risk)
    source = (
        f"conformal risk control on {experiment['data_source']} retrieval labels "
        f"({experiment['name']}, {args.config}); answers not judged by an LLM"
    )
    publish_calibration(client, experiment["collection_id"], fitted, args, source, experiment["name"])


def cmd_calibrate_answers(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    eval_set = find_eval_set(client, args.collection, args.eval_set)
    cases = runner.scored(client.cases(eval_set["id"]))
    answerable = {c["id"] for c in cases if c["gold_spans"]}
    known = {c["id"] for c in cases}
    rows = [r for r in stage2.load_rows(RUNS / "stage2" / f"{args.name}.jsonl").values() if r["case_id"] in known]
    fitted = calibrate.calibrate(calibrate.answer_examples(rows, answerable), args.target_risk, answers=True)
    generators = sorted({str(r["generator"]) for r in rows if r.get("generator") and not r.get("error")})
    source = (
        f"conformal risk control on LLM-judged answers ({args.name}, {eval_set['name']}; "
        f"answers by {', '.join(generators)}, judged against gold spans)"
    )
    collection = client.get(f"/v1/collections/{args.collection}")
    publish_calibration(client, collection["id"], fitted, args, source, args.name)


def publish_calibration(
    client: Lumen, collection_id: str, fitted: calibrate.Result, args: argparse.Namespace, source: str, name: str
) -> None:
    floor = client.get("/v1/calibration")["retrieval_floor"]
    body = calibrate.payload(fitted, args.target_risk, floor, source)
    client.put(f"/v1/calibration?collection={collection_id}", body)
    if args.default:
        client.put("/v1/calibration", body)
    out = ROOT / "benchmarks" / "results" / f"{name}-calibration.json"
    out.write_text(json.dumps(body, indent=1) + "\n", encoding="utf-8")
    m = fitted.model
    c = fitted.chosen
    print(f"fit on {fitted.fit_cases}, calibrated on {fitted.calibration_cases}")
    print(f"z = {m.bias:.2f} + {m.w_top:.2f}*top + {m.w_gap:.2f}*gap + {m.w_coverage:.2f}*coverage")
    print(f"threshold {c.threshold:.3f}: coverage {c.coverage:.1%}, risk {c.risk:.1%}, ", end="")
    print(f"conformal bound {c.risk_upper:.1%} (target {args.target_risk:.0%})")
    print(f"written to {out}")


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def write_jsonl(path: Path, rows: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows), encoding="utf-8")


def cmd_claims(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    index = next(i for i in client.indexes(args.collection) if i["status"] == "ready")
    chunks = [claims.Chunk(c["document_id"], c["start"], c["text"]) for c in index_chunks(client, index["id"])]
    build, wanted = (claims.build_swaps, claims.SWAPS) if args.swaps else (claims.build, claims.MIX)
    built = build(chunks, seed=args.seed)
    kind = "swaps" if args.swaps else "construction"
    out = args.out or str(ROOT / "benchmarks" / "labels" / f"claims-{kind}.jsonl")
    write_jsonl(Path(out), [c.payload() for c in built])
    mix = {k: sum(c.construction == k for c in built) for k in wanted}
    print(f"{len(built)} claims from {len(chunks)} chunks {mix} -> {out}")


def cmd_label(args: argparse.Namespace) -> None:
    items = read_jsonl(Path(args.claims))
    out = Path(args.out)
    done = {r["id"]: r for r in read_jsonl(out)} if out.exists() else {}
    keys = {"s": "supported", "p": "partial", "u": "unsupported"}
    for item in items:
        if item["id"] in done:
            continue
        print("\n" + "=" * 72 + f"\n{item['id']}  ({len(done)}/{len(items)} labelled)\n")
        print(item["premise"]["text"][:1800])
        print(f"\nCLAIM: {item['claim']}\n")
        answer = ""
        while answer not in keys and answer != "q":
            answer = input("supported / partial / unsupported? [s/p/u, q to stop] ").strip().lower()
        if answer == "q":
            break
        done[item["id"]] = {**item, "label": keys[answer], "labeller": "human"}
        write_jsonl(out, list(done.values()))
    print(f"{len(done)} human labels in {out}")


def cmd_bakeoff(args: argparse.Namespace) -> None:
    items = read_jsonl(Path(args.claims))
    scores_path = Path(args.scores) if args.scores else RUNS / "bakeoff" / f"{Path(args.claims).stem}-scores.jsonl"
    if not args.scores:
        scores_path.parent.mkdir(parents=True, exist_ok=True)
        command = [args.lumen, "lab", "verify-bench", args.claims, "--verifiers", args.verifiers]
        subprocess.run([*command, "--out", str(scores_path)], check=True)
    rows = claims.evaluate(items, read_jsonl(scores_path), two_class=args.binary)
    labellers = {i.get("labeller", "construction") for i in items}
    source = labellers.pop() if len(labellers) == 1 else "mixed"
    report = claims.table(rows)
    name = args.name or f"verifier-bakeoff-{source}"
    out = ROOT / "benchmarks" / "results" / f"{name}.md"
    note = LABEL_NOTES.get(source, f"Labels from {source}.")
    out.write_text(f"# {name}\n\n{len(items)} claims. {note}\n\n{report}\n", encoding="utf-8")
    print(f"{report}\n\nwritten to {out}")


def cmd_umap(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=600)
    started = time.time()
    vectors = projection.parse_vectors(client.raw(f"/v1/indexes/{args.index}/vectors"))
    layout = projection.parse_layout(client.raw(f"/v1/indexes/{args.index}/projection", method="pca"))
    clusters = client.get(f"/v1/indexes/{args.index}/projection/meta", method="pca")["clusters"]
    positions = projection.umap3(vectors.values, seed=args.seed, neighbours=args.neighbours)
    body = projection.upload("umap", vectors.pks, positions, layout, clusters)
    client.put(f"/v1/indexes/{args.index}/projection", body)
    print(f"umap layout for {len(vectors.pks)} chunks uploaded in {time.time() - started:.0f}s")


def cmd_export_replay(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=600)
    counts = replay.export(client, args.collections, Path(args.out), args.answers, args.retrievals)
    size = sum(f.stat().st_size for f in Path(args.out).rglob("*") if f.is_file())
    print(f"replay written to {args.out}: {counts}, {size / 1e6:.1f} MB")


def index_chunks(client: Lumen, index_id: str) -> list[dict[str, Any]]:
    chunks: list[dict[str, Any]] = []
    after: str | None = None
    while True:
        page = client.get(f"/v1/indexes/{index_id}/chunks", limit=2000, **({"after": after} if after else {}))
        chunks += page["items"]
        after = page.get("next")
        if not after:
            return chunks


def cmd_training_data(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    sets = client.get("/v1/eval-sets", collection=args.collection)
    eval_set = next(s for s in sets if args.eval_set in (s["name"], s["id"]))
    collection = client.get(f"/v1/collections/{args.collection}")
    chunks = index_chunks(client, collection["default_index_id"])
    rows = training.pairs(runner.scored(client.cases(eval_set["id"])), chunks)
    if args.self_supervised or args.adapt:
        uris = {d["id"]: d["uri"] for d in client.get(f"/v1/collections/{args.collection}/documents")}
        sources = ("train", "dev", "test") if args.adapt else ("train",)
        rows += training.self_supervised(chunks, uris, sources)
    out = Path(args.out)
    write_jsonl(out / "pairs.jsonl", rows)
    corpus = [{"id": c["id"], "document_id": c["document_id"], "text": c["text"]} for c in chunks]
    write_jsonl(out / "corpus.jsonl", corpus)
    splits = {s: sum(r["split"] == s for r in rows) for s in ("train", "dev", "test")}
    print(f"{len(rows)} pairs {splits} and {len(chunks)} corpus chunks -> {out}")


def cmd_stage2(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=300)
    public = {c.name for c in corpora.load_corpora()} | set(args.public)
    chosen = [providers()[n] for n in (args.generator, args.judge)]
    if any(not p.is_local for p in chosen) and args.collection not in public:
        sys.exit(f"refusing to send collection '{args.collection}' to a hosted provider")
    sets = client.get("/v1/eval-sets", collection=args.collection)
    eval_set = next(s for s in sets if args.eval_set in (s["name"], s["id"]))
    cases = client.cases(eval_set["id"])
    cases = [c for c in runner.scored(cases) if c["split"] in args.splits]
    path = RUNS / "stage2" / f"{args.name}.jsonl"
    rows = stage2.load_rows(path)
    judge = Llm(chosen[1], rpm=args.rpm)
    texts: dict[str, str] = {}

    def text(document_id: str) -> str:
        if document_id not in texts:
            texts[document_id] = client.get(f"/v1/documents/{document_id}")["text"]
        return texts[document_id]

    budget = args.limit
    pace, last_answer = 60.0 / args.rpm, 0.0
    for i, case in enumerate(cases):
        row = rows.get(case["id"])
        if row is None or row.get("error"):
            if budget <= 0:
                break
            time.sleep(max(0.0, pace - (time.monotonic() - last_answer)))
            last_answer = time.monotonic()
            row = stage2.answer(client, args.collection, case, args.generator, args.index)
            rows[case["id"]] = row
            budget -= 1
        needs_judge = row["answer"] and not row.get("error") and case["gold_spans"] and "judge" not in row
        if needs_judge and row.get("abstain_reason") != "no_evidence":
            row["judge"] = stage2.judge(judge, case, row, stage2.evidence(text, case))
        stage2.save_rows(path, rows)
        print(f"\r{i + 1}/{len(cases)}", end="", file=sys.stderr)
    judged = [r for r in rows.values() if "judge" in r]
    counts = {v: sum(r["judge"]["verdict"] == v for r in judged) for v in stage2.VERDICTS}
    print(f"\n{len(rows)} answered of {len(cases)}, {len(judged)} judged {counts} -> {path}")


def find_eval_set(client: Lumen, collection: str, name: str) -> dict[str, Any]:
    sets = client.get("/v1/eval-sets", collection=collection)
    found: dict[str, Any] = next(s for s in sets if name in (s["name"], s["id"]))
    return found


def eval_bundle(client: Lumen, collection: str, name: str) -> dict[str, Any]:
    eval_set = find_eval_set(client, collection, name)
    cases = runner.scored(client.cases(eval_set["id"]))
    keys = ("id", "question", "kind", "split", "gold_spans", "stale")
    listed = {d["id"]: d for d in client.get(f"/v1/collections/{collection}/documents")}
    return {
        "name": eval_set["name"],
        "collection": collection,
        "data_source": json.loads(eval_set.get("description") or "{}").get("source", "unknown"),
        "documents": [
            {
                "id": d.id,
                "uri": d.uri,
                "revision": listed[d.id]["revision"],
                "content_hash": listed[d.id]["content_hash"],
                "text": d.text,
            }
            for d in documents(client, collection)
        ],
        "cases": [{k: c[k] for k in keys} for c in cases],
    }


def cmd_export_eval_set(args: argparse.Namespace) -> None:
    bundle = eval_bundle(Lumen(args.url), args.collection, args.eval_set)
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(bundle, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"{len(bundle['cases'])} cases and {len(bundle['documents'])} documents -> {out}")


def cmd_score_external(args: argparse.Namespace) -> None:
    if args.bundle:
        bundle = json.loads(Path(args.bundle).read_text(encoding="utf-8"))
    elif args.collection and args.eval_set:
        bundle = eval_bundle(Lumen(args.url), args.collection, args.eval_set)
    else:
        sys.exit("give --bundle, or --collection and --eval-set with a running server")
    docs = [external.Document(d["id"], d["uri"], d["text"]) for d in bundle["documents"]]
    result = external.score(bundle["cases"], docs, read_jsonl(Path(args.results)), args.budget)
    name = args.name or f"{Path(args.results).stem}-on-{bundle['name']}"
    text = external.report(name, bundle["data_source"], result)
    if args.baseline:
        baseline = external.score(bundle["cases"], docs, read_jsonl(Path(args.baseline)), args.budget)
        text += "\n" + external.compare(baseline, result, Path(args.baseline).stem)
    print(text)
    if args.out:
        Path(args.out).write_text(text + "\n", encoding="utf-8")
    if args.rows:
        write_jsonl(Path(args.rows), result["rows"])


def cmd_parity(args: argparse.Namespace) -> None:
    result = parity.check(args.lumen, args.model, Path(args.reference), args.query)
    print(f"{args.model}: {result}")
    if args.strict and not result.passed:
        sys.exit(1)


def cmd_trust(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=600)
    groups: dict[str, list[dict[str, Any]]] = {}
    for spec in args.sets:
        collection, name = spec.split(":", 1)
        cases = runner.scored(client.cases(find_eval_set(client, collection, name)["id"]))
        cases = [c for c in cases if holdout.split(c) in args.splits]
        out = RUNS / "trust" / args.name / f"{name}.jsonl"
        rows = trust.probe(client, collection, name, cases, out, progress(name), not args.no_verify)
        for split in args.splits:
            groups[f"{name} {split}"] = [r for r in rows if r["split"] == split]
    if args.out_of_scope:
        questions = read_jsonl(Path(args.out_of_scope))
        rows = []
        for collection in sorted({q["collection"] for q in questions}):
            mine = [q for q in questions if q["collection"] == collection]
            out = RUNS / "trust" / args.name / f"out-of-scope-{collection}.jsonl"
            rows += trust.probe(
                client, collection, "out-of-scope", mine, out, progress(f"oos {collection}"), not args.no_verify
            )
        groups["out-of-scope"] = rows
    table = trust.table(groups)
    report = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    report.write_text(f"# {args.name}\n\n{args.notes}\n\n{table}\n", encoding="utf-8")
    print(f"\n{table}\n\nwritten to {report}")


def optimize_rows(name: str, sets: list[str]) -> list[dict[str, Any]]:
    return optimize.load([RUNS / "optimize" / name / f"{spec.split(':', 1)[1]}.jsonl" for spec in sets])


def cmd_optimize_dump(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=600)
    for spec in args.sets:
        collection, name = spec.split(":", 1)
        cases = [c for c in client.cases(find_eval_set(client, collection, name)["id"]) if c["gold_spans"]]
        out = RUNS / "optimize" / args.name / f"{name}.jsonl"
        optimize.dump(client, collection, name, cases, args.pipeline, out, progress(name))
    print()


def cmd_optimize(args: argparse.Namespace) -> None:
    rows = optimize_rows(args.dump, args.sets)
    dev = optimize.split_rows(rows, holdout.DEV)
    cost = optimize.cost_model(rows)
    saved = RUNS / "optimize" / args.dump / f"{args.name}.front.json"
    if args.reuse:
        stored = json.loads(saved.read_text(encoding="utf-8"))
        searched = stored["searched"]
        results = [(optimize.Config(**p["config"]), p["metrics"]) for p in stored["front"]]
    else:
        results = optimize.search(dev, cost, seed=args.seed, progress=progress("generations"))
        searched = len(results)
    base = optimize.score(dev, optimize.BASELINE, cost)
    best, _ = optimize.knee(results, base)
    front = optimize.front(results)
    shown = optimize.thin([r for r in front if r[0] != best], args.keep - 2)
    configs = [("baseline", optimize.BASELINE), (f"knee {best.name()}", best)] + [(c.name(), c) for c, _ in shown]
    lines = [
        f"# {args.name}",
        "",
        f"{args.notes}",
        "",
        f"Searched {searched} configurations on {len(dev)} dev cases; {len(front)} on the Pareto front.",
        f"Latency model: {cost.base_ms:.1f} ms base + {cost.rerank_ms_per_pair:.1f} ms per reranked pair.",
        "",
        f"Knee: `{best.name()}`",
        "",
        "| Split | Set | Config | Recall@budget | nDCG@10 | MRR | Tokens | Latency ms |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    held: list[str] = []
    client = Lumen(args.url, timeout=600) if args.upload else None
    for spec in args.sets:
        collection, name = spec.split(":", 1)
        for split in (holdout.DEV, holdout.HELD_OUT):
            part = [r for r in optimize.split_rows(rows, split) if r["set"] == name]
            if not part:
                continue
            for label, c in (("baseline", optimize.BASELINE), ("knee", best)):
                s = optimize.score(part, c, cost)
                lines.append(
                    f"| {split} | {name} | {label} | {s['recall']:.3f} | {s['ndcg']:.3f} | {s['mrr']:.3f} | "
                    f"{s['tokens']:.0f} | {s['latency_ms']:.0f} |"
                )
            if split == holdout.HELD_OUT:
                for metric in ("recall", "ndcg", "tokens"):
                    d = optimize.paired(part, best, optimize.BASELINE, metric).delta
                    held.append(f"- {name} held-out {metric} delta (knee - baseline): {d}")
                if client:
                    eval_set = find_eval_set(client, collection, name)
                    source = json.loads(eval_set.get("description") or "{}").get("source", "synthetic")
                    optimize.upload(client, eval_set, args.name, configs, part, cost, source, args.notes)
    lines += ["", *held, ""]
    report = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    text = "\n".join(lines)
    report.write_text(text, encoding="utf-8")
    stored = {"searched": searched, "front": [{"config": optimize.to_dict(c), "metrics": m} for c, m in front]}
    saved.write_text(json.dumps(stored, indent=2), encoding="utf-8")
    print(f"\n{text}\nwritten to {report}")


def progress(name: str) -> Callable[[int, int], None]:
    return lambda done, total: print(f"\r{name}: {done}/{total}", end="", file=sys.stderr)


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
    p.add_argument("--indexes", nargs="*", default=[], help="index pipelines to include; all ready indexes if empty")
    p.add_argument("--pipelines", nargs="*", default=[], help="pipeline configs to run on the first index, hybrid")
    p.add_argument("--splits", nargs="+", default=["train", "dev", "test"])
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
    p.add_argument("--default", action="store_true", help="also make it the fallback for uncalibrated collections")
    p.set_defaults(func=cmd_calibrate)

    p = sub.add_parser("calibrate-answers", help="calibrate abstention on LLM-judged stage 2 answers")
    p.add_argument("--collection", required=True)
    p.add_argument("--eval-set", required=True)
    p.add_argument("--name", required=True, help="stage 2 run name")
    p.add_argument("--target-risk", type=float, default=0.05)
    p.add_argument("--default", action="store_true", help="also make it the fallback for uncalibrated collections")
    p.set_defaults(func=cmd_calibrate_answers)

    p = sub.add_parser("claims", help="build a claim set with labels by construction for the verifier bake-off")
    p.add_argument("--collection", default="rust")
    p.add_argument("--seed", type=int, default=11)
    p.add_argument("--swaps", action="store_true", help="number and name swaps against exact controls")
    p.add_argument("--out")
    p.set_defaults(func=cmd_claims)

    p = sub.add_parser("label", help="label claims by hand in the terminal (resumable)")
    p.add_argument("--claims", default=str(ROOT / "benchmarks" / "labels" / "claims-construction.jsonl"))
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "labels" / "claims-human.jsonl"))
    p.set_defaults(func=cmd_label)

    p = sub.add_parser("bakeoff", help="score verifiers against labelled claims: kappa with intervals and latency")
    p.add_argument("--claims", default=str(ROOT / "benchmarks" / "labels" / "claims-construction.jsonl"))
    p.add_argument("--scores", help="existing verify-bench output; otherwise the lumen binary is run")
    p.add_argument("--verifiers", default="lexical,nli-deberta-v3-xsmall,nli-deberta-v3-small")
    p.add_argument("--lumen", default=str(ROOT / "target" / "release" / "lumen"))
    p.add_argument("--name")
    p.add_argument("--binary", action="store_true", help="per-construction accuracy as supported vs not")
    p.set_defaults(func=cmd_bakeoff)

    p = sub.add_parser("umap", help="project an index to 3D with UMAP and upload it as a second Observatory layout")
    p.add_argument("--index", required=True)
    p.add_argument("--seed", type=int, default=7)
    p.add_argument("--neighbours", type=int, default=15)
    p.set_defaults(func=cmd_umap)

    p = sub.add_parser("export-replay", help="record collections, traces and projections for the backend-free web demo")
    p.add_argument("collections", nargs="*", default=["rust"])
    p.add_argument("--out", default=str(ROOT / "web" / "public" / "replay"))
    p.add_argument("--answers", type=int, default=30)
    p.add_argument("--retrievals", type=int, default=10)
    p.set_defaults(func=cmd_export_replay)

    p = sub.add_parser("training-data", help="export (question, gold chunk) pairs and corpus for the Kaggle notebook")
    p.add_argument("--collection", default="rust")
    p.add_argument("--eval-set", required=True)
    p.add_argument("--out", default=str(ROOT / "data" / "training" / "rust"))
    p.add_argument("--self-supervised", action="store_true", help="add heading and cloze pairs from train documents")
    p.add_argument(
        "--adapt",
        action="store_true",
        help="add heading and cloze pairs from every document, test documents included (corpus adaptation)",
    )
    p.set_defaults(func=cmd_training_data)

    p = sub.add_parser("stage2", help="answer test questions with a provider and judge them (resumable, cached)")
    p.add_argument("--collection", required=True)
    p.add_argument("--eval-set", required=True)
    p.add_argument("--name", required=True)
    p.add_argument("--generator", default="gemini")
    p.add_argument("--judge", default="gemini")
    p.add_argument("--index", help="index id; defaults to the collection's default index")
    p.add_argument("--splits", nargs="+", default=["train", "dev", "test"])
    p.add_argument("--limit", type=int, default=100, help="most new answers to generate in this run")
    p.add_argument("--rpm", type=float, default=2.0, help="answer calls and judge calls per minute, each")
    p.add_argument("--public", nargs="*", default=["rust", "rmcp"])
    p.set_defaults(func=cmd_stage2)

    p = sub.add_parser("export-eval-set", help="write an eval set with its documents to one portable JSON bundle")
    p.add_argument("--collection", required=True)
    p.add_argument("--eval-set", required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_export_eval_set)

    p = sub.add_parser("score-external", help="score another system's retrieval results against Lumen gold spans")
    p.add_argument("results", help="JSONL: one line per question with id or question, and ranked passages")
    p.add_argument("--bundle", help="eval bundle from export-eval-set; otherwise read from the server")
    p.add_argument("--collection")
    p.add_argument("--eval-set")
    p.add_argument("--baseline", help="another results JSONL to compare against, question by question")
    p.add_argument("--budget", type=int, default=runner.BUDGET_TOKENS)
    p.add_argument("--name")
    p.add_argument("--out", help="write the Markdown report here")
    p.add_argument("--rows", help="write per-question rows as JSONL here")
    p.set_defaults(func=cmd_score_external)

    p = sub.add_parser("parity", help="compare Lumen's ONNX embeddings with the notebook's reference vectors")
    p.add_argument("--model", required=True, help="registry id or onnx:<dir>")
    p.add_argument("--reference", required=True, help=".npz with texts and vectors")
    p.add_argument("--query", action="store_true")
    p.add_argument("--strict", action="store_true", help="exit 1 when the minimum cosine is below 0.999")
    p.add_argument("--lumen", default=str(ROOT / "target" / "release" / "lumen"))
    p.set_defaults(func=cmd_parity)

    p = sub.add_parser("trust", help="answer every case through /v1/query with the mock generator; dev and held-out")
    p.add_argument("--name", required=True)
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    p.add_argument("--out-of-scope", help="JSONL of out-of-scope questions with collection and question")
    splits = [holdout.DEV, holdout.HELD_OUT]
    p.add_argument("--splits", nargs="+", default=splits, choices=splits)
    p.add_argument("--no-verify", action="store_true", help="skip sentence verification; measures the bare pipeline")
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_trust)

    p = sub.add_parser("optimize-dump", help="record wide candidate lists with all scores for offline replay")
    p.add_argument("--name", required=True)
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    p.add_argument("--pipeline", default="m7-wide-rerank")
    p.set_defaults(func=cmd_optimize_dump)

    p = sub.add_parser("optimize", help="evolutionary Pareto search over pipeline configs on dev; report held-out")
    p.add_argument("--name", required=True)
    p.add_argument("--dump", required=True, help="name of an optimize-dump run")
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    p.add_argument("--seed", type=int, default=7)
    p.add_argument("--keep", type=int, default=14, help="front points uploaded per eval set")
    p.add_argument("--upload", action="store_true", help="upload the front as an experiment per eval set")
    p.add_argument("--reuse", action="store_true", help="read the saved front instead of searching again")
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_optimize)

    if isinstance(sys.stdout, io.TextIOWrapper):
        sys.stdout.reconfigure(encoding="utf-8")
    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()

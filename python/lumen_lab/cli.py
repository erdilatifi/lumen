import argparse
import asyncio
import csv
import functools
import hashlib
import importlib.metadata
import io
import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import time
from collections import Counter
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import asdict
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

import httpx
import numpy as np
import yaml

from lumen_lab import (
    aggrefact,
    attack,
    audit,
    autolab,
    backend_parity,
    backends,
    bakeoff,
    calibrate,
    cascade,
    chunkgold,
    citeaudit,
    claimaudit,
    claims,
    claims_guard,
    contract,
    corpora,
    drift,
    encoders,
    evidence,
    exactmeasure,
    exactset,
    experiments,
    external,
    gate,
    guardsets,
    htmlclean,
    labels,
    latency,
    load,
    margin,
    method_tables,
    mutate,
    neardup,
    novelty,
    optimize,
    parity,
    projection,
    public_sets,
    readme_claims,
    record,
    reference,
    regrade,
    relevance,
    replay,
    revbench,
    revisions,
    runner,
    selective,
    shown,
    slots,
    spanaudit,
    spangold,
    stage2,
    stats,
    survival,
    swapeval,
    swapset,
    t9,
    temporal,
    testset,
    tiers,
    traffic,
    training,
    trust,
    verify_input,
)
from lumen_lab.adapter.run import register as adapter_register
from lumen_lab.adapter.tiercli import register as tiers_register
from lumen_lab.capeval.cli import register as capeval_register
from lumen_lab.changeproof import register as change_proof_register
from lumen_lab.client import Lumen
from lumen_lab.corpuscert import register as corpus_cert_register
from lumen_lab.display.run import register as display_register
from lumen_lab.learnsim.run import register as learnsim_register
from lumen_lab.llm import Llm, providers
from lumen_lab.paths import CORPORA_DIR, ROOT, RUNS
from lumen_lab.recipe.run import register as recipe_register

LABEL_NOTES = {
    "human": "Labels written by hand.",
    "human-blind": "Blind hand labels from two reviewers, disagreements adjudicated; verifier verdicts were hidden.",
    "human-adjudicated": (
        "The owner's hand labels, with 24 of 100 corrected against the written rules by the AI coding assistant, "
        "which could see the construction labels and checker outputs; originals and reasons kept per claim. "
        "Not a blind human adjudication."
    ),
    "llm": "Labels written by an LLM without seeing the construction labels; not human labels.",
    "construction": "Labels by construction (exact, trimmed, joined, negated, swapped, foreign), not human labels.",
}
AUDIT_NAME = "blind-answer-audit"
AUDIT_PURPOSE = "blind answer audit sheets"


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
        avoid = [q["question"] for path in args.avoid for q in read_jsonl(Path(path))]
        cases, rejected = testset.llm_cases(
            docs, llm, args.size, seed=args.seed, progress=lambda n: print(f"\r{n}", end=""), avoid=avoid
        )
        source = "synthetic"
    else:
        foreign = documents(client, args.foreign) if args.foreign else []
        cases = testset.template_cases(docs, foreign, args.size, seed=args.seed)
        source = "template"
    description = json.dumps({"source": source, "size": len(cases), "rejected": rejected})
    eval_set: dict[str, Any] = client.post(
        "/v1/eval-sets", {"collection": args.collection, "name": args.name, "description": description}
    )
    client.put(f"/v1/eval-sets/{eval_set['id']}/cases", [c.payload() for c in cases])
    kinds = {k: sum(c.kind == k for c in cases) for k in testset.KINDS}
    print(f"\neval set {eval_set['id']} ({source}): {len(cases)} cases {kinds} rejected {rejected}")


def cmd_audit_unanswerable(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    provider = providers()[args.provider]
    public = {c.name for c in corpora.load_corpora()} | set(args.public)
    if not provider.is_local and args.collection not in public:
        sys.exit(f"refusing to send collection '{args.collection}' to hosted provider {provider.name}")
    eval_set = find_eval_set(client, args.collection, args.eval_set)
    asked = [c for c in client.cases(eval_set["id"]) if not c["gold_spans"] and c["split"] in args.splits]
    corpus = testset.index(documents(client, args.collection))
    llm = Llm(provider, rpm=args.rpm)
    out = Path(args.out)
    previous = read_jsonl(out) if out.exists() else []
    rows = testset.audit(
        llm, corpus, asked, eval_set["name"], previous, lambda n: print(f"\r{n}/{len(asked)}", end="", flush=True)
    )
    print()
    write_jsonl(out, rows)
    mine = [r for r in rows if r["eval_set"] == eval_set["name"]]
    failed = sum("error" in r for r in mine)
    print(
        f"{sum(r['answerable'] for r in mine)} of {len(mine)} questions labelled unanswerable are answered "
        f"in the corpus, {failed} unchecked -> {out}"
    )


def cmd_stage1(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    eval_set = find_eval_set(client, args.collection, args.eval_set)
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
    if len(detail["results"]) > 1 and all(r.get("per_case") for r in detail["results"]):
        table += "\n\n" + runner.sweep_table(detail["results"], base.name)
    recorded = {eval_set["name"]: (args.collection, client.cases(eval_set["id"]))}
    options = {"arms": [a.name for a in arms], "splits": args.splits}
    save_record(client, "stage1", args.name, recorded, {}, {}, options)
    out = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(f"# {args.name}\n\n{table}\n", encoding="utf-8")
    print(f"\n{table}\n\nwritten to {out}")


def cmd_gate(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    eval_set = find_eval_set(client, args.collection, args.eval_set)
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
    fitted = calibrate.calibrate(calibrate.examples(result["per_case"]), args.target_risk, risk_kind=args.risk)
    source = (
        f"{calibration_method(args.risk)} on {experiment['data_source']} retrieval labels "
        f"({experiment['name']}, {args.config}); answers not judged by an LLM"
    )
    publish_calibration(client, experiment["collection_id"], fitted, args, source, experiment["name"])


def cmd_margin(args: argparse.Namespace) -> None:
    labelled = margin.labels(margin.read_jsonl(Path(args.claims)))
    fits = margin.fit(margin.read_jsonl(Path(args.scores)), labelled)
    print(margin.table(fits))
    print(f"label type: {margin.LABEL_TYPE}")


def cmd_aggrefact(args: argparse.Namespace) -> None:
    summary = aggrefact.write_report(Path(args.shards), Path(args.out), Path(args.charts) if args.charts else None)
    print(json.dumps({"macro_bacc": summary["macro_bacc"]}, indent=2))


def cmd_verify_input(args: argparse.Namespace) -> None:
    single, five = verify_input.write(verify_input.read_claims(Path(args.claims)), Path(args.out))
    print(f"wrote {single} single requests and {five} five-claim requests to {args.out}")


def cmd_calibrate_answers(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    eval_set = find_eval_set(client, args.collection, args.eval_set)
    cases = runner.scored(client.cases(eval_set["id"]))
    answerable = {c["id"] for c in cases if c["gold_spans"]}
    known = {c["id"] for c in cases}
    rows = [r for r in stage2.load_rows(RUNS / "stage2" / f"{args.name}.jsonl").values() if r["case_id"] in known]
    fitted = calibrate.calibrate(
        calibrate.answer_examples(rows, answerable), args.target_risk, answers=True, risk_kind=args.risk
    )
    generators = sorted({str(r["generator"]) for r in rows if r.get("generator") and not r.get("error")})
    source = (
        f"{calibration_method(args.risk)} on LLM-judged answers ({args.name}, {eval_set['name']}; "
        f"answers by {', '.join(generators)}, judged against gold spans)"
    )
    collection = client.get(f"/v1/collections/{args.collection}")
    publish_calibration(client, collection["id"], fitted, args, source, args.name)


def cmd_reader_fit(args: argparse.Namespace) -> None:
    lines = [
        "| Run | Fit | Held | w_reader | Log loss without | Log loss with | Δ log loss [95% CI] | p"
        " | Brier without | Brier with | Δ Brier [95% CI] | p |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    tests = []
    for run in args.runs:
        rows = [r for path in sorted((RUNS / "trust" / run).glob("*.jsonl")) for r in read_jsonl(path)]
        g = calibrate.reader_gain(calibrate.trust_examples(rows))
        tests += [g.log_loss.p_value, g.brier.p_value]
        ll, br = g.log_loss.delta, g.brier.delta
        lines.append(
            f"| {run} | {g.fit_cases} | {g.held_cases} | {g.with_reader.w_reader:.3f}"
            f" | {g.scores_without.log_loss:.4f} | {g.scores_with.log_loss:.4f}"
            f" | {ll.mean:+.4f} [{ll.low:+.4f}, {ll.high:+.4f}] | {g.log_loss.p_value:.3f}"
            f" | {g.scores_without.brier:.4f} | {g.scores_with.brier:.4f}"
            f" | {br.mean:+.4f} [{br.low:+.4f}, {br.high:+.4f}] | {g.brier.p_value:.3f} |"
        )
    kept = stats.benjamini_hochberg(tests)
    table = "\n".join(lines) + f"\n\nBH at q 0.10 over {len(tests)} tests: {sum(kept)} distinguishable."
    report = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    report.write_text(f"# {args.name}\n\n{args.notes}\n\n{table}\n", encoding="utf-8")
    print(f"{table}\n\nwritten to {report}")


def calibration_method(risk: calibrate.RiskKind) -> str:
    if risk == "marginal":
        return "conformal risk control"
    return f"fixed-sequence exact binomial test of risk among answered ({1 - calibrate.DELTA:.0%} confidence)"


def publish_calibration(
    client: Lumen, collection_id: str, fitted: calibrate.Result, args: argparse.Namespace, source: str, name: str
) -> None:
    floor = client.get("/v1/calibration")["retrieval_floor"]
    body = calibrate.payload(fitted, args.target_risk, floor, source)
    client.put(f"/v1/calibration?collection={collection_id}", body)
    if args.default:
        client.put("/v1/calibration", body)
    suffix = "calibration" if fitted.risk_kind == "marginal" else "selective-calibration"
    out = ROOT / "benchmarks" / "results" / f"{name}-{suffix}.json"
    out.write_text(json.dumps(body | {"scores": asdict(fitted.scores)}, indent=1) + "\n", encoding="utf-8")
    m = fitted.model
    c = fitted.chosen
    print(f"fit on {fitted.fit_cases}, calibrated on {fitted.calibration_cases}")
    print(f"z = {m.bias:.2f} + {m.w_top:.2f}*top + {m.w_gap:.2f}*gap + {m.w_coverage:.2f}*coverage")
    bound = "conformal bound" if fitted.risk_kind == "marginal" else "exact upper bound among answered"
    if fitted.found:
        print(f"threshold {c.threshold:.3f}: coverage {c.coverage:.1%}, risk {c.risk:.1%}, ", end="")
        print(f"{bound} {c.risk_upper:.1%} (target {args.target_risk:.0%})")
    else:
        print(f"NO THRESHOLD meets {args.target_risk:.0%} {fitted.risk_kind} risk; ", end="")
        print(f"stored threshold {c.threshold:.3f} has coverage {c.coverage:.1%}")
    print(f"held calibration half, gated answers: {fitted.scores}")
    print(f"written to {out}")


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").split("\n") if line.strip()]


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


LABEL_RULES = """Judge each claim only against its passage, never against what you know.
  s supported    every part is in the passage or follows directly from it; paraphrase counts
  p partial      one part is in the passage, another part is not mentioned
  u unsupported  nothing is in the passage, or any part contradicts it:
                 a changed number, date, name, version or organization,
                 or "all/always/never" where the passage says "some/many/usually"
These are the rules of configs/prompts/judge.md, so human and judge labels are comparable."""


def cmd_label(args: argparse.Namespace) -> None:
    items = read_jsonl(Path(args.claims))
    out = Path(args.out)
    done = {r["id"]: r for r in read_jsonl(out)} if out.exists() else {}
    keys = {"s": "supported", "p": "partial", "u": "unsupported"}
    print(LABEL_RULES)
    for item in items:
        if item["id"] in done:
            continue
        print("\n" + "=" * 72 + f"\n{item['id']}  ({len(done)}/{len(items)} labelled)\n")
        print(item["premise"]["text"][:1800])
        print(f"\nCLAIM: {item['claim']}\n")
        answer = choose("supported / partial / unsupported? [s/p/u, q to stop] ", keys)
        if answer == "q":
            break
        done[item["id"]] = {**item, "label": keys[answer], "labeller": "human"}
        write_jsonl(out, list(done.values()))
    print(f"{len(done)} human labels in {out}")


def embed_questions(client: Lumen, collection: str, texts: list[str]) -> np.ndarray:
    index = next(i for i in client.indexes(collection) if i["status"] == "ready")
    vectors = [
        v
        for start in range(0, len(texts), 256)
        for v in client.post(f"/v1/indexes/{index['id']}/embed", {"texts": texts[start : start + 256], "query": True})
    ]
    return np.asarray(vectors, dtype=float)


def question_clusters(
    client: Lumen, collection: str, cases: list[dict[str, Any]], k: int, embed: bool
) -> dict[str, str]:
    if not embed or k < 2:
        return {c["id"]: key for key, group in tiers.groups(cases).items() for c in group}
    found = labels.kmeans(embed_questions(client, collection, [c["question"] for c in cases]), min(k, len(cases)))
    return {c["id"]: f"k{label}" for c, label in zip(cases, found, strict=True)}


def cmd_label_pick(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=600)
    collection, name = args.set.split(":", 1)
    rows = read_jsonl(RUNS / "trust" / args.run / f"{name}-{tiers.DEV}.jsonl")
    cases = {c["id"]: c for c in client.cases(find_eval_set(client, collection, name)["id"])}
    pool = [cases[r["case_id"]] for r in rows]
    k = max(2, round(args.n * (1 - args.random_share)) // 4)
    clusters = question_clusters(client, collection, pool, k, not args.no_embed)
    picks = labels.pick(rows, clusters, args.n, args.random_share, args.seed)
    by_row = {r["case_id"]: r for r in rows}
    sheet = [
        {
            **asdict(p),
            "set": name,
            "question": cases[p.case_id]["question"],
            "reference": cases[p.case_id].get("answer"),
            "shown": by_row[p.case_id]["shown"],
            "reason": by_row[p.case_id]["reason"],
            "votes": labels.votes(by_row[p.case_id]),
        }
        for p in picks
    ]
    out = Path(args.out or ROOT / "benchmarks" / "labels" / f"answers-sheet-{name}.jsonl")
    write_jsonl(out, sheet)
    kinds = {k: sum(p.pick == k for p in picks) for k in ("random", "disagreement")}
    print(f"{len(picks)} of {len(rows)} dev questions {kinds}, {sum(p.double for p in picks)} to label twice -> {out}")


def choose(prompt: str, keys: Iterable[str]) -> str:
    answer = ""
    while answer not in keys and answer != "q":
        try:
            answer = input(prompt).strip().lstrip("﻿").lower()
        except EOFError:
            return "q"
    return answer


def ask(prompt: str) -> bool | None:
    answer = choose(f"{prompt} [y/n, q to stop] ", ("y", "n"))
    return None if answer == "q" else answer == "y"


def cmd_label_answers(args: argparse.Namespace) -> None:
    items = [i for i in read_jsonl(Path(args.sheet)) if i["double"] or not args.double_only]
    out = Path(args.out or ROOT / "benchmarks" / "labels" / f"answers-{args.labeller}.jsonl")
    done = {r["case_id"]: r for r in read_jsonl(out)} if out.exists() else {}
    for item in items:
        if item["case_id"] in done:
            continue
        print("\n" + "=" * 72 + f"\n{item['case_id']}  ({len(done)}/{len(items)} labelled)\n")
        print(f"QUESTION: {item['question']}\n")
        if item.get("reference"):
            print(f"REFERENCE: {item['reference']}\n")
        print(f"SHOWN ({item['reason']}): {item['shown'] or '(abstained)'}\n")
        record: dict[str, Any] = {"case_id": item["case_id"], "labeller": args.labeller, "pick": item["pick"]}
        for field, prompt in (
            ("answerable", "Can the corpus answer this question?"),
            ("correct", "Is the shown answer correct?"),
            ("supported", "Is every shown sentence supported by its citations?"),
        ):
            if field != "answerable" and not item["shown"]:
                record[field] = False if field == "correct" else None
                continue
            value = ask(prompt)
            if value is None:
                print(f"{len(done)} labels in {out}")
                return
            record[field] = value
        done[item["case_id"]] = record
        write_jsonl(out, list(done.values()))
    print(f"{len(done)} labels in {out}")


def cmd_label_report(args: argparse.Namespace) -> None:
    first = read_jsonl(Path(args.labels))
    if args.second:
        for field, e in labels.kappa_report(first, read_jsonl(Path(args.second))).items():
            print(f"Cohen's kappa, {field}: {e}")
    _, name = args.set.split(":", 1)
    rows = read_jsonl(RUNS / "trust" / args.run / f"{name}-{tiers.DEV}.jsonl")
    judged = {r["case_id"]: float(bool(r["correct"])) for r in rows}
    sample = [r for r in first if r["pick"] == "random" and r["case_id"] in judged]
    estimate, rectifier = stats.ppi_mean(
        list(judged.values()), [judged[r["case_id"]] for r in sample], [float(bool(r["correct"])) for r in sample]
    )
    raw = sum(judged.values()) / len(judged) if judged else float("nan")
    print(f"judge correct rate {raw:.3f} on {len(judged)} dev questions")
    print(f"PPI correct rate {estimate} from {len(sample)} random hand labels; rectifier {rectifier:+.3f}")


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
    if args.reference:
        flips = claims.disagreement(read_jsonl(scores_path), args.reference)
        report += "\n\n" + claims.flips_table(args.reference, flips)
    name = args.name or f"verifier-bakeoff-{source}"
    out = ROOT / "benchmarks" / "results" / f"{name}.md"
    note = LABEL_NOTES.get(source, f"Labels from {source}.")
    out.write_text(f"# {name}\n\n{len(items)} claims. {note}\n\n{report}\n", encoding="utf-8")
    print(f"{report}\n\nwritten to {out}")


def cmd_judge_claims(args: argparse.Namespace) -> None:
    items = read_jsonl(Path(args.claims))
    provider = providers()[args.provider]
    llm = Llm(provider, rpm=args.rpm)
    template = claims.JUDGE_PROMPT.read_text(encoding="utf-8")
    stem = Path(args.claims).stem
    out = RUNS / "judge" / f"{stem}-{provider.name}.jsonl"
    done = {r["id"]: r for r in read_jsonl(out)} if out.exists() else {}

    def chat(prompt: str) -> str:
        return llm.chat([{"role": "user", "content": prompt}], temperature=0.0, max_tokens=2000)

    for item in items:
        if not done.get(item["id"], {}).get("valid"):
            done[item["id"]] = {**claims.judge(chat, template, item), "labeller": f"judge:{provider.model}"}
            write_jsonl(out, list(done.values()))
    rows = [done[i["id"]] for i in items]
    truth = [i["label"] for i in items]
    predicted = [r["label"] for r in rows]
    source = {i.get("labeller", "construction") for i in items}
    reference = source.pop() if len(source) == 1 else "mixed"
    name = f"judge-{stem}-{provider.name}"
    report = (
        f"# {name}\n\n{len(items)} claims judged by {provider.model} with `configs/prompts/judge.md`, "
        f"compared with labels from {reference}.\n\n"
        f"| κ 3-class | κ supported vs not | Malformed replies | Evidence not in passage |\n| --- | --- | --- | --- |\n"
        f"| {claims.kappa_interval(truth, predicted)} | {claims.kappa_interval(truth, predicted, two_class=True)} "
        f"| {sum(not r['valid'] for r in rows)} | {sum(not r['evidence_found'] for r in rows)} |\n"
    )
    path = ROOT / "benchmarks" / "results" / f"{name}.md"
    path.write_text(report, encoding="utf-8")
    print(f"{report}\nverdicts in {out}, {llm.calls} new calls; written to {path}")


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
    eval_set = find_eval_set(client, args.collection, args.eval_set)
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


def stage2_cases(args: argparse.Namespace, cases: list[dict[str, Any]]) -> list[dict[str, Any]]:
    scored = runner.scored(cases)
    if args.tier:
        scored = open_tier(args, args.eval_set, args.tier, scored, f"stage2 {args.name}")
    return [c for c in scored if c["split"] in args.splits]


def cmd_stage2(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=300)
    public = {c.name for c in corpora.load_corpora()} | set(args.public)
    chosen = [providers()[n] for n in (args.generator, args.judge)]
    if any(not p.is_local for p in chosen) and args.collection not in public:
        sys.exit(f"refusing to send collection '{args.collection}' to a hosted provider")
    eval_set = find_eval_set(client, args.collection, args.eval_set)
    cases = stage2_cases(args, client.cases(eval_set["id"]))
    path = RUNS / "stage2" / f"{args.name}.jsonl"
    rows = stage2.load_rows(path)
    if args.rejudge:
        for case in cases:
            rows.get(case["id"], {}).pop("judge", None)
    judge = Llm(chosen[1], rpm=args.rpm)
    texts: dict[str, str] = {}

    def text(document_id: str) -> str:
        if document_id not in texts:
            texts[document_id] = client.get(f"/v1/documents/{document_id}")["text"]
        return texts[document_id]

    budget = args.limit
    unjudged: list[str] = []
    pace, last_answer = 60.0 / args.rpm, 0.0
    for i, case in enumerate(cases):
        row = rows.get(case["id"])
        if row is None or row.get("error"):
            if budget <= 0:
                continue
            time.sleep(max(0.0, pace - (time.monotonic() - last_answer)))
            last_answer = time.monotonic()
            row = stage2.answer(client, args.collection, case, args.generator, args.index)
            rows[case["id"]] = row
            budget -= 1
        needs_judge = shown.graded(row) and not row.get("error") and case["gold_spans"] and "judge" not in row
        if needs_judge and row.get("abstain_reason") != "no_evidence":
            if graded := stage2.judge(judge, case, row, stage2.evidence(text, case)):
                row["judge"] = graded
            else:
                unjudged.append(case["id"])
        stage2.save_rows(path, rows)
        print(f"\r{i + 1}/{len(cases)}", end="", file=sys.stderr)
    judged = [r for r in rows.values() if "judge" in r]
    counts = {v: sum(r["judge"]["verdict"] == v for r in judged) for v in stage2.VERDICTS}
    print(f"\n{len(rows)} answered of {len(cases)}, {len(judged)} judged {counts} -> {path}")
    if unjudged:
        print(f"{len(unjudged)} judge replies were not JSON; run again to retry: {', '.join(unjudged)}")


def cmd_stage2_report(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    eval_set = find_eval_set(client, args.collection, args.eval_set)
    cases = {c["id"]: c for c in runner.scored(client.cases(eval_set["id"])) if c["split"] in args.splits}
    runs = {name: stage2.load_rows(RUNS / "stage2" / f"{name}.jsonl") for name in [*args.runs, args.baseline]}
    print(stage2.report(cases, runs, args.baseline))
    if not (args.audit or args.judge_audit):
        return
    audit = read_jsonl(Path(args.audit)) if args.audit else []
    relabelled = stage2.relabelled(audit, eval_set["name"]) & cases.keys()
    mine = [a for a in audit if a["eval_set"] == eval_set["name"]]
    checked = len({a["case_id"] for a in mine if a["case_id"] in relabelled and a.get("reviewed")})
    kept = {i: c for i, c in cases.items() if i not in relabelled}
    fixes = read_jsonl(Path(args.judge_audit)) if args.judge_audit else []
    regraded = stage2.overruled(runs, fixes, eval_set["name"])
    fixed = {(f["run"], f["case_id"]) for f in fixes if f["eval_set"] == eval_set["name"]}
    reviewed = [(n, i) for n, i in fixed if n in runs and i in runs[n] and i in kept]
    changed = sum(stage2.verdict(regraded[n][i]) != stage2.verdict(runs[n][i]) for n, i in reviewed)
    print(
        f"\nAudited: questions labelled unanswerable but answered in the corpus, left out: {len(relabelled)} "
        f"({checked} reviewed against the source); judge verdicts reviewed against the source: {len(reviewed)}, "
        f"changed: {changed}. Reviews are model-made, not human-verified.\n"
    )
    print(stage2.report(kept, regraded, args.baseline))


def audit_records(
    client: Lumen, db: sqlite3.Connection, specs: list[str], splits: Sequence[str], assistant: Mapping[Any, str]
) -> tuple[list[dict[str, Any]], list[dict[str, Any]], dict[str, Any], dict[str, Any]]:
    records: list[dict[str, Any]] = []
    practice: list[dict[str, Any]] = []
    outcomes: dict[str, Any] = {}
    runs: list[dict[str, Any]] = []
    texts: dict[str, str] = {}
    paths: dict[str, str] = {}
    sets: dict[str, list[dict[str, Any]]] = {}

    def text(document_id: str) -> str:
        if document_id not in texts:
            texts[document_id] = client.get(f"/v1/documents/{document_id}")["text"]
        return texts[document_id]

    for spec in specs:
        collection, set_name, run, version = spec.split(":")
        if collection not in paths:
            listed = client.get(f"/v1/collections/{collection}/documents")
            paths.update({d["id"]: d["uri"] for d in listed})
        if set_name not in sets:
            sets[set_name] = runner.scored(client.cases(find_eval_set(client, collection, set_name)["id"]))
        cases = {c["id"]: c for c in sets[set_name]}
        rows = stage2.load_rows(RUNS / "stage2" / f"{run}.jsonl")
        outcomes[run] = {}
        generators: Counter[str] = Counter()
        for case_id, row in sorted(rows.items()):
            case = cases.get(case_id)
            if case is None or case["split"] not in splits:
                continue
            visible = not row.get("error") and not row["abstained"] and bool(shown.graded(row))
            if case["split"] == "test":
                outcome = "error" if row.get("error") else "shown" if visible else "held"
                outcomes[run][case_id] = {"answerable": bool(case["gold_spans"]), "outcome": outcome}
            if not visible:
                continue
            hits = db.execute(
                "select sources, confidence, generator, claims from traces where query = ? and answer = ?",
                (case["question"], row["answer"]),
            ).fetchall()
            try:
                cited = audit.cited_only(shown.graded(row), audit.citations(hits, row))
            except audit.Invalid as e:
                if case["split"] != "test":
                    continue
                sys.exit(f"{run} {case_id}: {e}")
            item = {
                "collection": collection,
                "eval_set": set_name,
                "run": run,
                "version": version,
                "case_id": case_id,
                "split": case["split"],
                "labelled_answerable": bool(case["gold_spans"]),
                "judge": audit.JUDGE.get(stage2.verdict(row) or ""),
                "assistant": audit.JUDGE.get(assistant.get((set_name, run, case_id), "")),
                "generator": row["generator"],
                "question": case["question"],
                "reference": case.get("answer") if case["gold_spans"] else None,
                "gold": [
                    {"path": paths[s["document_id"]], "text": text(s["document_id"])[s["start"] : s["end"]]}
                    for s in case["gold_spans"] or []
                ],
                "answer": shown.graded(row),
                "sources": [{"tag": s["tag"], "path": paths[s["document_id"]], "text": s["text"]} for s in cited],
            }
            if case["split"] == "test":
                generators[row["generator"]] += 1
            (records if case["split"] == "test" else practice).append(item)
        runs.append(
            {"collection": collection, "eval_set": set_name, "run": run, "version": version, "generators": generators}
        )
    return records, practice, {"outcomes": outcomes, "runs": runs}, sets


KEY_FIELDS = (
    "item",
    "collection",
    "eval_set",
    "run",
    "version",
    "case_id",
    "labelled_answerable",
    "judge",
    "assistant",
    "generator",
)


def git_state() -> tuple[str, bool]:
    sha = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True, check=True)
    dirty = subprocess.run(["git", "status", "--porcelain"], cwd=ROOT, capture_output=True, text=True, check=True)
    return sha.stdout.strip(), bool(dirty.stdout.strip())


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def typed_labels(out: Path, names: Iterable[str]) -> list[str]:
    def typed(path: Path) -> bool:
        rows = list(csv.reader(io.StringIO(path.read_text(encoding="utf-8"))))[1:]
        return any(cell.strip() for row in rows for cell in row[1:])

    return [n for n in names if n.endswith(".csv") and (out / n).is_file() and typed(out / n)]


def write_sheets(out: Path, files: Mapping[str, str]) -> None:
    if typed := typed_labels(out, files):
        sys.exit(f"refusing to overwrite {out}: {', '.join(typed)} already hold labels")
    out.mkdir(parents=True, exist_ok=True)
    for name, content in files.items():
        (out / name).write_text(content, encoding="utf-8", newline="\n")


def cmd_audit_sheets(args: argparse.Namespace) -> None:
    out = Path(args.out)
    if out.exists():
        sys.exit(f"refusing to overwrite {out}; sheets are generated once")
    client = Lumen(args.url)
    assistant = {(a["eval_set"], a["run"], a["case_id"]): a["verdict"] for a in read_jsonl(Path(args.judge_audit))}
    db = sqlite3.connect(f"file:{Path(args.db).as_posix()}?mode=ro", uri=True)
    records, pool, key, sets = audit_records(client, db, args.runs, ("test", "dev"), assistant)
    splits = dict(s.split(":", 1) for s in args.split)
    eval_sets: dict[str, Any] = {}
    for set_name, cases in sets.items():
        manifest = tiers.load(splits[set_name])
        mine = {r["case_id"] for r in records if r["eval_set"] == set_name}
        counts = Counter(manifest.tier_of(c) or "untiered" for c in mine)
        eval_sets[set_name] = {"split": manifest.name, "tiers": dict(sorted(counts.items()))}
        for tier in tiers.TIERS:
            if counts[tier]:
                try:
                    tiers.open_tier(manifest.name, tier, cases, AUDIT_PURPOSE, AUDIT_NAME, AUDIT_NAME)
                except tiers.ReadRefused as e:
                    sys.exit(f"refused: {e}")
    items = audit.number(sorted(records, key=lambda r: (r["run"], r["case_id"])), "A", audit.SEEDS[0])
    practice = audit.number(
        [pool[i] for i in audit.order(len(pool), audit.SEEDS[0])[: audit.PRACTICE]], "P", audit.SEEDS[0]
    )
    pins = "\n".join(f"- {c.name}: {c.repo} at `{c.commit}`" for c in corpora.load_corpora())
    preface = f"Source corpora at the pinned revisions:\n\n{pins}"
    second = [items[i] for i in audit.order(len(items), audit.SEEDS[1])]
    files = {
        "sheet-r1.md": audit.sheet("Answer audit, reviewer 1", preface, items),
        "sheet-r2.md": audit.sheet("Answer audit, reviewer 2", preface, second),
        "labels-r1.csv": audit.template([i["item"] for i in items]),
        "labels-r2.csv": audit.template([i["item"] for i in second]),
        "practice.md": audit.sheet("Answer audit, practice", preface, practice),
        "practice-labels.csv": audit.template([i["item"] for i in practice]),
        "key.json": json.dumps(
            {
                "items": [{k: i[k] for k in KEY_FIELDS} for i in items],
                "practice": [{k: i[k] for k in KEY_FIELDS} for i in practice],
                **key,
            },
            indent=1,
        )
        + "\n",
    }
    write_sheets(out, files)
    sha, dirty = git_state()
    manifest_out = {
        "created": datetime.now(UTC).date().isoformat(),
        "git_sha": sha,
        "git_dirty": dirty,
        "seeds": list(audit.SEEDS),
        "runs": key["runs"],
        "judge": args.judge,
        "corpora": [{"name": c.name, "repo": c.repo, "commit": c.commit} for c in corpora.load_corpora()],
        "eval_sets": eval_sets,
        "files": {name: sha256(out / name) for name in files},
    }
    (out / "manifest.json").write_text(json.dumps(manifest_out, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(items)} items, {len(practice)} practice items -> {out}")
    for set_name, v in eval_sets.items():
        print(f"  {set_name}: {v['split']} {v['tiers']}")


def cmd_audit_analyse(args: argparse.Namespace) -> None:
    folder = Path(args.dir)
    manifest = json.loads((folder / "manifest.json").read_text(encoding="utf-8"))
    if sha256(folder / "key.json") != manifest["files"]["key.json"]:
        sys.exit("key.json changed since the sheets were generated")
    key = json.loads((folder / "key.json").read_text(encoding="utf-8"))
    items = [i["item"] for i in key["items"]]
    try:
        r1 = audit.read_labels((folder / "labels-r1.csv").read_text(encoding="utf-8"), items)
        r2 = audit.read_labels((folder / "labels-r2.csv").read_text(encoding="utf-8"), items)
    except audit.Invalid as e:
        sys.exit(f"labels: {e}")
    if not args.adjudication:
        for field, labels in audit.FIELDS.items():
            a = audit.agree([r1[i][field] for i in items], [r2[i][field] for i in items], labels)
            print(
                f"{field}: κ 3-class {audit.interval(a.three)}, κ worst vs rest {audit.interval(a.two)}, "
                f"raw agreement {audit.share(a.agreed, a.n)}"
            )
        found = audit.disagreements(r1, r2)
        target = folder / "adjudication.csv"
        if target.exists():
            sys.exit(f"{target} exists; fill it in and pass it with --adjudication")
        columns = ("item", "field", "r1", "r2", "label", "decided_by", "reason")
        target.write_text(audit.write_rows(found, columns), encoding="utf-8", newline="\n")
        print(f"{len(found)} disagreements -> {target}; decide each, then run again with --adjudication")
        return
    decisions = list(csv.DictReader(io.StringIO(Path(args.adjudication).read_text(encoding="utf-8"))))
    sha, dirty = git_state()
    provenance = {
        "date": datetime.now(UTC).date().isoformat(),
        "sha": sha + (" (working tree had changes)" if dirty else ""),
    }
    try:
        text = audit.report(args.name, manifest, key, r1, r2, decisions, provenance)
    except audit.Invalid as e:
        sys.exit(f"adjudication: {e}")
    target = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    target.write_text(text, encoding="utf-8", newline="\n")
    print(text)
    print(f"-> {target}")


def cmd_span_sheets(args: argparse.Namespace) -> None:
    out = Path(args.out)
    if out.exists():
        sys.exit(f"refusing to overwrite {out}; sheets are generated once")
    db = sqlite3.connect(f"file:{Path(args.db).as_posix()}?mode=ro", uri=True)
    pools = {}
    for population in spanaudit.POPULATIONS:
        cases = spanaudit.load_cases(db, population.eval_set)
        tier_ids: set[str] = set()
        if population.tier_split:
            try:
                opened = tiers.open_tier(
                    population.tier_split, tiers.DEV, cases, spanaudit.PURPOSE, spanaudit.NAME, spanaudit.NAME
                )
            except tiers.ReadRefused as e:
                sys.exit(f"refused: {e}")
            tier_ids = {c["id"] for c in opened}
        pools[population.eval_set] = spanaudit.eligible(cases, population, tier_ids)
    chosen, practice, summary = spanaudit.draw(pools)
    try:
        docs = spanaudit.documents(db, {s["document_id"] for c in chosen + practice for s in c["gold_spans"]})
        items = [spanaudit.record(c, docs) for c in chosen]
        trial = [spanaudit.record(c, docs) for c in practice]
    except spanaudit.Invalid as e:
        sys.exit(f"span-sheets: {e}")
    pins = "\n".join(f"- {c.name}: {c.repo} at `{c.commit}`" for c in corpora.load_corpora())
    files = spanaudit.sheets(items, trial, f"Source corpora at the pinned revisions:\n\n{pins}")
    write_sheets(out, files)
    sha, dirty = git_state()
    populations = {
        p.eval_set: {
            **summary[p.eval_set],
            "splits": list(p.splits),
            "tier": f"{p.tier_split}:dev" if p.tier_split else None,
        }
        for p in spanaudit.POPULATIONS
    }
    manifest_out = {
        "created": datetime.now(UTC).date().isoformat(),
        "git_sha": sha,
        "git_dirty": dirty,
        "seed": spanaudit.SEED,
        "prereg": spanaudit.PREREG,
        "corpora": [{"name": c.name, "repo": c.repo, "commit": c.commit} for c in corpora.load_corpora()],
        "eval_sets": populations,
        "files": {name: sha256(out / name) for name in files},
    }
    (out / "manifest.json").write_text(json.dumps(manifest_out, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(items)} items, {len(trial)} practice items -> {out}")
    for eval_set, v in populations.items():
        print(f"  {eval_set}: population {v['population']}, sample {v['sample']}")


def cmd_span_analyse(args: argparse.Namespace) -> None:
    folder = Path(args.dir)
    manifest = json.loads((folder / "manifest.json").read_text(encoding="utf-8"))
    if sha256(folder / "key.json") != manifest["files"]["key.json"]:
        sys.exit("key.json changed since the sheets were generated")
    key = json.loads((folder / "key.json").read_text(encoding="utf-8"))
    items = [i["item"] for i in key["items"]]
    try:
        r1 = audit.read_labels((folder / "labels-r1.csv").read_text(encoding="utf-8"), items, spanaudit.FIELDS)
        r2 = audit.read_labels((folder / "labels-r2.csv").read_text(encoding="utf-8"), items, spanaudit.FIELDS)
    except audit.Invalid as e:
        sys.exit(f"labels: {e}")
    if not args.adjudication:
        for field, labels in spanaudit.FIELDS.items():
            a = audit.agree([r1[i][field] for i in items], [r2[i][field] for i in items], labels)
            print(
                f"{field}: κ 3-class {audit.interval(a.three)}, κ worst vs rest {audit.interval(a.two)}, "
                f"raw agreement {audit.share(a.agreed, a.n)}"
            )
        target = folder / "adjudication.csv"
        if target.exists():
            sys.exit(f"{target} exists; fill it in and pass it with --adjudication")
        found = audit.disagreements(r1, r2, spanaudit.FIELDS)
        columns = ("item", "field", "r1", "r2", "label", "decided_by", "reason")
        target.write_text(audit.write_rows(found, columns), encoding="utf-8", newline="\n")
        print(f"{len(found)} disagreements -> {target}; decide each, then run again with --adjudication")
        return
    decisions = list(csv.DictReader(io.StringIO(Path(args.adjudication).read_text(encoding="utf-8"))))
    sha, dirty = git_state()
    provenance = {
        "date": datetime.now(UTC).date().isoformat(),
        "sha": sha + (" (working tree had changes)" if dirty else ""),
    }
    try:
        text = spanaudit.report(args.name, manifest, key, r1, r2, decisions, provenance, args.one_labeller)
    except audit.Invalid as e:
        sys.exit(f"adjudication: {e}")
    target = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    target.write_text(text, encoding="utf-8", newline="\n")
    print(text)
    print(f"-> {target}")


def provenance(seed: int, tier: str) -> list[str]:
    sha, dirty = git_state()
    return [
        f"- Date: {datetime.now(UTC).date().isoformat()}",
        f"- Commit: `{sha}`" + (" (working tree had changes)" if dirty else ""),
        f"- Seed: {seed}; tier: {tier}",
        f"- Pre-registration: `{selective.PREREG}`",
        "",
    ]


def dev_population(db: sqlite3.Connection, corpus: str, purpose: str) -> tuple[dict[str, dict[str, Any]], set[str]]:
    eval_set, split = selective.CORPORA[corpus]
    cases = selective.load_cases(db, eval_set)
    try:
        dev = {c["id"] for c in tiers.open_tier(split, tiers.DEV, cases, purpose, None, None)}
    except tiers.ReadRefused as e:
        sys.exit(f"refused: {e}")
    return {c["id"]: c for c in cases}, dev


def judged(
    db: sqlite3.Connection, run: str, fixes: list[dict[str, Any]], purpose: str
) -> tuple[list[selective.Outcome], Counter[str]]:
    corpus = run.split("-")[0]
    cases, dev = dev_population(db, corpus, purpose)
    eval_set = selective.CORPORA[corpus][0]
    rows = stage2.overruled({run: stage2.load_rows(RUNS / "stage2" / f"{run}.jsonl")}, fixes, eval_set)[run]
    unanswerable = read_jsonl(ROOT / "benchmarks" / "labels" / "unanswerable-audit.jsonl")
    mine = {i: r for i, r in rows.items() if i in dev}
    return selective.outcomes(mine, cases, stage2.relabelled(unanswerable, eval_set))


def read_db(path: str) -> sqlite3.Connection:
    return sqlite3.connect(f"file:{Path(path).as_posix()}?mode=ro", uri=True)


def cmd_regrade_shown(args: argparse.Namespace) -> None:
    db = read_db(args.db)
    model = f"{args.judge}/{providers()[args.judge].model}"
    judge = Llm(providers()[args.judge], rpm=args.rpm)
    records: list[dict[str, Any]] = []
    blocked: Counter[str] = Counter()
    affected: Counter[str] = Counter()

    def text(document_id: str) -> str:
        found = db.execute("select text from documents where id = ?", (document_id,)).fetchone()
        return str(found[0]) if found else ""

    for run in args.runs:
        corpus = run.split("-")[0]
        eval_set, split = selective.CORPORA[corpus]
        cases = {c["id"]: c for c in selective.load_cases(db, eval_set)}
        opened: set[str] = set()
        for tier in args.tiers:
            try:
                chosen = tiers.open_tier(
                    split, tier, list(cases.values()), "regrade-shown", args.candidate, args.milestone
                )
            except tiers.ReadRefused as e:
                sys.exit(f"refused: {e}")
            opened |= {c["id"] for c in chosen}
        for case_id, row in sorted(stage2.load_rows(RUNS / "stage2" / f"{run}.jsonl").items()):
            if not regrade.differs(row):
                continue
            affected[run] += 1
            if case_id not in opened:
                blocked[run] += 1
                continue
            case = cases[case_id]
            reference = db.execute("select answer from eval_cases where id = ?", (case_id,)).fetchone()
            hits = db.execute(
                "select sources, confidence, generator, claims from traces where query = ? and answer = ?",
                (case["question"], row["answer"]),
            ).fetchall()
            try:
                _, checked = claimaudit.trace(hits, row)
            except audit.Invalid as e:
                sys.exit(f"{run} {case_id}: {e}")
            visible = regrade.shown_text(row["answer"], checked)
            graded = stage2.judge(
                judge,
                {**case, "answer": reference[0] if reference else ""},
                {**row, "shown": visible},
                stage2.evidence(text, case),
            )
            if graded is None:
                sys.exit(f"{run} {case_id}: the judge gave no verdict")
            records.append(
                {
                    "run": run,
                    "case_id": case_id,
                    "eval_set": eval_set,
                    "split": split,
                    "draft_verdict": stage2.verdict(row),
                    "shown_verdict": graded["verdict"],
                    "reason": graded["reason"],
                    "dropped": sum(1 for c in checked if c["verdict"] != regrade.SUPPORTED),
                    "judge": model,
                }
            )
    out = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    header = provenance(selective.SEED, "+".join(args.tiers))
    out.write_text(
        regrade.report(args.runs, records, blocked, affected, model, header),
        encoding="utf-8",
        newline="\n",
    )
    labels = ROOT / "benchmarks" / "labels" / f"{args.name}.jsonl"
    labels.write_text("".join(json.dumps(r) + "\n" for r in records), encoding="utf-8", newline="\n")
    print(f"{len(records)} regraded, {sum(blocked.values())} outside the opened tiers -> {out}")


def cmd_near_duplicates(args: argparse.Namespace) -> None:
    entries = reference.reads()
    by_split: dict[str, list[dict[str, Any]]] = {}
    for name in args.exports:
        path = Path(name)
        try:
            split = neardup.logged_split(reference.digest(path.read_bytes()), entries)
        except neardup.Unlogged as e:
            sys.exit(f"refused: {path}: {e}")
        by_split.setdefault(split, []).extend(reference.read_jsonl(path))
    questions, passages = neardup.items(by_split)
    question_pairs = neardup.question_pairs(questions)
    passage_pairs = neardup.passage_pairs(passages)
    provider = providers()[args.judge]
    llm = Llm(provider, rpm=args.rpm)

    def chat(prompt: str) -> str:
        return llm.chat([{"role": "user", "content": prompt}], temperature=0.0, max_tokens=800)

    judged = []
    for a, b, score in sorted(question_pairs, key=lambda p: -p[2]):
        if score < neardup.QUESTION_CANDIDATE:
            break
        verdict = neardup.judge(chat, a.text, b.text)
        judged.append(
            {
                "source_a": a.key,
                "source_b": b.key,
                "group_a": a.group,
                "group_b": b.group,
                "where": neardup.kind(a, b),
                "cosine": round(score, 4),
                **verdict,
            }
        )
    groups = len({q.group for q in questions})
    sha, dirty = git_state()
    header = [
        f"- Date: {datetime.now(UTC).date().isoformat()}",
        f"- Commit: `{sha}`" + (" (working tree had changes)" if dirty else ""),
        f"- Command: `lumen-lab near-duplicates --exports {' '.join(Path(e).name for e in args.exports)}`",
    ]
    splits = {s: len(rs) for s, rs in by_split.items()}
    model = f"{args.judge}/{provider.model}"
    out = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    text = neardup.report(header, splits, question_pairs, passage_pairs, judged, groups, model)
    out.write_text(text, encoding="utf-8", newline="\n")
    labels = ROOT / "benchmarks" / "labels" / f"{args.name}.jsonl"
    public = [{k: v for k, v in j.items() if k != "reason"} for j in judged]
    labels.write_text("".join(json.dumps(j) + "\n" for j in public), encoding="utf-8", newline="\n")
    private = RUNS / "near-duplicates" / f"{args.name}.jsonl"
    private.parent.mkdir(parents=True, exist_ok=True)
    private.write_text("".join(json.dumps(j) + "\n" for j in judged), encoding="utf-8", newline="\n")
    print(f"{len(judged)} candidate question pairs judged -> {out}; reasons, which quote the data, in {private}")


def cmd_risk_coverage(args: argparse.Namespace) -> None:
    db = read_db(args.db)
    fixes = read_jsonl(Path(args.judge_audit))
    lines = ["# Answer quality: coverage at fixed risk", "", *provenance(selective.SEED, "dev")]
    lines += ["## Model-judged, dev tier", ""]
    for run in args.runs:
        items, dropped = judged(db, run, fixes, "risk-coverage")
        lines += selective.curve_section(f"{run}, dev tier", items, selective.MODEL_JUDGED)
        lines += [f"Left out: {dict(dropped) or 'none'}.", ""]
    if args.adjudication:
        folder = Path(args.audit_dir)
        key = json.loads((folder / "key.json").read_text(encoding="utf-8"))
        names = [i["item"] for i in key["items"]]
        decisions = list(csv.DictReader(io.StringIO(Path(args.adjudication).read_text(encoding="utf-8"))))
        try:
            r1 = audit.read_labels((folder / "labels-r1.csv").read_text(encoding="utf-8"), names)
            r2 = audit.read_labels((folder / "labels-r2.csv").read_text(encoding="utf-8"), names)
            merged, _ = audit.merge(r1, r2, decisions)
        except audit.Invalid as e:
            sys.exit(f"labels: {e}")
        lines += ["## Human-labelled, burned test-split cases", "", selective.HUMAN_NOTE, ""]
        for run in selective.DESIGN:
            rows = stage2.load_rows(RUNS / "stage2" / f"{run}.jsonl")
            items = selective.human_outcomes(key, merged, run, rows)
            lines += selective.curve_section(f"{run}, shown answers", items, "human-labelled")
    else:
        lines += ["## Human-labelled", "", "Not run: the blind answer audit is not adjudicated yet.", ""]
    target = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    target.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print(f"-> {target}")


def cmd_error_gates(args: argparse.Namespace) -> None:
    db = read_db(args.db)
    fixes = read_jsonl(Path(args.judge_audit))
    sets = {
        "Design set (M23 dev-tier rows, in-sample, model-judged with review)": (selective.DESIGN, fixes),
        "Check set (v2 dev-tier rows, model-judged without review)": (selective.CHECK, []),
    }
    lines = ["# Answer quality: error gates", "", *provenance(selective.SEED, "dev"), selective.GATE_NOTE, ""]
    for title, (runs, reviewed) in sets.items():
        lines += [f"## {title}", ""]
        pooled: list[selective.Outcome] = []
        for run in runs:
            items, dropped = judged(db, run, reviewed, "error-gates")
            pooled += items
            lines += selective.gate_rows(run, selective.family(items), None)
            lines += [f"Left out: {dict(dropped) or 'none'}.", ""]
        results = selective.family(pooled)
        checked = runs == selective.CHECK
        lines += selective.gate_rows("Pooled", results, selective.holm_family(results) if checked else None)
        if checked:
            verdicts = ", ".join(f"{' or '.join(r.gates)} {r.rule}" for r in results[: len(selective.FAMILY)])
            lines += [f"Decision rule on the check set, pooled: {verdicts}.", selective.RULE_NOTE, ""]
        lines += ["Answers the gates remove:", "", *selective.removed_examples(pooled, lambda i: i[:12])]
    target = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    target.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print("\n".join(lines))
    print(f"-> {target}")


def cmd_claim_sheets(args: argparse.Namespace) -> None:
    out = Path(args.out)
    if out.exists():
        sys.exit(f"refusing to overwrite {out}; sheets are generated once")
    db = read_db(args.db)
    records: list[dict[str, Any]] = []
    skipped: Counter[str] = Counter()
    population: dict[str, Any] = {}
    for corpus, (eval_set, split) in selective.CORPORA.items():
        cases, dev = dev_population(db, corpus, "blind claim audit sheets")
        runs = sorted((RUNS / "stage2").glob(f"{corpus}-*.jsonl"))
        found, lost = claimaudit.collect(db, runs, {i: c["question"] for i, c in cases.items()}, dev)
        records += [{**r, "eval_set": eval_set} for r in found]
        skipped += lost
        population[eval_set] = {
            "split": f"{split}:dev",
            "runs": [r.stem for r in runs],
            "sentences": dict(Counter(r["verdict"] for r in found)),
        }
    chosen = claimaudit.sample(records)
    items = audit.number(chosen, "C", audit.SEEDS[0])
    second = [items[i] for i in audit.order(len(items), audit.SEEDS[1])]
    names = [i["item"] for i in items]
    files = {
        "sheet-r1.md": claimaudit.sheet("Claim audit, reviewer 1", items),
        "sheet-r2.md": claimaudit.sheet("Claim audit, reviewer 2", second),
        "labels-r1.csv": audit.template(names, claimaudit.FIELDS),
        "labels-r2.csv": audit.template([i["item"] for i in second], claimaudit.FIELDS),
        "key.json": json.dumps({"items": items}, indent=1, ensure_ascii=False) + "\n",
        "README.md": claimaudit.README,
    }
    write_sheets(out, files)
    sha, dirty = git_state()
    manifest_out = {
        "created": datetime.now(UTC).date().isoformat(),
        "git_sha": sha,
        "git_dirty": dirty,
        "seeds": list(audit.SEEDS),
        "prereg": selective.PREREG,
        "population": population,
        "skipped": dict(skipped),
        "sample": dict(Counter(i["verdict"] for i in items)),
        "files": {name: sha256(out / name) for name in files},
    }
    (out / "manifest.json").write_text(json.dumps(manifest_out, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(items)} items of {len(records)} sentences -> {out}")
    print(json.dumps({k: manifest_out[k] for k in ("population", "skipped", "sample")}, indent=1))


def cmd_claim_labels(args: argparse.Namespace) -> None:
    folder = Path(args.dir)
    manifest = json.loads((folder / "manifest.json").read_text(encoding="utf-8"))
    if sha256(folder / "key.json") != manifest["files"]["key.json"]:
        sys.exit("key.json changed since the sheets were generated")
    items = json.loads((folder / "key.json").read_text(encoding="utf-8"))["items"]
    names = [i["item"] for i in items]
    try:
        r1 = audit.read_labels((folder / "labels-r1.csv").read_text(encoding="utf-8"), names, claimaudit.FIELDS)
        r2 = audit.read_labels((folder / "labels-r2.csv").read_text(encoding="utf-8"), names, claimaudit.FIELDS)
    except audit.Invalid as e:
        sys.exit(f"labels: {e}")
    both = [i for i in names if "skip" not in (r1[i]["label"], r2[i]["label"])]
    raters = audit.agree([r1[i]["label"] for i in both], [r2[i]["label"] for i in both], claimaudit.LABELS)
    agreement = audit.agreement_lines("Reviewer agreement (raw labels, skips left out)", {"label": raters})
    if not args.adjudication:
        print("\n".join(agreement))
        target = folder / "adjudication.csv"
        if target.exists():
            sys.exit(f"{target} exists; fill it in and pass it with --adjudication")
        columns = ("item", "field", "r1", "r2", "label", "decided_by", "reason")
        found = audit.disagreements(r1, r2, claimaudit.FIELDS)
        target.write_text(audit.write_rows(found, columns), encoding="utf-8", newline="\n")
        print(f"{len(found)} disagreements -> {target}; decide each, then run again with --adjudication")
        return
    decisions = list(csv.DictReader(io.StringIO(Path(args.adjudication).read_text(encoding="utf-8"))))
    try:
        merged, unresolved = audit.merge(r1, r2, decisions, claimaudit.FIELDS)
    except audit.Invalid as e:
        sys.exit(f"adjudication: {e}")
    human = {i: v["label"] for i, v in merged.items()}
    labels_out = ROOT / "benchmarks" / "labels" / f"{args.name}.jsonl"
    rows = claimaudit.claim_rows(items, human)
    labels_out.write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows), encoding="utf-8")
    lines = [f"# {args.name}", "", *provenance(audit.SEEDS[0], "dev"), *agreement, ""]
    lines += [
        f"Decided by the stricter label: {len(unresolved)}.",
        "",
        "## Stored verifier verdicts vs adjudicated labels",
        "",
    ]
    lines += claimaudit.analysis(items, human)
    lines += [
        "## Secondary: the current verifier on the same items",
        "",
        f"`lumen-lab bakeoff --claims {labels_out.relative_to(ROOT).as_posix()} --name {args.name}-bench`",
        "",
    ]
    target = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    target.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print("\n".join(lines))
    print(f"-> {target} and {labels_out}")


def cmd_revisions(args: argparse.Namespace) -> None:
    out = Path(args.out)
    manifest = revisions.build(out, history=Path(args.history))
    for p in manifest["pairs"]:
        print(f"{p['pair']}: {p['strata']}, {p['renames']} renames")
    print(f"-> {out}; next: cargo run -p lumen-cli -- lab remap {out / 'pairs.jsonl'} --out {out / 'remap.jsonl'}")


def revision_inputs(data: Path) -> tuple[list[dict[str, Any]], dict[str, Any], dict[str, Any], dict[str, Any]]:
    spans = read_jsonl(data / "spans.jsonl")
    documents = {d["id"]: d for d in read_jsonl(data / "pairs.jsonl")}
    manifest = json.loads((data / "manifest.json").read_text(encoding="utf-8"))
    items_path = data / "items.jsonl"
    if not items_path.exists():
        remap_rows = read_jsonl(data / "remap.jsonl")
        write_jsonl(items_path, revbench.run_methods(spans, list(documents.values()), remap_rows))
    items = read_jsonl(items_path)
    return items, {s["id"]: s for s in spans}, documents, manifest


def revision_provenance(data: Path) -> dict[str, str]:
    sha, dirty = git_state()
    return {
        "Date": datetime.now(UTC).date().isoformat(),
        "Commit": sha + (" (working tree had changes)" if dirty else ""),
        "Corpus manifest SHA-256": sha256(data / "manifest.json"),
        "Method outputs SHA-256": sha256(data / "items.jsonl"),
        "diff-match-patch": importlib.metadata.version("diff-match-patch"),
    }


def cmd_revision_sheet(args: argparse.Namespace) -> None:
    data, out = Path(args.data), Path(args.out)
    if out.exists():
        sys.exit(f"refusing to overwrite {out}; sheets are generated once")
    items, spans, documents, _ = revision_inputs(data)
    text, template, key = revbench.sheet(revbench.human_sample(items), spans, documents)
    out.mkdir(parents=True)
    files = {
        "sheet.md": text,
        "labels.csv": template,
        "labels-r2.csv": revbench.label_template(revbench.second_reviewer(list(key))),
        "key.json": json.dumps(key, indent=1) + "\n",
    }
    for name, content in files.items():
        (out / name).write_text(content, encoding="utf-8", newline="\n")
    provenance = {"items.jsonl": sha256(data / "items.jsonl"), **{n: sha256(out / n) for n in files}}
    (out / "manifest.json").write_text(json.dumps(provenance, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(key)} items -> {out}")


def second_labels(path: Path, key: Mapping[str, Any]) -> dict[str, dict[str, str]] | None:
    rows = list(csv.DictReader(io.StringIO(path.read_text(encoding="utf-8")))) if path.exists() else []
    if not any(r["class"].strip() for r in rows):
        return None
    return revbench.read_labels(path.read_text(encoding="utf-8"), {r["item"]: key[r["item"]] for r in rows})


def cmd_revision_bench(args: argparse.Namespace) -> None:
    data = Path(args.data)
    items, spans, documents, manifest = revision_inputs(data)
    human = args.labels is not None
    extra: list[str] = []
    if human:
        folder = Path(args.labels)
        recorded = json.loads((folder / "manifest.json").read_text(encoding="utf-8"))
        if recorded["key.json"] != sha256(folder / "key.json") or recorded["items.jsonl"] != sha256(
            data / "items.jsonl"
        ):
            sys.exit("key.json or items.jsonl changed since the sheet was generated")
        key = json.loads((folder / "key.json").read_text(encoding="utf-8"))
        try:
            labels = revbench.read_labels((folder / "labels.csv").read_text(encoding="utf-8"), key)
            second = second_labels(folder / "labels-r2.csv", key)
            extra = revbench.human_lines(items, key, labels, second, documents)
            items = revbench.apply_labels(items, key, labels, documents)
        except ValueError as e:
            sys.exit(f"labels: {e}")
    body, summary = revbench.report(items, spans, documents, manifest, human)
    text = revbench.document([*extra, *body], revision_provenance(data), human)
    target = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    target.write_text(text, encoding="utf-8", newline="\n")
    (data / f"{args.name}.json").write_text(json.dumps(summary, indent=1) + "\n", encoding="utf-8")
    print(text)
    print(f"-> {target}")


def write_audit(findings: Sequence[citeaudit.Finding], json_out: Path, md_out: Path) -> None:
    for path in (json_out, md_out):
        path.parent.mkdir(parents=True, exist_ok=True)
    report = citeaudit.json_report(findings)
    json_out.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
    md_out.write_text(citeaudit.markdown_report(findings), encoding="utf-8", newline="\n")


def cmd_public_sets(args: argparse.Namespace) -> None:
    for name in args.names or public_sets.BUILDERS:
        corpus, built = public_sets.build(name, args.size)
        spans = sum(len(c.gold) for c in built.cases)
        print(f"{corpus}: {len(built.docs)} documents, {len(built.cases)} questions, {spans} gold spans")


def cmd_public_import(args: argparse.Namespace) -> None:
    db = sqlite3.connect(f"file:{Path(args.db).as_posix()}?mode=ro", uri=True)
    client = Lumen(args.url)
    for name in args.names or public_sets.BUILDERS:
        corpus = public_sets.BUILDERS[name][0]
        cases = json.loads((CORPORA_DIR / f"{corpus}.cases.json").read_text(encoding="utf-8"))
        rows = db.execute(
            "SELECT d.uri, d.id, d.text, d.revision FROM documents d JOIN collections c ON c.id = d.collection_id "
            "WHERE c.name = ?",
            (corpus,),
        ).fetchall()
        documents = {uri.replace("\\", "/"): (doc, text, revision) for uri, doc, text, revision in rows}
        payload, dropped = public_sets.resolve(corpus, cases, documents)
        source = public_sets.SOURCES[name]
        description = json.dumps(
            {
                "source": name,
                "url": source.url,
                "sha256": source.sha256,
                "license": source.license,
                "size": len(payload),
                "dropped": dropped,
            }
        )
        eval_set: dict[str, Any] = client.post(
            "/v1/eval-sets", {"collection": corpus, "name": f"{corpus}-{args.size}", "description": description}
        )
        client.put(f"/v1/eval-sets/{eval_set['id']}/cases", payload)
        print(f"{corpus}-{args.size}: {len(payload)} cases, {len(dropped)} dropped (gold text not found)")


def cmd_chunk_gold(args: argparse.Namespace) -> None:
    study = yaml.safe_load(Path(args.study).read_text(encoding="utf-8"))
    db = sqlite3.connect(f"file:{Path(args.db).as_posix()}?mode=ro", uri=True)
    client = None if args.offline else Lumen(args.url)
    result = chunkgold.run(study, ROOT, db, client, Path(args.runs), args.resamples, progress=print)
    sha, dirty = git_state()
    provenance = {
        "date": datetime.now(UTC).date().isoformat(),
        "sha": sha + (" (working tree had changes)" if dirty else ""),
        "study": Path(args.study).as_posix(),
        "tiers read": "dev only; confirm and sealed not read",
        "retrieval": "hybrid, k 20, budget 2000 tokens, no rerank",
        "seed": 7,
        "resamples": args.resamples,
    }
    out = Path(args.out_dir)
    (out / f"{args.name}.json").write_text(
        json.dumps(provenance | result, indent=1) + "\n", encoding="utf-8", newline="\n"
    )
    (out / f"{args.name}.md").write_text(chunkgold.markdown(result, provenance), encoding="utf-8", newline="\n")
    for corpus, c in result["corpora"].items():
        p = c["primary"]
        print(
            f"{corpus}: n {p['n']}, tau {chunkgold.tau_text(p)}, flips {len(p['flips'])}, "
            f"significant {len(p['significant_flips'])} -> {c['verdict']}"
        )
    print(f"-> {out / args.name}.md")


def cmd_audit_citations(args: argparse.Namespace) -> None:
    if args.validate:
        validate_citation_audit(Path(args.validate), args.name, Path(args.out_dir))
        return
    if not args.citations:
        sys.exit("give a citations JSONL file, or --validate DATA")
    try:
        citations = citeaudit.read_citations(Path(args.citations).read_text(encoding="utf-8").splitlines())
    except (OSError, citeaudit.InputError) as e:
        print(f"audit-citations: {e}", file=sys.stderr)
        sys.exit(2)
    findings = citeaudit.audit(citations, citeaudit.file_reader(Path(args.root)))
    write_audit(findings, Path(args.json), Path(args.md))
    s = citeaudit.summary(findings)
    print(", ".join(f"{n} {v}" for v, n in s["verdicts"].items()) + f" of {s['citations']} citations")
    print(f"-> {args.json}, {args.md}")
    sys.exit(0 if s["ok"] else 1)


def validate_citation_audit(data: Path, name: str, out_dir: Path) -> None:
    spans = read_jsonl(data / "spans.jsonl")
    pairs = {d["id"]: d for d in read_jsonl(data / "pairs.jsonl")}
    citations, files, expected = citeaudit.validation_set(spans, pairs)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        for source, text in files.items():
            path = root / source
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8", newline="")
        jsonl = root / "citations.jsonl"
        write_jsonl(jsonl, [citeaudit.record(c) for c in citations])
        loaded = citeaudit.read_citations(jsonl.read_text(encoding="utf-8").splitlines())
        findings = citeaudit.audit(loaded, citeaudit.file_reader(root))
    body, data_summary = citeaudit.validation_report(findings, expected)
    sha, dirty = git_state()
    provenance = {
        "Date": datetime.now(UTC).date().isoformat(),
        "Commit": sha + (" (working tree had changes)" if dirty else ""),
        "Corpus manifest SHA-256": sha256(data / "manifest.json"),
        "spans.jsonl SHA-256": sha256(data / "spans.jsonl"),
        "pairs.jsonl SHA-256": sha256(data / "pairs.jsonl"),
        "Seed": str(json.loads((data / "manifest.json").read_text(encoding="utf-8"))["seed"]),
        "Tier": "not tiered; public revision corpus (M24), no eval-set case is read",
        "Labels": "constructed (T0, T1, T4); T2 and T3 counted only, human labels pending",
        "Models": "none; no learned model at any step",
    }
    head = [
        "# Citation rot audit, validation on real revisions",
        "",
        "Pre-registered in `docs/prereg/2026-11-20-citation-audit.md`.",
        "",
        *(f"- {k}: {v}" for k, v in provenance.items()),
        "",
    ]
    out_dir.mkdir(parents=True, exist_ok=True)
    target = out_dir / f"{name}.md"
    target.write_text("\n".join([*head, *body]).rstrip() + "\n", encoding="utf-8", newline="\n")
    summary = {"provenance": provenance, **data_summary}
    (out_dir / f"{name}.json").write_text(json.dumps(summary, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(target.read_text(encoding="utf-8"))
    print(f"-> {target}")


def cmd_evidence_recheck(args: argparse.Namespace) -> None:
    data, lumen = Path(args.validate), Path(args.lumen)
    spans = read_jsonl(data / "spans.jsonl")
    pairs = {d["id"]: d for d in read_jsonl(data / "pairs.jsonl")}
    citations, files, expected = citeaudit.validation_set(spans, pairs)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        for source, text in files.items():
            path = root / source
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8", newline="")
        records = root / "evidence.jsonl"
        evidence.write_records(citations, records)
        try:
            rust = evidence.check(lumen, records, root)
        except (OSError, RuntimeError) as e:
            print(f"evidence-recheck: {e}", file=sys.stderr)
            sys.exit(2)
        python = citeaudit.audit(citations, citeaudit.file_reader(root))
    body, data_summary = citeaudit.validation_report(rust, expected)
    same = evidence.parity(rust, python)
    sha, dirty = git_state()
    provenance = {
        "Date": datetime.now(UTC).date().isoformat(),
        "Commit": sha + (" (working tree had changes)" if dirty else ""),
        "spans.jsonl SHA-256": sha256(data / "spans.jsonl"),
        "pairs.jsonl SHA-256": sha256(data / "pairs.jsonl"),
        "Checker": f"`lumen evidence check` ({lumen.name}) over `lumen-evidence/0.1` records",
        "Labels": "constructed (T0, T1, T4); T2 and T3 counted only, human labels pending",
        "Models": "none; no learned model at any step",
    }
    head = [
        "# Evidence re-check on the revision corpus",
        "",
        "Each span of the corpus becomes one `lumen-evidence/0.1` record that cites the old revision. "
        "The new revision is written to a temporary root and `lumen evidence check --json` re-checks every record. "
        "Agreement is scored with the citation audit's expectations; parity compares each finding "
        "with the Python audit.",
        "",
        *(f"- {k}: {v}" for k, v in provenance.items()),
        "",
        f"Parity with the Python citation audit: {same['equal']} of {same['items']} findings equal.",
        *([f"Differ: {', '.join(same['differ'][:20])}"] if same["differ"] else []),
        "",
    ]
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    target = out_dir / f"{args.name}.md"
    target.write_text("\n".join([*head, *body]).rstrip() + "\n", encoding="utf-8", newline="\n")
    summary = {"provenance": provenance, "parity": same, **data_summary}
    (out_dir / f"{args.name}.json").write_text(json.dumps(summary, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(target.read_text(encoding="utf-8"))
    print(f"-> {target}")
    sys.exit(0 if not same["differ"] else 1)


def find_eval_set(client: Lumen, collection: str, name: str) -> dict[str, Any]:
    sets = client.get("/v1/eval-sets", collection=collection)
    found: dict[str, Any] | None = next((s for s in sets if name in (s["name"], s["id"])), None)
    if found is None:
        names = ", ".join(s["name"] for s in sets) or "none"
        sys.exit(
            f"no eval set '{name}' in collection '{collection}' (it has: {names}). "
            f"Make one with: lumen-lab testset --collection {collection} --name {name}"
        )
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


def cmd_span_gold_check(args: argparse.Namespace) -> None:
    path = Path(args.file)
    try:
        items = spangold.read_items(path)
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as e:
        print(f"span-gold: {e}", file=sys.stderr)
        sys.exit(2)
    found = spangold.problems(items, Path(args.root) if args.root else None)
    for problem in found:
        print(f"{path}:{problem.line} {problem.item}: {problem.message}")
    print(f"{len(items)} items, {len({p.line for p in found})} with problems")
    sys.exit(1 if found else 0)


def cmd_experiments(args: argparse.Namespace) -> None:
    sys.exit(experiments.run(args))


def cmd_export_eval_set(args: argparse.Namespace) -> None:
    bundle = eval_bundle(Lumen(args.url), args.collection, args.eval_set)
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(bundle, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"{len(bundle['cases'])} cases and {len(bundle['documents'])} documents -> {out}")


def read_results(path: Path) -> list[dict[str, Any]]:
    try:
        return external.parse_results(path.read_text(encoding="utf-8"))
    except external.ResultsFormatError as err:
        sys.exit(f"{path}: {err}")


def cmd_score_external(args: argparse.Namespace) -> None:
    if args.bundle:
        bundle = json.loads(Path(args.bundle).read_text(encoding="utf-8"))
    elif args.collection and args.eval_set:
        bundle = eval_bundle(Lumen(args.url), args.collection, args.eval_set)
    else:
        sys.exit("give --bundle, or --collection and --eval-set with a running server")
    docs = [external.Document(d["id"], d["uri"], d["text"]) for d in bundle["documents"]]
    result = external.score(bundle["cases"], docs, read_results(Path(args.results)), args.budget)
    name = args.name or f"{Path(args.results).stem}-on-{bundle['name']}"
    text = external.report(name, bundle["data_source"], result)
    if args.baseline:
        baseline = external.score(bundle["cases"], docs, read_results(Path(args.baseline)), args.budget)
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


def trust_options(args: argparse.Namespace) -> dict[str, Any]:
    arms = {arm: True for arm in trust.ARMS if getattr(args, arm)}
    gate = {"relevance": False} if args.no_relevance else {}
    return {**trust.OPTIONS, "provider": args.provider, "verify": not args.no_verify, **arms, **gate}


def tier_retrieval(
    client: Lumen, collection: str, pipeline: str, cases: list[dict[str, Any]], out: Path
) -> dict[str, Any]:
    built = [i for i in client.indexes(collection) if i["status"] == "ready" and i.get("pipeline") == pipeline]
    if not built:
        sys.exit(f"no ready {pipeline} index in {collection}")
    latest = max(built, key=lambda i: i["created_at"])
    arm = runner.Arm(f"{pipeline}/hybrid", latest["id"], pipeline)
    metrics, intervals, _, _ = runner.summarize(runner.run_arm(client, collection, arm, cases, out))
    return {"metrics": metrics, "intervals": intervals}


def retrieval_table(found: dict[str, dict[str, Any]]) -> str:
    lines = [
        "| Set | Answerable | Recall@2k [95%] | Context precision [95%] | MRR [95%] | nDCG@10 [95%] |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for name, result in found.items():
        cells = []
        for m in runner.METRICS:
            interval = result["intervals"][m]
            cells.append(f"{result['metrics'][m]:.3f} [{interval['low']:.3f}, {interval['high']:.3f}]")
        n = result["intervals"][runner.METRICS[0]]["n"]
        lines.append(f"| {name} | {n} | {' | '.join(cells)} |")
    return "\n".join(lines)


def cmd_trust(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=600, rpm=args.rpm)
    options = trust_options(args)
    groups: dict[str, list[dict[str, Any]]] = {}
    sets: dict[str, tuple[str, list[dict[str, Any]]]] = {}
    retrieved: dict[str, dict[str, Any]] = {}
    for spec in args.sets:
        collection, name = spec.split(":", 1)
        cases = runner.scored(client.cases(find_eval_set(client, collection, name)["id"]))
        sets[name] = (collection, cases)
        for tier in args.tiers:
            chosen = open_tier(args, name, tier, cases, f"trust {args.name}")
            out = RUNS / "trust" / args.name / f"{name}-{tier}.jsonl"
            groups[f"{name} {tier}"] = trust.probe(
                client, collection, name, chosen, out, progress(f"{name} {tier}"), options
            )
            if args.retrieval:
                ranked = out.with_name(f"{name}-{tier}.retrieval.jsonl")
                retrieved[f"{name} {tier}"] = tier_retrieval(client, collection, args.retrieval, chosen, ranked)
    if args.out_of_scope:
        questions = read_jsonl(Path(args.out_of_scope))
        rows = []
        for collection in sorted({q["collection"] for q in questions}):
            mine = [q for q in questions if q["collection"] == collection]
            out = RUNS / "trust" / args.name / f"out-of-scope-{collection}.jsonl"
            rows += trust.probe(client, collection, "out-of-scope", mine, out, progress(f"oos {collection}"), options)
        groups["out-of-scope"] = rows
    out_of_scope = record.file_hash(Path(args.out_of_scope)) if args.out_of_scope else None
    options = {**options, "out_of_scope": out_of_scope}
    save_record(client, "trust", args.name, sets, {}, split_record(args, list(sets), args.tiers), options)
    dev = [r for name, rows in groups.items() if name.endswith(f" {tiers.DEV}") for r in rows]
    table = trust.table(groups)
    if dev:
        table += f"\n\nCalibration per question class, dev tier\n\n{trust.calibration(dev)}"
    if retrieved:
        heading = f"Retrieval, hybrid, `{args.retrieval}` index, same cases"
        table += f"\n\n{heading}\n\n{retrieval_table(retrieved)}"
    report = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    report.write_text(f"# {args.name}\n\n{args.notes}\n\n{table}\n", encoding="utf-8")
    print(f"\n{table}\n\nwritten to {report}")


def dev_probe(
    args: argparse.Namespace,
    kind: str,
    probe: Callable[..., list[dict[str, Any]]],
    table_of: Callable[[dict[str, list[dict[str, Any]]]], str],
    options: Mapping[str, Any] = trust.OPTIONS,
) -> None:
    client = Lumen(args.url, timeout=600, rpm=getattr(args, "rpm", None))
    groups: dict[str, list[dict[str, Any]]] = {}
    sets: dict[str, tuple[str, list[dict[str, Any]]]] = {}
    for spec in args.sets:
        collection, name = spec.split(":", 1)
        cases = runner.scored(client.cases(find_eval_set(client, collection, name)["id"]))
        sets[name] = (collection, cases)
        chosen = open_tier(args, name, tiers.DEV, cases, f"{kind} {args.name}")
        out = RUNS / kind / args.name / f"{name}-{tiers.DEV}.jsonl"
        groups[f"{name} dev"] = probe(client, collection, name, chosen, out, progress(name))
    save_record(client, kind, args.name, sets, {}, split_record(args, list(sets), [tiers.DEV]), dict(options))
    table = table_of(groups)
    report = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    report.write_text(f"# {args.name}\n\n{args.notes}\n\n{table}\n", encoding="utf-8")
    print(f"\n{table}\n\nwritten to {report}")


def cmd_mutate(args: argparse.Namespace) -> None:
    options = {**trust.OPTIONS, "provider": args.provider}
    dev_probe(args, "mutate", functools.partial(mutate.probe, options=options), mutate.table, options)


def cmd_attack(args: argparse.Namespace) -> None:
    options = {**trust.OPTIONS, "provider": args.provider}
    dev_probe(args, "attack", functools.partial(attack.probe, options=options), attack.table, options)


def cmd_survival(args: argparse.Namespace) -> None:
    dev_probe(args, "survival", survival.probe, survival.table)


def cmd_novelty(args: argparse.Namespace) -> None:
    dev_probe(args, "novelty", functools.partial(novelty.probe, extra=args.extra), novelty.table)


def cmd_autolab(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=600)
    sets: dict[str, tuple[str, list[dict[str, Any]]]] = {}
    sections = []
    for spec in args.sets:
        collection, name = spec.split(":", 1)
        cases = runner.scored(client.cases(find_eval_set(client, collection, name)["id"]))
        sets[name] = (collection, cases)
        chosen = [c for c in open_tier(args, name, tiers.DEV, cases, f"autolab {args.name}") if c["gold_spans"]]
        by_id = {c["id"]: c for c in chosen}
        ready = sorted((i for i in client.indexes(collection) if i["status"] == "ready"), key=lambda i: i["created_at"])
        index = next((i for i in ready if i.get("pipeline") == args.index), ready[0])
        pipeline = index.get("pipeline") or "default"
        base = runner.Arm(f"{pipeline}/hybrid", index["id"], pipeline)
        arms = {base.name: base} | {
            f"{pipeline}/{p}": runner.Arm(f"{pipeline}/{p}", index["id"], pipeline, rerank=None, override=p)
            for p in args.pipelines
        }
        evaluate = autolab.evaluator(client, collection, arms, by_id, RUNS / "autolab" / args.name / name)
        points = autolab.halve(list(arms), base.name, autolab.order(list(by_id), args.seed), evaluate, args.rungs)
        sections.append(f"## {name} dev\n\n{autolab.table(points)}")
    save_record(client, "autolab", args.name, sets, {}, split_record(args, list(sets), [tiers.DEV]), {})
    table = "\n\n".join(sections)
    report = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    report.write_text(f"# {args.name}\n\n{args.notes}\n\n{table}\n", encoding="utf-8")
    print(f"\n{table}\n\nwritten to {report}")


def dev_rows(args: argparse.Namespace) -> list[dict[str, Any]]:
    return [
        r
        for spec in args.sets
        for r in read_jsonl(RUNS / "trust" / args.run / f"{spec.split(':', 1)[1]}-{tiers.DEV}.jsonl")
    ]


def cmd_slot_report(args: argparse.Namespace) -> None:
    rows = dev_rows(args)
    print(slots.table(slots.tradeoff(rows)))
    print()
    print(trust.table(trust.strata(rows)))
    print()
    print(trust.calibration(rows))


def cmd_error_correlation(args: argparse.Namespace) -> None:
    human = {r["case_id"]: bool(r["correct"]) for r in read_jsonl(Path(args.labels)) if r.get("correct") is not None}
    pairs = labels.error_correlation(dev_rows(args), human)
    print(labels.correlation_table(pairs))


def corpus(client: Lumen, collection: str) -> dict[str, str]:
    docs = client.get(f"/v1/collections/{collection}/documents")
    return {d["id"]: f"{d.get('revision', 1)}:{d['content_hash']}" for d in docs}


def cmd_risk_contract(args: argparse.Namespace) -> None:
    collections = {spec.split(":", 1)[0] for spec in args.sets}
    if len(collections) != 1:
        sys.exit("refused: a risk contract covers one collection; pass eval sets from one collection")
    collection = collections.pop()
    client = Lumen(args.url)
    run = record.load("trust", args.run)
    if run["sources"].get(collection) != record.sources(client, collection):
        sys.exit(f"refused: the {collection} corpus changed since {args.run}; rerun it before fitting a contract")
    rows = dev_rows(args)
    out_of_scope = RUNS / "trust" / args.run / f"out-of-scope-{collection}.jsonl"
    if out_of_scope.exists():
        rows += read_jsonl(out_of_scope)
    calibration_set = {
        "run": args.run,
        "sets": args.sets,
        "split": run["split"],
        "questions": len(rows),
        "unanswerable": sum(not r["answerable"] for r in rows),
    }
    terms = contract.fit(
        rows,
        run["config"]["calibration"]["threshold"],
        args.target,
        args.delta,
        args.cost_ratio,
        calibration_set,
        {"collection": collection, "documents": corpus(client, collection)},
        args.after_days,
        args.corpus_change,
    )
    out = Path(args.out)
    out.write_text(json.dumps(terms, indent=2) + "\n", encoding="utf-8")
    print(f"{terms['guarantee']}\n\nwritten to {out}")


def cmd_contract_publish(args: argparse.Namespace) -> None:
    terms = json.loads(Path(args.contract).read_text(encoding="utf-8"))
    client = Lumen(args.url)
    collection = client.get(f"/v1/collections/{terms['recalibrate']['corpus']['collection']}")
    path = f"/v1/calibration?collection={collection['id']}"
    published = client.put(path, contract.attach(client.get(path), terms))
    print(f"{collection['name']}: threshold {published['threshold']:.3f}\n{published['contract']['guarantee']}")


def run_rows(run: str, sets: list[str]) -> list[dict[str, Any]]:
    return [r for spec in sets for r in read_jsonl(RUNS / "trust" / run / f"{spec.split(':', 1)[1]}-{tiers.DEV}.jsonl")]


def drift_signals(
    client: Lumen,
    collection: str,
    reference: Sequence[Mapping[str, Any]],
    live: Sequence[Mapping[str, Any]],
    corpus_share: float | None = None,
    corpus_limit: float | None = None,
    arrival_order: bool = False,
) -> list[drift.Signal]:
    live = live if arrival_order else drift.mixed(live)
    vectors = embed_questions(client, collection, [r["question"] for r in [*reference, *live]])
    return drift.detect(
        reference, live, vectors[: len(reference)], vectors[len(reference) :], corpus_share, corpus_limit
    )


def cmd_contract_check(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=600)
    terms = json.loads(Path(args.contract).read_text(encoding="utf-8"))
    collection = terms["recalibrate"]["corpus"]["collection"]
    documents = corpus(client, collection)
    live = dev_rows(args) if args.run else None
    signals: list[drift.Signal] = []
    if live:
        calibration = terms["calibration_set"]
        reference = run_rows(calibration["run"], calibration["sets"])
        share = contract.corpus_share_changed(terms["recalibrate"]["corpus"]["documents"], documents)
        signals = drift_signals(client, collection, reference, live, share, terms["recalibrate"]["corpus_change"])
    reasons = contract.due(terms, datetime.now(UTC), documents, live, signals)
    print("\n".join(reasons) or "no recalibration due")
    if reasons:
        sys.exit(1)


def cmd_drift(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=600)
    collection = args.sets[0].split(":", 1)[0]
    reference = run_rows(args.reference, args.sets)
    groups: dict[str, list[drift.Signal]] = {}
    first, second = drift.halves(reference)
    groups["negative: two halves of the reference"] = drift_signals(client, collection, first, second)
    if args.live:
        live = run_rows(args.live, args.live_sets or args.sets)
        groups[f"{args.live} {' '.join(args.live_sets or args.sets)}"] = drift_signals(
            client, collection, reference, live
        )
    table = drift.table(groups)
    report = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    report.write_text(f"# {args.name}\n\n{args.notes}\n\n{table}\n", encoding="utf-8")
    print(f"{table}\n\nwritten to {report}")


def tier_questions(
    args: argparse.Namespace, source: Lumen, specs: list[str], generation: int, purpose: str
) -> list[str]:
    tiered = argparse.Namespace(**{**vars(args), "generation": generation})
    out = []
    for spec in specs:
        collection, name = spec.split(":", 1)
        listed = runner.scored(source.get(f"/v1/eval-sets/{find_eval_set(source, collection, name)['id']}/cases"))
        out += [c["question"] for c in open_tier(tiered, name, tiers.DEV, listed, purpose)]
    return out


def cmd_drift_replay(args: argparse.Namespace) -> None:
    source, target = Lumen(args.source_url), Lumen(args.url, timeout=600)
    purpose = f"drift-replay {args.name}"
    calibration, held = traffic.halves(tier_questions(args, source, args.sets, args.generation, purpose))
    intruders = tier_questions(args, source, args.intruders, args.intruder_generation, purpose)
    collection = args.sets[0].split(":", 1)[0]
    target_id = collection_id(target, collection)
    stream = traffic.creep(held, intruders, args.creep, args.top_share, args.seed)
    phases = {"calibration": calibration, "negative": held, "creep": [q for q, _ in stream]}
    rows: dict[str, list[dict[str, Any]]] = {}
    lags: dict[str, list[float]] = {}
    for n, (phase, questions) in enumerate(phases.items()):
        since = traffic.now_ms()
        lags[phase] = traffic.replay(target, collection, questions, args.rate, args.seed + n)
        rows[phase] = traffic.served(target, target_id, since)
        if [r["question"] for r in rows[phase]] != questions:
            sys.exit(f"{phase}: traces do not match the replayed questions in arrival order")
        print(f"{phase}: {len(questions)} questions replayed and read back", file=sys.stderr)
    for r, (_, intruder) in zip(rows["creep"], stream, strict=True):
        r["intruder"] = intruder
    groups = {
        "negative: held-out half of the same questions": drift_signals(
            target, collection, rows["calibration"], rows["negative"], arrival_order=True
        ),
        f"positive: {' '.join(args.intruders)} questions creep in": drift_signals(
            target, collection, rows["calibration"], rows["creep"], arrival_order=True
        ),
    }
    table = drift.table(groups)
    every = [r for phase in rows.values() for r in phase]
    mismatched = sum(
        abs(r["signals"]["top_score"] - r["stored_top_score"]) > 1e-4
        for r in every
        if r["stored_top_score"] is not None
    )
    out = ROOT / "benchmarks" / "drift" / f"{args.name}.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(
        json.dumps(
            {
                "rate": args.rate,
                "seed": args.seed,
                "top_share": args.top_share,
                "lag_s": {p: {"mean": float(np.mean(v)), "max": float(np.max(v))} for p, v in lags.items()},
                "top_score_mismatches": mismatched,
                "rows": rows,
            },
            ensure_ascii=False,
            indent=1,
        ),
        encoding="utf-8",
    )
    print(f"{table}\n\ntop_score recomputed from trace hits differs from the stored value in {mismatched} traces")
    print(f"written to {out}")


def cmd_drift_traces(args: argparse.Namespace) -> None:
    client = Lumen(args.url, timeout=600)
    collection = args.sets[0].split(":", 1)[0]
    live = traffic.served(client, collection_id(client, collection), args.since)
    reference = run_rows(args.reference, args.sets)
    signals = drift_signals(client, collection, reference, live, arrival_order=True)
    print(drift.table({f"{len(live)} served answers since {args.since}": signals}))
    for line in drift.reasons(signals):
        print(line)


def split_name(set_name: str, generation: int) -> str:
    return f"{set_name}-g{generation}"


def split_record(args: argparse.Namespace, names: list[str], chosen: list[str]) -> dict[str, Any]:
    out = {}
    for name in names:
        manifest = tiers.load(split_name(name, args.generation))
        out[name] = {"split": manifest.name, "tiers": {t: manifest.hashes[t] for t in chosen}}
    return out


def save_record(
    client: Lumen,
    kind: str,
    name: str,
    sets: dict[str, tuple[str, list[dict[str, Any]]]],
    seeds: dict[str, Any],
    split: dict[str, Any],
    options: dict[str, Any],
) -> None:
    saved = record.save(record.build(client, kind, name, sets, seeds, split, options))
    print(f"\nreproducibility record written to {saved}", file=sys.stderr)


def cmd_compare(args: argparse.Namespace) -> None:
    try:
        before = record.load(args.kind, args.baseline)
        afters = {name: record.load(args.kind, name) for name in args.candidates}
        for after in afters.values():
            record.guard(before, after, args.factor)
    except record.Mismatch as e:
        sys.exit(f"refused: {e}")
    lines = [f"# {', '.join(args.candidates)} vs {args.baseline}", ""]
    for name, after in afters.items():
        found = record.differences(before, after)
        lines.append(f"{name}: factor {args.factor} {'differs' if found else 'identical in both records'}.")
    lines += [
        "",
        "| Arm | File | Metric | Change [95%] | Permutation p | MDE | Verdict |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    compared: list[tuple[str, str, str, stats.Comparison]] = []
    for name in args.candidates:
        for base in sorted((RUNS / args.kind / args.baseline).glob("*.jsonl")):
            other = RUNS / args.kind / name / base.name
            if other.exists():
                pairs = record.paired_rows(read_jsonl(base), read_jsonl(other), args.metrics)
                compared += [(name, base.stem, metric, c) for metric, c in pairs if not np.isnan(c.p_value)]
    flags = stats.benjamini_hochberg([c.p_value for *_, c in compared])
    for (name, stem, metric, c), flag in zip(compared, flags, strict=True):
        d = c.delta
        verdict = stats.SweepRow(metric, c, flag).verdict
        lines.append(
            f"| {name} | {stem} | {metric} | {d.mean:+.3f} [{d.low:+.3f}, {d.high:+.3f}] | {c.p_value:.3f} | "
            f"{c.mde:.3f} | {verdict} |"
        )
    print("\n".join(lines))


def trust_rows(runs: Sequence[str]) -> list[dict[str, Any]]:
    return [r for run in runs for f in sorted((RUNS / "trust" / run).glob("*.jsonl")) for r in read_jsonl(f)]


def cmd_relevance_replay(args: argparse.Namespace) -> None:
    base = trust_rows(args.base)
    fixed = dict(spec.split("=", 1) for spec in args.shipped)
    arms: list[relevance.Arm] = []
    bodies: list[dict[str, Any]] = []
    budget = 0
    baseline_scores: dict[str, float | None] = {}
    for spec in args.scored:
        label, runs = spec.split("=", 1)
        scored = trust_rows(runs.split(","))
        threshold = float(fixed[label]) if label in fixed else None
        a, body = relevance.arm(label, base, scored, threshold, budget)
        if not arms:
            budget = body["gate"]["withdrawn_right"]
            baseline_scores = relevance.scores(scored)
        else:
            body["auroc_delta"] = relevance.auroc_delta(base, baseline_scores, relevance.scores(scored))
        arms.append(a)
        bodies.append({**body, "runs": runs.split(",")})
    sets = sorted({r["set"] for r in base})
    paired = relevance.compare(arms[0], arms[1:], sets)
    body = {
        "base": args.base,
        "baseline": arms[0].label,
        "budget": budget,
        "sets": sets,
        "arms": bodies,
        "paired": paired,
        "verdicts": relevance.verdicts(paired),
    }
    out = ROOT / "benchmarks" / "results" / args.name
    write_json(out.with_suffix(".json"), body)
    report = f"# {args.name}\n\n{args.notes}\n\n{relevance.markdown(body)}\n"
    out.with_suffix(".md").write_text(report, encoding="utf-8", newline="\n")
    print(report)


def cmd_rerank_pairs(args: argparse.Namespace) -> None:
    labels_dir = ROOT / "benchmarks" / "labels"
    pairs = relevance.parity_pairs(
        read_jsonl(labels_dir / "rust-learner-60.jsonl"),
        [q for q in read_jsonl(labels_dir / "out-of-scope-45.jsonl") if q["collection"] == "rust"],
    )
    write_jsonl(Path(args.out), pairs)
    print(f"{len(pairs)} pairs written to {args.out}")


def cmd_rerank_parity(args: argparse.Namespace) -> None:
    reference = [r["score"] for r in read_jsonl(Path(args.reference))]
    candidate = [r["score"] for r in read_jsonl(Path(args.scores))]
    result = relevance.parity(reference, candidate)
    print(json.dumps(result, indent=1))
    if not result["passed"]:
        sys.exit(1)


def open_tier(
    args: argparse.Namespace, set_name: str, tier: str, cases: list[dict[str, Any]], purpose: str
) -> list[dict[str, Any]]:
    try:
        return tiers.open_tier(
            split_name(set_name, args.generation), tier, cases, purpose, args.candidate, args.milestone
        )
    except tiers.ReadRefused as e:
        sys.exit(f"refused: {e}")


def cmd_split_freeze(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    for spec in args.sets:
        collection, name = spec.split(":", 1)
        cases = runner.scored(client.cases(find_eval_set(client, collection, name)["id"]))
        try:
            manifest = tiers.freeze(cases, split_name(name, args.generation), args.sigma, args.delta)
        except tiers.ReadRefused as e:
            sys.exit(f"refused: {e}")
        print(tiers.describe(manifest, cases))
        print(f"written to {tiers.path(manifest.name)}")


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
    client = Lumen(args.url, timeout=600)
    rows = optimize_rows(args.dump, args.sets)
    cases = {}
    for spec in args.sets:
        collection, name = spec.split(":", 1)
        cases[name] = runner.scored(client.cases(find_eval_set(client, collection, name)["id"]))
    dev_ids = {c["id"] for name, found in cases.items() for c in open_tier(args, name, tiers.DEV, found, "optimize")}
    dev = optimize.tier_rows(rows, dev_ids)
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
    args.candidate = f"{args.name}:{best.name()}"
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
        "| Tier | Set | Config | Recall@budget | nDCG@10 | MRR | Tokens | Latency ms |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    confirmed: list[str] = []
    for spec in args.sets:
        collection, name = spec.split(":", 1)
        confirm_ids = {c["id"] for c in open_tier(args, name, tiers.CONFIRM, cases[name], "optimize confirm")}
        for tier, ids in ((tiers.DEV, dev_ids), (tiers.CONFIRM, confirm_ids)):
            part = [r for r in optimize.tier_rows(rows, ids) if r["set"] == name]
            if not part:
                continue
            for label, c in (("baseline", optimize.BASELINE), ("knee", best)):
                s = optimize.score(part, c, cost)
                lines.append(
                    f"| {tier} | {name} | {label} | {s['recall']:.3f} | {s['ndcg']:.3f} | {s['mrr']:.3f} | "
                    f"{s['tokens']:.0f} | {s['latency_ms']:.0f} |"
                )
            if tier == tiers.CONFIRM:
                metrics = ("recall", "ndcg", "tokens")
                compared = [optimize.paired(part, best, optimize.BASELINE, m) for m in metrics]
                flags = stats.benjamini_hochberg([found.p_value for found in compared])
                for metric, found, flag in zip(metrics, compared, flags, strict=True):
                    verdict = stats.SweepRow(metric, found, flag).verdict
                    confirmed.append(f"- {name} {tier} {metric} delta (knee - baseline): {found} ({verdict})")
                if args.upload:
                    eval_set = find_eval_set(client, collection, name)
                    source = json.loads(eval_set.get("description") or "{}").get("source", "synthetic")
                    optimize.upload(client, eval_set, args.name, configs, part, cost, source, args.notes)
    lines += ["", *confirmed, ""]
    options = {"dump": args.dump, "keep": args.keep, "reuse": args.reuse, "knee": best.name()}
    chosen = [tiers.DEV, tiers.CONFIRM]
    split = split_record(args, list(cases), chosen)
    named = {spec.split(":", 1)[1]: spec.split(":", 1)[0] for spec in args.sets}
    sets = {name: (named[name], found) for name, found in cases.items()}
    save_record(client, "optimize", args.name, sets, {"search": args.seed}, split, options)
    report = ROOT / "benchmarks" / "results" / f"{args.name}.md"
    text = "\n".join(lines)
    report.write_text(text, encoding="utf-8")
    stored = {"searched": searched, "front": [{"config": optimize.to_dict(c), "metrics": m} for c, m in front]}
    saved.write_text(json.dumps(stored, indent=2), encoding="utf-8")
    print(f"\n{text}\nwritten to {report}")


def cmd_load(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    collection, name = args.set.split(":", 1)
    cases = client.cases(find_eval_set(client, collection, name)["id"])
    questions = [c["question"] for c in cases]
    results = []
    for rate in args.rates:
        shots = asyncio.run(load.run(args.url, collection, questions, rate, args.duration, args.seed))
        results.append(load.summary(shots, rate, args.duration))
        print(f"{rate:g} rps: {results[-1]['ok']}/{results[-1]['sent']} ok", file=sys.stderr)
    out = ROOT / "benchmarks" / "load" / f"{args.name}.json"
    load.save(results, out)
    options = {"rates": args.rates, "duration_s": args.duration, "endpoint": "/v1/query", **trust.OPTIONS}
    save_record(client, "load", args.name, {name: (collection, cases)}, {"arrivals": args.seed}, {}, options)
    print(f"\n{load.table(results)}\n\nwritten to {out}")


def collection_id(client: Lumen, name: str) -> str:
    found = next((c for c in client.get("/v1/collections") if c["name"] == name), None)
    created: dict[str, Any] = found or client.post("/v1/collections", {"name": name})
    return str(created["id"])


def cmd_temporal(args: argparse.Namespace) -> None:
    client = Lumen(args.url)
    found = temporal.releases(Path(args.changelog).read_text(encoding="utf-8"))
    work = Path(args.work)
    folder = temporal.write_corpus(found, work)
    releases_id = collection_id(client, f"{args.name}-releases")
    temporal.wait(client, client.post(f"/v1/collections/{releases_id}/ingest", {"source": str(folder)}))
    asked = temporal.ask(client, releases_id, found)
    replayed = temporal.replay(
        client, collection_id(client, f"{args.name}-latest"), found, work / "latest", progress("replay")
    )
    out = ROOT / "benchmarks" / "temporal" / f"{args.name}.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(
        json.dumps({"releases": len(found), "asked": asked, "replayed": replayed}, indent=1), encoding="utf-8"
    )
    shown = sum(r["replayed"] for r in replayed)
    print(f"\n{temporal.table(asked)}\n\nrevision replay: {shown}/{len(replayed)} as-of answers show the release then")
    print(f"written to {out}")


def cmd_htmlclean(args: argparse.Namespace) -> None:
    source, target = Lumen(args.source_url), Lumen(args.url)
    cases = []
    for spec in args.sets:
        collection, name = spec.split(":", 1)
        listed = runner.scored(source.get(f"/v1/eval-sets/{find_eval_set(source, collection, name)['id']}/cases"))
        cases += [c for c in open_tier(args, name, tiers.DEV, listed, f"htmlclean {args.name}") if c["gold_spans"]]
    texts = {d: source.get(f"/v1/documents/{d}") for d in {s["document_id"] for c in cases for s in c["gold_spans"]}}
    names = {d: htmlclean.stem(t["document"]["uri"]) for d, t in texts.items()}
    sources = sorted((names[d], htmlclean.title(t["text"], names[d]), t["text"]) for d, t in texts.items())
    fragments = {
        c["id"]: [
            (names[s["document_id"]], texts[s["document_id"]]["text"][s["start"] : s["end"]]) for s in c["gold_spans"]
        ]
        for c in cases
    }
    folders = htmlclean.write_site(sources, Path(args.work))
    groups: dict[str, list[dict[str, Any]]] = {}
    report: dict[str, Any] = {"documents": len(sources), "cases": len(cases), "corpora": {}}
    for corpus in htmlclean.CORPORA:
        collection = collection_id(target, f"{args.name}-{corpus.key}")
        temporal.wait(target, target.post(f"/v1/collections/{collection}/ingest", {"source": str(folders[corpus.key])}))
        docs = htmlclean.indexed(target, collection, corpus)
        placed = {c["id"]: htmlclean.place(fragments[c["id"]], corpus, docs) for c in cases}
        eval_set = target.post("/v1/eval-sets", {"collection": collection, "name": f"{args.name}-{corpus.key}"})
        target.put(
            f"/v1/eval-sets/{eval_set['id']}/cases",
            [
                {"question": c["question"], "gold_spans": placed[c["id"]], "kind": c["kind"]}
                for c in cases
                if placed[c["id"]]
            ],
        )
        pinned = target.post(f"/v1/eval-sets/{eval_set['id']}/reanchor", {})
        rows = []
        for i, c in enumerate(cases):
            hits = target.retrieve(collection, c["question"], k=10)["hits"] if placed[c["id"]] else []
            rows.append({"case_id": c["id"], "placed": bool(placed[c["id"]]), **htmlclean.judge(hits, placed[c["id"]])})
            progress(corpus.key)(i + 1, len(cases))
        groups[corpus.label] = rows
        report["corpora"][corpus.key] = {"placed": sum(r["placed"] for r in rows), "reanchor": pinned, "rows": rows}
    out = ROOT / "benchmarks" / "htmlclean" / f"{args.name}.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, indent=1), encoding="utf-8")
    placed_line = ", ".join(f"{k}: {v['placed']}/{len(cases)}" for k, v in report["corpora"].items())
    print(f"\n{htmlclean.table(groups)}\n\ngold spans placed: {placed_line}\nwritten to {out}")


def progress(name: str) -> Callable[[int, int], None]:
    return lambda done, total: print(f"\r{name}: {done}/{total}", end="", file=sys.stderr)


def provider_argument(p: argparse.ArgumentParser) -> None:
    p.add_argument("--provider", default="mock", help="generator from configs/providers.yaml; stops if it falls back")
    p.add_argument("--rpm", type=float, help="queries per minute, for free generator tiers")


def split_arguments(p: argparse.ArgumentParser) -> None:
    p.add_argument("--generation", type=int, default=1, help="frozen split generation per eval set")
    p.add_argument("--candidate", help="name of the candidate reading the confirmation tier")
    p.add_argument("--milestone", help="name of the milestone reading the sealed tier")


def reference_records() -> list[dict[str, Any]]:
    return reference.load(*reference.files())


def cmd_reference_fetch(args: argparse.Namespace) -> None:
    for path in reference.files():
        print(f"{path} {path.stat().st_size} bytes, sha256 {reference.digest(path.read_bytes())}")


def cmd_reference_plan(args: argparse.Namespace) -> None:
    records = reference_records()
    grouped, merges = reference.components(records)
    p = reference.plan(len(grouped), len(records))
    print(json.dumps({"plan": asdict(p), "merges": merges, "reach": reference.reach(p.planned_groups)}, indent=2))


def cmd_reference_freeze(args: argparse.Namespace) -> None:
    try:
        commit = reference.commitments(Path(args.prereg), ROOT)
        drawn = reference.beacon(commit.beacon_round)
        without = reference.unanswered(*reference.files())
        manifest = reference.freeze(reference_records(), args.secret, commit, drawn, without_responses=without)
    except (reference.DataError, reference.ReadRefused, httpx.HTTPError) as e:
        sys.exit(f"refused: {e}")
    print(json.dumps({"plan": manifest["plan"], "fit": manifest["counts"][reference.FIT]}, indent=2))
    print(f"written to {reference.manifest_path()}")


def cmd_reference_check(args: argparse.Namespace) -> None:
    bad = reference.check(reference_records())
    print("ok" if not bad else f"mismatch: {', '.join(bad)}")
    sys.exit(1 if bad else 0)


def uncommitted(path: Path) -> bool:
    status = subprocess.run(
        ["git", "status", "--porcelain", "--", path.name], cwd=path.parent, capture_output=True, text=True, check=True
    )
    return bool(status.stdout.strip())


def cmd_reference_export(args: argparse.Namespace) -> None:
    log = reference.log_path()
    if log.exists() and uncommitted(log):
        sys.exit(f"refused: {log} has uncommitted reads; commit it before the next read")
    prereg = Path(args.prereg) if args.prereg else None
    out = Path(args.out)
    try:
        done = reference.export(reference_records(), args.split, args.purpose, out, args.milestone, prereg)
    except (reference.DataError, reference.ReadRefused) as e:
        sys.exit(f"refused: {e}")
    print(f"{done['answers']} {args.split} answers to {out}, sha256 {done['output_sha256']}")


def interval(e: dict[str, Any]) -> str:
    return "n/a" if e["value"] is None else f"{e['value']:.3f} [{e['low']:.3f}, {e['high']:.3f}]"


def ratio(value: float | None) -> str:
    return "n/a" if value is None else f"{value:.3f}"


def curve_table(rows: list[dict[str, Any]]) -> list[str]:
    lines = ["| Threshold | Released | Errors | Coverage | Risk |", "| --- | --- | --- | --- | --- |"]
    for c in rows:
        cells = [c["threshold"], c["released"], c["errors"], ratio(c["coverage"]), ratio(c["risk"])]
        lines.append("| " + " | ".join(str(x) for x in cells) + " |")
    return lines


def reference_run_markdown(label: str, r: dict[str, Any]) -> list[str]:
    v, vp, mass, controls = r["verifier"], r["verdict_point"], r["score_mass"], r["controls"]
    lines = [
        f"## {label}: {v['backend']} (margin {v['uncertain_margin']})",
        "",
        f"{r['answers']} answers in {r['groups']} groups; {r['sentences']} sentences, "
        f"{r['checkable_sentences']} checkable.",
        "",
        "| Metric | Value |",
        "| --- | --- |",
        f"| Hallucinated answer share | {interval(r['hallucinated_share'])} |",
        f"| Unsupported sentence share | {interval(r['unsupported_sentence_share'])} |",
        f"| Answer AUROC | {interval(r['answer_auroc'])} |",
        f"| Sentence AUROC (checkable) | {interval(r['sentence_auroc'])} |",
        f"| Supported-verdict coverage | {interval(vp['coverage_ci'])} |",
        f"| Supported-verdict risk | {interval(vp['risk_ci'])} |",
        f"| Primary responses released / errors | {vp['primary']['released']} / {vp['primary']['errors']} |",
        f"| Primary responses risk upper 95%, one-sided Clopper-Pearson, descriptive | "
        f"{ratio(vp['primary']['risk_upper_95_one_sided'])} |",
        f"| Control: shorter answer by sentence count, AUROC | "
        f"{interval(controls['shorter_answer_auroc_by_sentences'])} |",
        f"| Control: shorter answer by characters, AUROC | {interval(controls['shorter_answer_auroc_by_chars'])} |",
        f"| Control: answer AUROC within sentence-count bins | "
        f"{interval(controls['answer_auroc_within_length_bins'])} |",
        f"| Control: answer AUROC within generating model | {interval(controls['answer_auroc_within_model'])} |",
        f"| Unchecked sentences / labelled unsupported | {r['unchecked_sentences']['count']} / "
        f"{r['unchecked_sentences']['unsupported']} |",
        f"| Hallucinated answers with spans only in unchecked sentences | {r['label_unchecked_only']} |",
    ]
    for kind in ("clean", "hallucinated"):
        m = mass[kind]
        lines.append(
            f"| {kind.capitalize()} answers below zero / no checkable | "
            f"{m['below_zero']} / {m['no_checkable']} of {m['answers']} |"
        )
    lines += [
        "",
        "Thresholds selected on fit (descriptive, not a guarantee):",
        "",
        "| Target risk | Threshold | Coverage | Risk |",
        "| --- | --- | --- | --- |",
    ]
    for level, row in r["at_risk"].items():
        t = "none meets it" if row["threshold"] is None else row["threshold"]
        lines.append(f"| {level} | {t} | {interval(row['coverage'])} | {interval(row['risk'])} |")
    lines += ["", "Answer AUROC by generating model:", "", "| Model | Answers | Hallucinated | AUROC |"]
    lines.append("| --- | --- | --- | --- |")
    for model, m in controls["by_model"].items():
        lines.append(f"| {model} | {m['answers']} | {m['hallucinated']} | {interval(m['answer_auroc'])} |")
    lines += [
        "",
        "Hypothetical threshold curve: released when any checkable sentence has support at or above the threshold, "
        "whatever its verdict. Lumen does not release answers this way today.",
        "",
        *curve_table(r["curve"]),
        "",
        "Supported-only curve: released when a sentence with verdict `supported` has support at or above the "
        "threshold.",
        "",
        *curve_table(r["supported_curve"]),
    ]
    return [*lines, ""]


def reference_markdown(result: dict[str, Any]) -> str:
    lines = [
        "# RAGTruth QA fit-split baseline",
        "",
        f"Label type: {reference.LABEL_TYPE}, exploratory. Split: fit only. Input sha256 `{result['input_sha256']}`, "
        f"commit `{result['commit']}`. Intervals are 95% cluster-bootstrap intervals over question groups "
        f"({reference.RESAMPLES} resamples, seed {reference.SEED}). Largest share of resamples dropped as "
        f"undefined, among reported intervals: {result['dropped']['share']:.3f} "
        f"(`{result['dropped']['metric']}`).",
        "",
    ]
    for label, r in result["runs"].items():
        lines += reference_run_markdown(label, r)
    return "\n".join(lines)


def dropped_shares(value: Any, path: str = "") -> list[tuple[float, str]]:
    if isinstance(value, dict):
        shown = "dropped_share" in value and value.get("value") is not None
        own = [(float(value["dropped_share"]), path)] if shown else []
        return own + [x for k, v in value.items() for x in dropped_shares(v, f"{path}/{k}")]
    if isinstance(value, list):
        return [x for i, v in enumerate(value) for x in dropped_shares(v, f"{path}/{i}")]
    return []


def cmd_reference_baseline(args: argparse.Namespace) -> None:
    path = Path(args.records)
    try:
        sha = reference.baseline_input(path)
    except reference.ReadRefused as e:
        sys.exit(f"refused: {e}")
    records = reference.read_jsonl(path)
    primaries = reference.load_manifest()["primary"][reference.FIT]
    runs = {}
    for spec in args.reports:
        label, file = spec.split("=", 1)
        runs[label] = reference.baseline(records, reference.read_jsonl(Path(file)), primaries)
    commit = reference.git(ROOT, "rev-parse", "HEAD").strip()
    share, metric = max(dropped_shares(runs), default=(0.0, "none"))
    result = {
        "split": reference.FIT,
        "input_sha256": sha,
        "commit": commit,
        "dropped": {"share": share, "metric": metric},
        "runs": runs,
    }
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    body = json.dumps(reference.jsonable(result), indent=2, allow_nan=False)
    out.with_suffix(".json").write_text(body + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(reference_markdown(result), encoding="utf-8", newline="\n")
    print(f"written to {out.with_suffix('.md')} and {out.with_suffix('.json')}")


def cmd_reference_audit(args: argparse.Namespace) -> None:
    drand = reference.beacon if args.beacon else None
    problems = reference.audit(against=args.against, heldout=not args.no_heldout, drand=drand)
    print("\n".join(problems) or "ok")
    sys.exit(1 if problems else 0)


def cmd_exact_set(args: argparse.Namespace) -> None:
    report = exactset.build([Path(x) for x in args.sources], Path(args.out))
    print(json.dumps(report, indent=1))


def cmd_swapset(args: argparse.Namespace) -> None:
    pool = Path(args.pool) if args.pool else None
    report = swapset.generate(Path(args.corpora), Path(args.out), args.seed, pool_out=pool)
    print(json.dumps(report, indent=1))


def cmd_backend_export(args: argparse.Namespace) -> None:
    names = list(backends.CANDIDATES) if args.name == "all" else [args.name]
    results: dict[str, dict[str, Any]] = {}
    for name in names:
        try:
            results[name] = backends.export(name, Path(args.root))
        except backends.ExportRefused as refused:
            results[name] = {"refused": str(refused)}
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
    print(backends.markdown(results))


def cmd_backend_parity(args: argparse.Namespace) -> None:
    report = backend_parity.run(args.name, Path(args.root))
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print({k: report[k] for k in ("name", "ordered", "max_logit_diff", "failures")})
    print({"as_pair_ordered": report["as_pair"]["ordered"], "versions": report["versions"]})
    if report["failures"]:
        raise SystemExit(1)


def cmd_swap_t1(args: argparse.Namespace) -> None:
    items = [i for i in read_jsonl(Path(args.claims)) if i["split"] == "test"]
    rows = read_jsonl(Path(args.scores))
    legacy = swapeval.verdicts(rows, f"{args.verifier} legacy")
    guarded = swapeval.verdicts(rows, args.verifier)
    systems = {"(a) legacy": legacy, "(b) typed guards": guarded}
    t1 = [swapeval.report(name, items, s, legacy) for name, s in systems.items()]
    parts = [
        f"# swap-t1\n\nTest half of `{Path(args.claims).name}`, {len(items)} items, verifier `{args.verifier}`. "
        "Label type: constructed. Rates in percent with 95% document-bootstrap intervals "
        f"({swapeval.RESAMPLES} resamples, seed {swapeval.SEED}).",
        swapeval.table(t1, items),
        "## T1 against (a)",
        swapeval.verdict_table(t1, "(a)"),
    ]
    body = "\n\n".join(parts) + "\n"
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(body, encoding="utf-8")
    print(body)


BAKEOFF = ROOT / "benchmarks" / "bakeoff-v2"


def bakeoff_records(args: argparse.Namespace) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    path = Path(args.records)
    try:
        reference.baseline_input(path)
    except reference.ReadRefused as e:
        sys.exit(f"refused: {e}")
    chosen = json.loads(Path(args.sample).read_text(encoding="utf-8"))
    ids = set(chosen["ids"])
    records = [r for r in reference.read_jsonl(path) if r["id"] in ids]
    if len(records) != len(ids):
        sys.exit(f"refused: {len(ids) - len(records)} sample ids are not in {path}")
    return records, chosen


def bakeoff_runs(specs: list[str]) -> dict[str, list[dict[str, Any]]]:
    return {label: reference.read_jsonl(Path(file)) for label, file in (s.split("=", 1) for s in specs)}


def write_json(path: Path, body: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(reference.jsonable(body), indent=2, allow_nan=False)
    path.write_text(text + "\n", encoding="utf-8", newline="\n")


def cmd_bakeoff_sample(args: argparse.Namespace) -> None:
    path = Path(args.records)
    try:
        sha = reference.baseline_input(path)
    except reference.ReadRefused as e:
        sys.exit(f"refused: {e}")
    records = reference.read_jsonl(path)
    chosen = bakeoff.sample(records)
    write_json(Path(args.out), {**chosen, "input_sha256": sha})
    ids = set(chosen["ids"])
    requests = Path(args.requests)
    requests.parent.mkdir(parents=True, exist_ok=True)
    requests.write_bytes(reference.jsonl(reference.request(r) for r in records if r["id"] in ids))
    print(f"{chosen['answers']} answers in {chosen['groups']} groups, sha256 {chosen['sha256']}")


def cmd_bakeoff_power(args: argparse.Namespace) -> None:
    records, _ = bakeoff_records(args)
    runs = bakeoff_runs(args.reports)
    label = next(iter(runs))
    body = bakeoff.power(bakeoff.table(records, runs), label, args.k)
    write_json(Path(args.out), body)
    print(json.dumps(body, indent=2))


def interval_cell(e: dict[str, Any]) -> str:
    return "n/a" if e["value"] is None else f"{e['value']:.3f} [{e['low']:.3f}, {e['high']:.3f}]"


def bakeoff_markdown(body: dict[str, Any]) -> str:
    lines = [
        "# Bake-off v2",
        "",
        f"Fit sample: {body['sample']['answers']} answers in {body['sample']['groups']} RAGTruth groups, "
        f"{body['sentences']} sentences, {body['unsupported']} RAGTruth-unsupported. "
        f"Label type: {body['label_type']}. 95% cluster-bootstrap intervals over groups "
        f"({bakeoff.RESAMPLES} resamples, seed {bakeoff.SEED}).",
        "",
        "| Backend | Sentence AUROC | AURC | Guarded AUROC | AUROC gain vs base | AURC change vs base | Missing |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for label, m in body["backends"].items():
        gain = interval_cell(m["auroc_gain"]) if "auroc_gain" in m else "base"
        change = interval_cell(m["aurc_change"]) if "aurc_change" in m else "base"
        lines.append(
            f"| {label} | {interval_cell(m['auroc'])} | {interval_cell(m['aurc'])} "
            f"| {interval_cell(m['guarded_auroc'])} | {gain} | {change} | {m['missing']} |"
        )
    lines += [
        "",
        "Cost, label type measured:",
        "",
        "| Backend | p50 ms | p95 ms | Sentences/s | Peak working set | Disk | Weights |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for label, c in body["cost"].items():
        lines.append(
            f"| {label} | {c['p50_ms']:.1f} | {c['p95_ms']:.1f} | {c['sentences_per_s']:.1f} "
            f"| {c['peak_working_set_bytes'] / 2**30:.2f} GB | {c['disk_bytes'] / 2**20:.0f} MB | {c['weights']} |"
        )
    lines += ["", "Typed-guard false fires on human-supported sentences:", ""]
    for f in body["fires"]:
        lines.append(
            f"- {f['backend']}: {f['false_fires']} of {f['human_supported']} "
            f"({100 * f['share']:.2f}% [{100 * f['low']:.2f}, {100 * f['high']:.2f}]), "
            f"{'within' if f['within_limit'] else 'over'} the 2% limit; "
            f"{f['fired_on_unsupported']} fires on RAGTruth-unsupported sentences."
        )
    d = body["default"]
    lines += ["", "## Default-backend rule", "", d["decision"], ""]
    lines += [f"- {c}" for c in d["checks"]]
    return "\n".join(lines) + "\n"


def default_rule(
    body: dict[str, Any], clusters: list[list[bakeoff.Sentence]], base: str, eligible: list[str]
) -> dict[str, Any]:
    checks = []
    passing = []
    base_cost = body["cost"][base]
    for label in eligible:
        if label not in body["backends"]:
            checks.append(f"{label}: not run")
            continue
        cost = body["cost"][label]
        ram = cost["peak_working_set_bytes"] <= 2.0 * 2**30
        speed = cost["p50_ms"] <= 4 * base_cost["p50_ms"]
        checks.append(
            f"{label}: peak {cost['peak_working_set_bytes'] / 2**30:.2f} GB ({'ok' if ram else 'over 2.0 GB'}), "
            f"p50 {cost['p50_ms']:.1f} ms against {4 * base_cost['p50_ms']:.1f} ms allowed "
            f"({'ok' if speed else 'too slow'})"
        )
        if ram and speed:
            passing.append(label)
    if not passing:
        return {"decision": f"No backend is eligible by result; {base} stays the default.", "checks": checks}
    pick = max(passing, key=lambda x: body["backends"][x]["auroc"]["value"])
    low, high = bakeoff.gain_interval(clusters, pick, base, len(eligible))
    pick_aurc = body["backends"][pick]["aurc"]["value"]
    base_aurc = body["backends"][base]["aurc"]["value"]
    checks.append(
        f"{pick}: paired AUROC gain interval at two-sided level 1 - 0.05/{len(eligible)}: [{low:.3f}, {high:.3f}]; "
        f"AURC {pick_aurc:.4f} against {base_aurc:.4f}"
    )
    if low > 0 and pick_aurc <= base_aurc:
        return {"decision": f"{pick} replaces {base} as the default.", "replace": pick, "checks": checks}
    return {"decision": f"{base} stays the default: {pick} does not clear step 4.", "checks": checks}


def cmd_bakeoff_report(args: argparse.Namespace) -> None:
    records, chosen = bakeoff_records(args)
    runs = bakeoff_runs(args.reports)
    clusters = bakeoff.table(records, runs)
    rows = [s for c in clusters for s in c]
    timings = (t.split("=", 1) for t in args.timings)
    checked = [label for label in runs if label != "lexical"]
    body: dict[str, Any] = {
        "sample": {k: chosen[k] for k in ("answers", "groups", "sha256")},
        "label_type": "human-labelled (RAGTruth annotators), fit split, registered sample",
        "sentences": len(rows),
        "unsupported": sum(s.unsupported for s in rows),
        "backends": {label: bakeoff.metrics(clusters, label, args.base) for label in runs},
        "cost": {label: json.loads(Path(f).read_text(encoding="utf-8")) for label, f in timings},
        "fires": [bakeoff.fires(clusters, label) for label in checked],
    }
    body["default"] = default_rule(body, clusters, args.base, args.eligible)
    out = Path(args.out)
    write_json(out / "report.json", body)
    fired = [{"backend": label, **row} for label in checked for row in bakeoff.fired_rows(clusters, label)]
    (out / "fired.jsonl").write_bytes(reference.jsonl(fired))
    lexical = [bakeoff.Feature("l", 1.0, bakeoff.plain("lexical"))] if "lexical" in runs else []
    scored = [args.base, *([body["default"]["replace"]] if body["default"].get("replace") else [])]
    fits = {
        label: bakeoff.combiner(clusters, [bakeoff.Feature("s", 1.0, bakeoff.plain(label)), *lexical], label)
        for label in scored
    }
    write_json(out / "combiner.json", {"label_type": "exploratory", "fits": fits})
    text = bakeoff_markdown(body)
    (out / "report.md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


def cmd_guards_set(args: argparse.Namespace) -> None:
    report = guardsets.build(Path(args.raw), Path(args.out), args.seed)
    print(json.dumps(report, indent=1))


def cmd_guards_check(args: argparse.Namespace) -> None:
    body = guardsets.check(ROOT, Path(args.lumen), Path(args.labels), Path(args.out))
    print(guardsets.markdown(body))


def cmd_exact_natural(args: argparse.Namespace) -> None:
    report = exactset.sample_natural(Path(args.fit), reference.manifest_path(), Path(args.out))
    print(json.dumps(report, indent=1))


def cmd_exact_recheck(args: argparse.Namespace) -> None:
    differences = exactmeasure.recheck_files(Path(args.requests), Path(args.reports))
    print("\n".join(differences) or "ok")
    sys.exit(1 if differences else 0)


def cmd_check_readme(args: argparse.Namespace) -> None:
    findings = readme_claims.check_files(Path(args.readme), Path(args.ledger))
    print("\n".join(findings) or "ok")
    sys.exit(1 if findings else 0)


def cmd_check_claims(args: argparse.Namespace) -> None:
    findings = claims_guard.check(ROOT)
    print("\n".join(findings) or "ok")
    sys.exit(1 if findings else 0)


def cmd_method_tables(args: argparse.Namespace) -> None:
    if args.check:
        findings = method_tables.check(Path(args.check).read_text(encoding="utf-8"), ROOT)
        print("\n".join(findings) or "ok")
        sys.exit(1 if findings else 0)
    for name, body in method_tables.render(ROOT).items():
        print(f"<!-- table:{name} -->\n{body}<!-- /table -->\n")


def cmd_exact_measure(args: argparse.Namespace) -> None:
    context = ROOT / "benchmarks" / "context"
    raw = sorted((context / "raw").glob("test-*.jsonl"))
    body, cover = exactmeasure.measure(
        ROOT, Path(args.lumen), context / "constructed-test.jsonl", raw, context / "natural.json", Path(args.fit)
    )
    out = Path(args.out)
    exactmeasure.write(out, "exact-context", body, exactmeasure.context_markdown(body))
    exactmeasure.write(out, "exact-coverage", cover, exactmeasure.coverage_markdown(cover))
    print(exactmeasure.context_markdown(body))
    print(exactmeasure.coverage_markdown(cover))


CASCADE_DIR = ROOT / "benchmarks" / "cascade"
CASCADE_RUNS = RUNS / "cascade"
REFERENCE_OUT = ROOT / "benchmarks" / "reference"


def cmd_cascade_band(args: argparse.Namespace) -> None:
    records, _ = bakeoff_records(args)
    clusters = bakeoff.table(records, bakeoff_runs(args.reports))
    band = cascade.choose_band(clusters)
    write_json(Path(args.out), band)
    print(f"band [{band['low']}, {band['high']}) fallback {band['fallback']}, written to {args.out}")


def cmd_cascade_band_swaps(args: argparse.Namespace) -> None:
    claims = read_jsonl(Path(args.claims))
    rows = cascade.swap_sentences(claims, read_jsonl(Path(args.scores)))
    band = cascade.choose_band([[s] for s in rows], cascade.SWAP_LABELS)
    write_json(Path(args.out), band)
    print(f"band [{band['low']}, {band['high']}) fallback {band['fallback']} on {len(rows)} dev claims")


def primary_of_read(path: Path, split: str) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    try:
        return reference.primary_read(path, split)
    except reference.ReadRefused as e:
        sys.exit(f"refused: {e}")


def cmd_cascade_primary(args: argparse.Namespace) -> None:
    records, requests = primary_of_read(Path(args.records), args.split)
    out = Path(args.out)
    write_jsonl(out, records)
    write_jsonl(reference.requests_path(out), requests)
    print(f"{len(records)} primary {args.split} answers to {out}")


def cmd_t9(args: argparse.Namespace) -> None:
    records, _ = primary_of_read(Path(args.records), reference.LOCK)
    prereg = Path(args.prereg).read_text(encoding="utf-8")
    threshold = float(reference.field(prereg, "threshold"))
    items = reference.answers(records, reference.read_jsonl(Path(args.reports)))
    body = t9.t9(items, threshold) | {"label_type": "human (RAGTruth annotators)", "prereg": args.prereg}
    out = Path(args.out)
    write_json(out / "t9.json", body)
    (out / "t9.md").write_text(t9.markdown(body), encoding="utf-8")
    print(f"T9 {'met' if body['met'] else 'missed'}: {body['released']} released, {body['errors']} errors")


def cmd_verdict_check(args: argparse.Namespace) -> None:
    splits = {}
    for spec in args.split:
        name, paths = spec.split("=", 1)
        requests, reports = paths.split(",", 1)
        splits[name] = (Path(requests).as_posix(), reference.read_jsonl(Path(reports)))
    path = Path(args.verdicts)
    if args.freeze:
        write_json(path, t9.freeze(splits))
        print(f"froze {', '.join(splits)} to {path}")
        return
    frozen = json.loads(path.read_text(encoding="utf-8"))
    problems = [p for name, (_, reports) in splits.items() for p in t9.differences(frozen, name, reports)]
    for p in problems:
        print(p)
    if problems:
        sys.exit(f"verdict regression: {len(problems)} differences")
    print(f"verdicts match the frozen run on {', '.join(splits)}")


def cascade_markdown(body: dict[str, Any]) -> str:
    t5 = body["t5"]
    lines = [
        "# Cascade on the calibration split",
        "",
        f"{body['sentences']} checkable sentences ({body['unsupported']} unsupported) in {body['clusters']} clusters. "
        f"Labels: {body['label_type']}. Band [{body['band']['low']}, {body['band']['high']}), chosen on the fit split.",
        "",
        "| Backend | AUROC [95% CI] | p50 ms | p95 ms | Peak working set | Load ms |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for label, e in body["auroc"].items():
        t = body["timing"][label]
        load = t.get("escalation_load_ms")
        lines.append(
            f"| {label} | {interval(e)} | {t['p50_ms']:.1f} | {t['p95_ms']:.1f} "
            f"| {t['peak_working_set_bytes'] / 2**30:.2f} GB | {'n/a' if load is None else f'{load:.0f}'} |"
        )
    lines += [
        "",
        f"Cascade minus large AUROC: {interval(body['cascade_minus_large'])}. "
        f"Escalated {body['escalated']} sentences ({body['escalated_share']:.3f}).",
        "",
        f"T5 latency: cascade p50 is {t5['latency_ratio']:.2f}x the xsmall p50, limit 3x: "
        f"{'met' if t5['latency_met'] else 'missed'}.",
        f"T5 accuracy: cascade AUROC against floor {t5['accuracy_floor']:.3f}: "
        f"{'met' if t5['accuracy_met'] else 'missed'}.",
        f"T5: {'met' if t5['met'] else 'missed'}.",
    ]
    for name, tables in body["ltt"].items():
        lines += [
            "",
            f"## LTT, {name}",
            "",
            "| Preset | m_u | Target | Chosen | Released at chosen |",
            "| --- | --- | --- | --- | --- |",
        ]
        for t in tables:
            steps = {s["threshold"]: s for s in t["steps"]}
            chosen = t["chosen"]
            shown = ("none", "n/a") if chosen is None else (chosen, steps[chosen]["released"])
            lines.append(f"| {t['preset']} | {t['m_u']} | {t['target']:.4f} | {shown[0]} | {shown[1]} |")
    return "\n".join(lines) + "\n"


def cmd_cascade_report(args: argparse.Namespace) -> None:
    records = reference.read_jsonl(Path(args.records))
    runs = bakeoff_runs(args.reports)
    timings = {
        label: json.loads(Path(f).read_text(encoding="utf-8-sig"))
        for label, f in (s.split("=", 1) for s in args.timings)
    }
    clusters = bakeoff.table(records, runs)
    body = cascade.report(clusters, runs, timings)
    body["band"] = json.loads(Path(args.band).read_text(encoding="utf-8"))
    body["band"] = {k: body["band"][k] for k in ("low", "high", "fallback")}
    body["ltt"] = {}
    for name, label in (
        ("cascade path (bound for Phase 8)", cascade.CASCADE),
        ("xsmall only (descriptive)", cascade.SMALL),
    ):
        answers = cascade.ltt_answers(reference.answers(records, runs[label]))
        path = CASCADE_RUNS / f"{label}.ltt.jsonl"
        write_jsonl(path, answers)
        body["ltt"][name] = cascade.ltt_tables(args.lumen, path)
    out = Path(args.out)
    write_json(out / "report.json", body)
    (out / "report.md").write_text(cascade_markdown(body), encoding="utf-8", newline="\n")
    print(cascade_markdown(body))


def build_parser() -> argparse.ArgumentParser:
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
    p.add_argument("--seed", type=int, default=13)
    p.add_argument("--avoid", nargs="*", default=[], help="JSONL files of questions a new one must not repeat")
    p.add_argument("--provider")
    p.add_argument("--rpm", type=float, default=20.0)
    p.add_argument("--foreign", help="collection whose passages become unanswerable questions (template mode)")
    p.add_argument("--public", nargs="*", default=["rust"], help="collections allowed to reach hosted providers")
    p.set_defaults(func=cmd_testset)

    p = sub.add_parser(
        "audit-unanswerable", help="check questions labelled unanswerable against the whole corpus with an LLM"
    )
    p.add_argument("--collection", required=True)
    p.add_argument("--eval-set", required=True)
    p.add_argument("--provider", required=True)
    p.add_argument("--splits", nargs="+", default=["test"])
    p.add_argument("--rpm", type=float, default=20.0)
    p.add_argument("--out", default="../benchmarks/labels/unanswerable-audit.jsonl")
    p.add_argument(
        "--public", nargs="*", default=["rust", "rmcp"], help="collections allowed to reach hosted providers"
    )
    p.set_defaults(func=cmd_audit_unanswerable)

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
    p.add_argument(
        "--risk",
        choices=["marginal", "selective"],
        default="marginal",
        help="count wrong answers over all questions, or over answered ones",
    )
    p.set_defaults(func=cmd_calibrate)

    p = sub.add_parser("margin", help="fit the verifier's uncertain margin on scored, labelled claims")
    p.add_argument("--scores", required=True, help="JSONL written by lumen lab verify-bench --out")
    p.add_argument("--claims", default=str(ROOT / "benchmarks" / "labels" / "claims-human.jsonl"))
    p.set_defaults(func=cmd_margin)

    p = sub.add_parser("aggrefact", help="summarise LLM-AggreFact shards into the result files and charts")
    p.add_argument("--shards", required=True, help="directory of shard JSON files")
    p.add_argument("--out", required=True, help="path prefix; .json and .md are added")
    p.add_argument("--charts", help="directory for the SVG charts")
    p.set_defaults(func=cmd_aggrefact)

    p = sub.add_parser("verify-input", help="write the verifier baseline input from labelled claims")
    p.add_argument("--claims", default=str(ROOT / "benchmarks" / "labels" / "claims-human.jsonl"))
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "verify-baseline"))
    p.set_defaults(func=cmd_verify_input)

    p = sub.add_parser("calibrate-answers", help="calibrate abstention on LLM-judged stage 2 answers")
    p.add_argument("--collection", required=True)
    p.add_argument("--eval-set", required=True)
    p.add_argument("--name", required=True, help="stage 2 run name")
    p.add_argument("--target-risk", type=float, default=0.05)
    p.add_argument("--default", action="store_true", help="also make it the fallback for uncalibrated collections")
    p.add_argument(
        "--risk",
        choices=["marginal", "selective"],
        default="marginal",
        help="count wrong answers over all questions, or over answered ones",
    )
    p.set_defaults(func=cmd_calibrate_answers)

    p = sub.add_parser("reader-fit", help="does the reader margin improve answer confidence on held-out halves")
    p.add_argument("--name", required=True)
    p.add_argument("--runs", nargs="+", required=True, help="trust run names with the reader on")
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_reader_fit)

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

    p = sub.add_parser("label-pick", help="choose dev questions to hand-label by disagreement and diversity")
    p.add_argument("--run", required=True, help="trust run whose dev rows hold the predictor votes")
    p.add_argument("--set", required=True, help="collection:eval-set")
    p.add_argument("--n", type=int, default=180)
    p.add_argument("--random-share", type=float, default=0.5, help="uniform random share, used for PPI")
    p.add_argument("--seed", type=int, default=7)
    p.add_argument("--no-embed", action="store_true", help="cluster by document instead of question embeddings")
    p.add_argument("--out")
    p.set_defaults(func=cmd_label_pick)

    p = sub.add_parser("label-answers", help="label picked answers by hand in the terminal (resumable)")
    p.add_argument("--sheet", required=True)
    p.add_argument("--labeller", required=True)
    p.add_argument("--double-only", action="store_true", help="only the questions flagged for a second label")
    p.add_argument("--out")
    p.set_defaults(func=cmd_label_answers)

    p = sub.add_parser("label-report", help="Cohen's kappa between labellers and the judge's PPI correct rate")
    p.add_argument("--labels", required=True)
    p.add_argument("--second", help="labels from a second labeller on the double-labelled questions")
    p.add_argument("--run", required=True)
    p.add_argument("--set", required=True, help="collection:eval-set")
    p.set_defaults(func=cmd_label_report)

    p = sub.add_parser("bakeoff", help="score verifiers against labelled claims: kappa with intervals and latency")
    p.add_argument("--claims", default=str(ROOT / "benchmarks" / "labels" / "claims-construction.jsonl"))
    p.add_argument("--scores", help="existing verify-bench output; otherwise the lumen binary is run")
    p.add_argument("--verifiers", default="lexical,nli-deberta-v3-xsmall,nli-deberta-v3-small")
    p.add_argument("--lumen", default=str(ROOT / "target" / "release" / "lumen"))
    p.add_argument("--name")
    p.add_argument("--binary", action="store_true", help="per-construction accuracy as supported vs not")
    p.add_argument("--reference", help="verifier whose decisions the others are compared with, e.g. an fp32 model")
    p.set_defaults(func=cmd_bakeoff)

    p = sub.add_parser("judge-claims", help="label claims with the hosted judge prompt and report kappa (resumable)")
    p.add_argument("--claims", default=str(ROOT / "benchmarks" / "labels" / "claims-human.jsonl"))
    p.add_argument("--provider", default="groq-oss", help="hosted judge from configs/providers.yaml")
    p.add_argument("--rpm", type=float, default=20.0)
    p.set_defaults(func=cmd_judge_claims)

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
    p.add_argument("--rejudge", action="store_true", help="judge every answer again, for example after a judge change")
    p.add_argument("--public", nargs="*", default=["rust", "rmcp"])
    p.add_argument("--tier", choices=tiers.TIERS, help="only this tier of the frozen split; the read is logged")
    split_arguments(p)
    p.set_defaults(func=cmd_stage2)

    p = sub.add_parser(
        "stage2-report",
        help="coverage, correct and wrong shares of stage-2 runs with intervals, paired with a baseline",
    )
    p.add_argument("--collection", required=True)
    p.add_argument("--eval-set", required=True)
    p.add_argument("--runs", nargs="+", required=True, help="stage-2 run names to report")
    p.add_argument("--baseline", required=True, help="stage-2 run name to pair against")
    p.add_argument("--splits", nargs="+", default=["test"])
    p.add_argument("--audit", help="JSONL of questions labelled unanswerable that the corpus answers, with a quote")
    p.add_argument("--judge-audit", help="JSONL of reviewed verdicts that replace the judge's, by run and case")
    p.set_defaults(func=cmd_stage2_report)

    p = sub.add_parser(
        "audit-sheets", help="blind reviewer sheets, label templates and a separate key for shown answers"
    )
    p.add_argument("--url", default="http://127.0.0.1:7700")
    p.add_argument("--run", dest="runs", action="append", required=True, help="collection:eval_set:run:version")
    p.add_argument("--split", action="append", required=True, help="eval_set:frozen split name")
    p.add_argument("--db", default=str(ROOT / ".lumen" / "lumen.db"))
    p.add_argument("--judge-audit", default=str(ROOT / "benchmarks" / "labels" / "judge-audit.jsonl"))
    p.add_argument("--judge", required=True, help="judge model, written to the manifest")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_audit_sheets)

    p = sub.add_parser("audit-analyse", help="reviewer agreement, adjudication file and the pre-registered analysis")
    p.add_argument("--dir", required=True)
    p.add_argument("--name", required=True)
    p.add_argument("--adjudication")
    p.set_defaults(func=cmd_audit_analyse)

    p = sub.add_parser("span-sheets", help="blind reviewer sheets for validating generated questions and gold spans")
    p.add_argument("--db", default=str(ROOT / ".lumen" / "lumen.db"))
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "audit" / "2026-11-20-span-validation"))
    p.set_defaults(func=cmd_span_sheets)

    p = sub.add_parser("span-analyse", help="reviewer agreement, adjudication file and the span-validation analysis")
    p.add_argument("--dir", required=True)
    p.add_argument("--name", required=True)
    p.add_argument("--adjudication")
    p.add_argument("--one-labeller", action="store_true", help="both label files are one person's two passes")
    p.set_defaults(func=cmd_span_analyse)

    p = sub.add_parser("near-duplicates", help="paraphrased questions and near-copied passages across groups")
    p.add_argument("--exports", nargs="+", required=True, help="files written by reference-export; each must be logged")
    p.add_argument("--judge", default="groq")
    p.add_argument("--rpm", type=float, default=10.0)
    p.add_argument("--name", default="ragtruth-near-duplicates")
    p.set_defaults(func=cmd_near_duplicates)

    p = sub.add_parser("regrade-shown", help="grade saved stage-2 answers again on the text a reader saw")
    p.add_argument("--db", default=str(ROOT / ".lumen" / "lumen.db"))
    p.add_argument("--runs", nargs="+", default=list(selective.DESIGN), help="saved stage-2 runs, named <corpus>-...")
    p.add_argument("--judge", default="groq")
    p.add_argument("--rpm", type=float, default=10.0)
    p.add_argument("--tiers", nargs="+", default=[tiers.DEV], choices=tiers.TIERS, help="each read is logged")
    p.add_argument("--candidate", help="needed to open the confirmation tier")
    p.add_argument("--milestone", help="needed to open the sealed tier")
    p.add_argument("--name", default="answer-quality-shown-regrade")
    p.set_defaults(func=cmd_regrade_shown)

    judge_audit = str(ROOT / "benchmarks" / "labels" / "judge-audit.jsonl")
    blind = ROOT / "benchmarks" / "audit" / "2026-11-20-blind-answer-audit"
    p = sub.add_parser(
        "risk-coverage", help="coverage at fixed risk and the risk-coverage curve from saved stage-2 runs"
    )
    p.add_argument("--db", default=str(ROOT / ".lumen" / "lumen.db"))
    p.add_argument("--judge-audit", default=judge_audit)
    p.add_argument("--audit-dir", default=str(blind))
    p.add_argument("--adjudication", help="adjudicated blind answer audit; adds the human-labelled section")
    p.add_argument("--runs", nargs="+", default=list(selective.DESIGN), help="saved stage-2 runs, named <corpus>-...")
    p.add_argument("--name", default="answer-quality-risk-coverage")
    p.set_defaults(func=cmd_risk_coverage)

    p = sub.add_parser("error-gates", help="the pre-registered answer gates on saved stage-2 runs, dev tier")
    p.add_argument("--db", default=str(ROOT / ".lumen" / "lumen.db"))
    p.add_argument("--judge-audit", default=judge_audit)
    p.add_argument("--name", default="answer-quality-error-gates")
    p.set_defaults(func=cmd_error_gates)

    p = sub.add_parser(
        "claim-sheets", help="blind sheets of answer sentences and cited passages for the verifier audit"
    )
    p.add_argument("--db", default=str(ROOT / ".lumen" / "lumen.db"))
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "audit" / "2026-11-20-blind-claim-audit"))
    p.set_defaults(func=cmd_claim_sheets)

    p = sub.add_parser("claim-labels", help="agreement, adjudication and verifier analysis for the blind claim audit")
    p.add_argument("--dir", default=str(ROOT / "benchmarks" / "audit" / "2026-11-20-blind-claim-audit"))
    p.add_argument("--name", default="claims-answers-human")
    p.add_argument("--adjudication")
    p.set_defaults(func=cmd_claim_labels)

    p = sub.add_parser("revisions", help="revision pairs and sampled citation spans from pinned public history")
    p.add_argument("--out", default=str(ROOT / "data" / "revisions"))
    p.add_argument("--history", default=str(revisions.HISTORY))
    p.set_defaults(func=cmd_revisions)

    p = sub.add_parser("revision-sheet", help="blind sheet for the human re-anchoring labels")
    p.add_argument("--data", default=str(ROOT / "data" / "revisions"))
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_revision_sheet)

    p = sub.add_parser("revision-bench", help="baselines and the pre-registered re-anchoring analysis")
    p.add_argument("--data", default=str(ROOT / "data" / "revisions"))
    p.add_argument("--labels", help="sheet folder with filled labels.csv; omit for constructed strata only")
    p.add_argument("--name", required=True)
    p.set_defaults(func=cmd_revision_bench)

    p = sub.add_parser("public-sets", help="fetch the pinned public span datasets and write their corpora")
    p.add_argument("names", nargs="*", choices=[[], *public_sets.BUILDERS], default=[])
    p.add_argument("--size", type=int, default=200)
    p.set_defaults(func=cmd_public_sets)

    p = sub.add_parser("public-import", help="create the public span eval sets against their ingested collections")
    p.add_argument("names", nargs="*", choices=[[], *public_sets.BUILDERS], default=[])
    p.add_argument("--size", type=int, default=200)
    p.add_argument("--url", default="http://127.0.0.1:7700")
    p.add_argument("--db", default=str(ROOT / ".lumen" / "lumen.db"))
    p.set_defaults(func=cmd_public_import)

    p = sub.add_parser("chunk-gold", help="does chunk-ID gold rank configurations like span gold does")
    p.add_argument("--study", default=str(ROOT / "benchmarks" / "chunk-gold.yaml"))
    p.add_argument("--url", default="http://127.0.0.1:7700")
    p.add_argument("--db", default=str(ROOT / ".lumen" / "lumen.db"))
    p.add_argument("--runs", default=str(RUNS / "chunk-gold"))
    p.add_argument("--offline", action="store_true", help="score saved retrievals only, send no request")
    p.add_argument("--resamples", type=int, default=10_000)
    p.add_argument("--name", default="chunk-gold")
    p.add_argument("--out-dir", default=str(ROOT / "benchmarks" / "results"))
    p.set_defaults(func=cmd_chunk_gold)

    p = sub.add_parser("audit-citations", help="check W3C Web Annotation citations against their source files")
    p.add_argument("citations", nargs="?", help="JSONL, one annotation per line")
    p.add_argument("--root", default=".", help="folder that relative target.source paths are resolved against")
    p.add_argument("--json", default="citation-audit.json")
    p.add_argument("--md", default="citation-audit.md")
    p.add_argument("--validate", metavar="DATA", help="validate on a revision corpus (data/revisions) instead")
    p.add_argument("--name", default="m25-citation-audit")
    p.add_argument("--out-dir", default=str(ROOT / "benchmarks" / "results"))
    p.set_defaults(func=cmd_audit_citations)

    p = sub.add_parser(
        "evidence-recheck", help="re-check evidence records on a revision corpus with lumen evidence check"
    )
    p.add_argument("--validate", metavar="DATA", required=True, help="revision corpus folder (data/revisions)")
    p.add_argument("--lumen", default=str(ROOT / "target" / "debug" / ("lumen.exe" if os.name == "nt" else "lumen")))
    p.add_argument("--name", default="m40-evidence-recheck")
    p.add_argument("--out-dir", default=str(ROOT / "benchmarks" / "results"))
    p.set_defaults(func=cmd_evidence_recheck)

    p = sub.add_parser("span-gold", help="span-gold annotation files (lumen-span-gold/0.1)")
    gold = p.add_subparsers(required=True)
    p = gold.add_parser("check", help="validate items against the schema and, with --root, their offsets")
    p.add_argument("file")
    p.add_argument("--root", help="folder the span sources are relative to")
    p.set_defaults(func=cmd_span_gold_check)

    p = sub.add_parser("experiments", help="the append-only experiment log")
    for command in experiments.add_commands(p):
        command.set_defaults(func=cmd_experiments)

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

    p = sub.add_parser("trust", help="answer every case of the chosen tiers through /v1/query with the mock generator")
    p.add_argument("--name", required=True)
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    p.add_argument("--out-of-scope", help="JSONL of out-of-scope questions with collection and question")
    p.add_argument("--tiers", nargs="+", default=[tiers.DEV], choices=tiers.TIERS)
    split_arguments(p)
    p.add_argument("--no-verify", action="store_true", help="skip sentence verification; measures the bare pipeline")
    p.add_argument("--retrieval", help="also score hybrid retrieval of this index pipeline on the same cases")
    p.add_argument("--slots", action="store_true", help="abstain when a typed slot of the question is not answered")
    p.add_argument("--reader", action="store_true", help="run the extractive reader; its null margin joins the signals")
    p.add_argument(
        "--complete", action="store_true", help="re-retrieve per missing slot and name gaps in partial answers"
    )
    p.add_argument("--staged", action="store_true", help="check value and negation contradictions before NLI")
    p.add_argument("--symbols", action="store_true", help="expand declaration-only code lines to their symbol bodies")
    p.add_argument("--no-relevance", action="store_true", help="turn off the question-claim relevance gate")
    p.add_argument(
        "--partial", action="store_true", help="drop unsupported sentences instead of withdrawing the whole answer"
    )
    provider_argument(p)
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_trust)

    p = sub.add_parser("mutate", help="evidence mutation testing with sham controls on the dev tier")
    p.add_argument("--name", required=True)
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    split_arguments(p)
    provider_argument(p)
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_mutate)

    p = sub.add_parser(
        "attack", help="poisoned-passage attack suite: attack success beside clean accuracy, with and without scrub"
    )
    p.add_argument("--name", required=True)
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    split_arguments(p)
    provider_argument(p)
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_attack)

    p = sub.add_parser("survival", help="citation survival of dev gold spans under synthetic edits, per remap method")
    p.add_argument("--name", required=True)
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    split_arguments(p)
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_survival)

    p = sub.add_parser("novelty", help="gold characters each retrieval channel finds and no other channel does")
    p.add_argument("--name", required=True)
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    split_arguments(p)
    p.add_argument("--notes", default="")
    p.add_argument("--extra", nargs="*", default=[], choices=sorted(encoders.BUILDERS), help="local encoder channels")
    p.set_defaults(func=cmd_novelty)

    p = sub.add_parser("autolab", help="successive halving of query-time pipelines with a Pareto front and BH winners")
    p.add_argument("--name", required=True)
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    p.add_argument("--index", default="default", help="pipeline of the index every arm queries")
    p.add_argument("--pipelines", nargs="+", default=list(autolab.CANDIDATES))
    p.add_argument(
        "--rungs", nargs="*", type=int, default=list(autolab.RUNGS), help="question counts; none runs all arms on all"
    )
    p.add_argument("--seed", type=int, default=7)
    split_arguments(p)
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_autolab)

    p = sub.add_parser(
        "slot-report", help="typed-slot and crude type-check trade-off, and outcomes and calibration per question class"
    )
    p.add_argument("--run", required=True, help="trust run with verification on")
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    p.set_defaults(func=cmd_slot_report)

    p = sub.add_parser("risk-contract", help="certify a wrong-answer bound on dev rows and write it as a contract")
    p.add_argument("--run", required=True, help="trust run with verification on, dev tier")
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs from one collection")
    p.add_argument("--cost-ratio", type=float, required=True, help="cost of a wrong answer over an unanswered one")
    p.add_argument("--target", type=float, default=0.1, help="largest acceptable share of wrong answers")
    p.add_argument("--delta", type=float, default=0.05, help="chance the bound fails")
    p.add_argument("--after-days", type=int, default=30, help="recalibrate after this many days")
    p.add_argument("--corpus-change", type=float, default=0.1, help="recalibrate when this share of documents changed")
    p.add_argument("--out", required=True, help="contract JSON file")
    p.set_defaults(func=cmd_risk_contract)

    p = sub.add_parser("contract-publish", help="attach a risk contract to its collection's live calibration")
    p.add_argument("--contract", required=True, help="contract JSON from risk-contract")
    p.set_defaults(func=cmd_contract_publish)

    p = sub.add_parser("contract-check", help="list the recalibration triggers a risk contract has hit")
    p.add_argument("--contract", required=True, help="contract JSON from risk-contract")
    p.add_argument("--run", help="later trust run whose dev rows test the bound")
    p.add_argument("--sets", nargs="+", default=[], help="collection:eval-set pairs of that run")
    p.set_defaults(func=cmd_contract_check)

    p = sub.add_parser("drift", help="drift by kind between a reference run and a live run, with a split-half control")
    p.add_argument("--name", required=True)
    p.add_argument("--reference", required=True, help="trust run the calibration was fit on")
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs of the reference run")
    p.add_argument("--live", help="later trust run to compare")
    p.add_argument("--live-sets", nargs="+", help="collection:eval-set pairs of the live run, default --sets")
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_drift)

    p = sub.add_parser(
        "drift-replay", help="replay dev questions through a server in Poisson order, chart drift from its traces"
    )
    p.add_argument("--name", required=True)
    p.add_argument("--source-url", default="http://127.0.0.1:7700", help="server holding the eval sets")
    p.add_argument("--intruders", nargs="+", required=True, help="collection:eval-set pairs whose questions creep in")
    p.add_argument("--intruder-generation", type=int, default=1)
    p.add_argument("--creep", type=int, default=120, help="questions in the creeping stream")
    p.add_argument("--top-share", type=float, default=0.8, help="intruder share reached at the end of the stream")
    p.add_argument("--rate", type=float, default=1.0, help="mean arrivals per second")
    p.add_argument("--seed", type=int, default=7)
    p.add_argument("sets", nargs="+", help="collection:eval-set pairs of the served collection")
    split_arguments(p)
    p.set_defaults(func=cmd_drift_replay)

    p = sub.add_parser("drift-traces", help="drift of served answers read from traces against a reference trust run")
    p.add_argument("--reference", required=True, help="trust run the calibration was fit on")
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs of the reference run")
    p.add_argument("--since", type=int, default=0, help="epoch milliseconds of the first served answer to read")
    p.set_defaults(func=cmd_drift_traces)

    p = sub.add_parser("error-correlation", help="2x2 error tables and phi between predictor votes against hand labels")
    p.add_argument("--run", required=True, help="trust run whose dev rows hold the predictor votes")
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    p.add_argument("--labels", required=True, help="hand labels from label-answers")
    p.set_defaults(func=cmd_error_correlation)

    p = sub.add_parser(
        "split-freeze", help="freeze dev, confirmation and sealed tiers per eval set, grouped by document"
    )
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    p.add_argument("--generation", type=int, default=1)
    p.add_argument("--sigma", type=float, default=0.3, help="standard deviation of the per-question difference")
    p.add_argument("--delta", type=float, default=0.05, help="smallest effect worth detecting")
    p.set_defaults(func=cmd_split_freeze)

    p = sub.add_parser("optimize-dump", help="record wide candidate lists with all scores for offline replay")
    p.add_argument("--name", required=True)
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    p.add_argument("--pipeline", default="m7-wide-rerank")
    p.set_defaults(func=cmd_optimize_dump)

    p = sub.add_parser(
        "optimize", help="evolutionary Pareto search over pipeline configs on dev; confirm the knee once"
    )
    p.add_argument("--name", required=True)
    p.add_argument("--dump", required=True, help="name of an optimize-dump run")
    p.add_argument("--sets", nargs="+", required=True, help="collection:eval-set pairs")
    p.add_argument("--seed", type=int, default=7)
    p.add_argument("--keep", type=int, default=14, help="front points uploaded per eval set")
    p.add_argument("--upload", action="store_true", help="upload the front as an experiment per eval set")
    p.add_argument("--reuse", action="store_true", help="read the saved front instead of searching again")
    split_arguments(p)
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_optimize)

    p = sub.add_parser("load", help="open-loop load test of /v1/query: Poisson arrivals at fixed offered rates")
    p.add_argument("--name", required=True)
    p.add_argument("--set", required=True, help="collection:eval-set whose questions are replayed")
    p.add_argument("--rates", nargs="+", type=float, default=[1.0, 2.0, 4.0])
    p.add_argument("--duration", type=float, default=60.0, help="seconds per offered rate")
    p.add_argument("--seed", type=int, default=7)
    p.set_defaults(func=cmd_load)

    p = sub.add_parser("temporal", help="dated release corpus: as-of recall, stale rate and revision replay")
    p.add_argument("--name", required=True)
    p.add_argument("--changelog", required=True, help="a CHANGELOG.md with '## [x.y.z](link) - yyyy-mm-dd' headings")
    p.add_argument("--work", required=True, help="folder for the generated release files and the replayed page")
    p.set_defaults(func=cmd_temporal)

    p = sub.add_parser("htmlclean", help="recall on the same chapters as markdown, cleaned HTML and raw markup")
    p.add_argument("--name", required=True)
    p.add_argument("--source-url", default="http://127.0.0.1:7700", help="server holding the markdown eval sets")
    p.add_argument("--work", required=True, help="folder for the generated markdown, HTML and raw files")
    p.add_argument("sets", nargs="+", help="collection:eval-set pairs on the source server; dev tier only")
    split_arguments(p)
    p.set_defaults(func=cmd_htmlclean)

    p = sub.add_parser("compare", help="paired comparison of two runs that differ only in the factor under test")
    p.add_argument("baseline")
    p.add_argument("candidates", nargs="+", help="one or more arms; BH runs across all of them")
    p.add_argument("--kind", default="trust", choices=["trust", "optimize", "stage1"])
    p.add_argument("--factor", required=True, choices=record.FACTORS)
    p.add_argument("--metrics", nargs="+", default=["correct", "cites_gold", "timings.engine_ms"])
    p.set_defaults(func=cmd_compare)

    p = sub.add_parser("relevance-replay", help="replay the relevance gate offline for several cross-encoders")
    p.add_argument("--name", required=True)
    p.add_argument("--base", nargs="+", required=True, help="trust runs with the gate off (--no-relevance)")
    p.add_argument(
        "--scored",
        nargs="+",
        required=True,
        metavar="LABEL=RUN[,RUN]",
        help="trust runs that log the best relevance; the first is the baseline",
    )
    p.add_argument(
        "--shipped", nargs="*", default=[], metavar="LABEL=THRESHOLD", help="use this threshold instead of fitting one"
    )
    p.add_argument("--notes", default="")
    p.set_defaults(func=cmd_relevance_replay)

    p = sub.add_parser("rerank-pairs", help="write question-passage pairs from the learner and out-of-scope labels")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_rerank_pairs)

    p = sub.add_parser("rerank-parity", help="compare cross-encoder scores with reference scores for the same pairs")
    p.add_argument("--reference", required=True, help="JSONL with one {score} per pair from the upstream model")
    p.add_argument("--scores", required=True, help="JSONL from lumen lab rerank")
    p.set_defaults(func=cmd_rerank_parity)

    p = sub.add_parser("reference-fetch", help="download the pinned RAGTruth files and check their hashes")
    p.set_defaults(func=cmd_reference_fetch)

    p = sub.add_parser("reference-plan", help="size the RAGTruth QA splits by the floor rule, before any freeze")
    p.set_defaults(func=cmd_reference_plan)

    p = sub.add_parser("reference-freeze", help="freeze the grouped fit/calibration/lock split once")
    p.add_argument("--secret", required=True, help="the secret whose sha256 the committed preregistration records")
    p.add_argument("--prereg", required=True)
    p.set_defaults(func=cmd_reference_freeze)

    p = sub.add_parser("reference-check", help="check the data against the frozen fingerprints; exit 1 on a mismatch")
    p.set_defaults(func=cmd_reference_check)

    p = sub.add_parser("reference-export", help="read one split, logged, as records and lumen-verify requests")
    p.add_argument("--split", required=True, choices=reference.SPLITS)
    p.add_argument("--purpose", required=True)
    p.add_argument("--milestone")
    p.add_argument("--prereg", help="committed preregistration; required for calibration and lock")
    p.add_argument("--out", required=True, help="records file; requests go next to it as <stem>.requests.jsonl")
    p.set_defaults(func=cmd_reference_export)

    p = sub.add_parser("reference-baseline", help="fit-split AUROC and risk-coverage from lumen verify reports")
    p.add_argument("--records", required=True, help="the fit records file a completed read wrote")
    p.add_argument("--reports", nargs="+", required=True, help="label=reports.jsonl pairs")
    p.add_argument("--out", required=True, help="output stem; writes .md and .json")
    p.set_defaults(func=cmd_reference_baseline)

    p = sub.add_parser("reference-audit", help="check the access log chain, the freeze and the lock-read rules")
    p.add_argument("--against", help="git ref whose log must be a prefix of the current one")
    p.add_argument("--no-heldout", action="store_true", help="fail if any calibration or lock read is logged")
    p.add_argument("--beacon", action="store_true", help="fetch the drand round and compare it")
    p.set_defaults(func=cmd_reference_audit)

    p = sub.add_parser("exact-set", help="validate context-error items into a set; prints counts only")
    p.add_argument("sources", nargs="+")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_exact_set)

    p = sub.add_parser("swapset", help="build the extended constructed swap set from committed corpora")
    p.add_argument("--corpora", default=str(CORPORA_DIR))
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "labels" / "claims-swaps-v2.jsonl"))
    p.add_argument("--seed", type=int, default=swapset.SEED)
    p.add_argument("--pool", help="also write the quota-free dev control pool that sets r* to this path")
    p.set_defaults(func=cmd_swapset)

    p = sub.add_parser(
        "backend-export", help="fetch a pinned NLI backend, check its hashes and export it to ONNX with backend.json"
    )
    p.add_argument("--name", default="all", choices=[*backends.CANDIDATES, "all"])
    p.add_argument("--root", required=True, help="the models backends directory, <models>/backends")
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "bakeoff-v2" / "exports.json"))
    p.set_defaults(func=cmd_backend_export)

    p = sub.add_parser("backend-parity", help="compare an exported backend with its authors' PyTorch model and framing")
    p.add_argument("--name", required=True, choices=[*backends.CANDIDATES])
    p.add_argument("--root", required=True, help="the directory backend-export wrote to")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_backend_parity)

    p = sub.add_parser("swap-t1", help="T1 on the test half of the swap set")
    p.add_argument("--claims", default=str(ROOT / "benchmarks" / "labels" / "claims-swaps-v2.jsonl"))
    p.add_argument("--scores", required=True)
    p.add_argument("--verifier", default="nli-deberta-v3-xsmall")
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "results" / "swap-t1.md"))
    p.set_defaults(func=cmd_swap_t1)

    p = sub.add_parser("bakeoff-sample", help="pick the registered bake-off v2 sample from a logged fit read")
    p.add_argument("--records", required=True, help="reference-export output for the fit split, milestone M34")
    p.add_argument("--out", default=str(BAKEOFF / "sample.json"))
    p.add_argument("--requests", default=str(RUNS / "bakeoff" / "sample.requests.jsonl"))
    p.set_defaults(func=cmd_bakeoff_sample)

    p = sub.add_parser("bakeoff-power", help="minimum detectable AUROC gain from the incumbent alone")
    p.add_argument("--records", required=True)
    p.add_argument("--sample", default=str(BAKEOFF / "sample.json"))
    p.add_argument("--reports", nargs=1, required=True, metavar="LABEL=FILE")
    p.add_argument("--k", type=int, default=1)
    p.add_argument("--out", default=str(BAKEOFF / "power.json"))
    p.set_defaults(func=cmd_bakeoff_power)

    p = sub.add_parser(
        "bakeoff-report", help="rank backends, bound guard false fires, fit the combiner, apply the rule"
    )
    p.add_argument("--records", required=True)
    p.add_argument("--sample", default=str(BAKEOFF / "sample.json"))
    p.add_argument("--reports", nargs="+", required=True, metavar="LABEL=FILE")
    p.add_argument("--timings", nargs="+", required=True, metavar="LABEL=FILE")
    p.add_argument("--base", default="nli-deberta-v3-xsmall")
    p.add_argument("--eligible", nargs="*", default=["nli-deberta-v3-small"])
    p.add_argument("--out", default=str(BAKEOFF))
    p.set_defaults(func=cmd_bakeoff_report)

    p = sub.add_parser("cascade-band-swaps", help="choose the cascade band on the dev half of the constructed swap set")
    p.add_argument("--claims", default=str(ROOT / "benchmarks" / "labels" / "claims-swaps-v2.jsonl"))
    p.add_argument("--scores", required=True, help="lumen lab verify-bench output for the xsmall and small backends")
    p.add_argument("--out", default=str(CASCADE_DIR / "band-swaps.json"))
    p.set_defaults(func=cmd_cascade_band_swaps)

    p = sub.add_parser("cascade-band", help="choose the cascade escalation band on the bake-off fit sample")
    p.add_argument("--records", required=True, help="reference-export output for the fit split, milestone M34")
    p.add_argument("--sample", default=str(BAKEOFF / "sample.json"))
    p.add_argument("--reports", nargs=2, required=True, metavar="LABEL=FILE")
    p.add_argument("--out", default=str(CASCADE_DIR / "band.json"))
    p.set_defaults(func=cmd_cascade_band)

    p = sub.add_parser("cascade-primary", help="keep the primary answers of a logged split read")
    p.add_argument("--records", required=True, help="reference-export output for the split")
    p.add_argument("--split", choices=reference.SPLITS, default=reference.CALIBRATION)
    p.add_argument("--out", default=str(CASCADE_RUNS / "primary.jsonl"))
    p.set_defaults(func=cmd_cascade_primary)

    p = sub.add_parser("t9", help="the single pre-registered T9 analysis of the lock read")
    p.add_argument("--records", required=True, help="reference-export output of the logged lock read")
    p.add_argument("--reports", required=True)
    p.add_argument("--prereg", required=True)
    p.add_argument("--out", default=str(REFERENCE_OUT))
    p.set_defaults(func=cmd_t9)

    p = sub.add_parser("verdict-check", help="compare verdicts with the frozen run, or freeze them")
    p.add_argument("--split", action="append", required=True, help="name=requests,reports")
    p.add_argument("--verdicts", default=str(REFERENCE_OUT / "verdicts.json"))
    p.add_argument("--freeze", action="store_true")
    p.set_defaults(func=cmd_verdict_check)

    p = sub.add_parser("cascade-report", help="T5 verdict and LTT tables for the cascade on calibration")
    p.add_argument("--records", default=str(CASCADE_RUNS / "primary.jsonl"))
    p.add_argument("--reports", nargs=3, required=True, metavar="LABEL=FILE")
    p.add_argument("--timings", nargs=3, required=True, metavar="LABEL=FILE")
    p.add_argument("--band", default=str(CASCADE_DIR / "band.json"))
    p.add_argument("--lumen", default=str(ROOT / "target" / "release" / "lumen.exe"))
    p.add_argument("--out", default=str(CASCADE_DIR))
    p.set_defaults(func=cmd_cascade_report)

    p = sub.add_parser("guards-set", help="cluster and split the typed-guard check sets; prints counts only")
    p.add_argument("--raw", default=str(ROOT / "benchmarks" / "labels" / "guards" / "raw"))
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "labels" / "guards"))
    p.add_argument("--seed", type=int, default=guardsets.SEED)
    p.set_defaults(func=cmd_guards_set)

    p = sub.add_parser(
        "guards-check", help="read the typed-guard test half once and report per-kind fire and hold rates"
    )
    p.add_argument("--lumen", default=str(ROOT / "target" / "release" / "lumen"))
    p.add_argument("--labels", default=str(ROOT / "benchmarks" / "labels" / "guards"))
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "results"))
    p.set_defaults(func=cmd_guards_check)

    p = sub.add_parser("exact-natural", help="sample one verbatim answer sentence per fit question group")
    p.add_argument("--fit", required=True, help="the fit records file a completed read wrote")
    p.add_argument("--out", required=True)
    p.set_defaults(func=cmd_exact_natural)

    p = sub.add_parser("exact-recheck", help="re-derive exact reports in Python; exit 1 on any difference")
    p.add_argument("--requests", required=True)
    p.add_argument("--reports", required=True)
    p.set_defaults(func=cmd_exact_recheck)

    p = sub.add_parser("check-claims", help="claim evidence exists, launch and limit numbers match, audit rows resolve")
    p.set_defaults(func=cmd_check_claims)
    p = sub.add_parser("check-readme", help="every README number links a ledger row or test that states it")
    p.add_argument("readme", nargs="?", default=str(ROOT / "README.md"))
    p.add_argument("--ledger", default=str(ROOT / "docs" / "claims-ledger.md"))
    p.set_defaults(func=cmd_check_readme)

    p = sub.add_parser("method-tables", help="method paper tables from committed results; --check compares the paper")
    p.add_argument("--check", metavar="PAPER")
    p.set_defaults(func=cmd_method_tables)

    p = sub.add_parser("exact-measure", help="T10 and coverage of --assurance exact, as pre-registered")
    p.add_argument("--lumen", default=str(ROOT / "target" / "release" / "lumen"))
    p.add_argument("--fit", required=True, help="the fit records file the natural sample was drawn from")
    p.add_argument("--out", default=str(ROOT / "benchmarks" / "results"))
    p.set_defaults(func=cmd_exact_measure)

    learnsim_register(sub)
    tiers_register(sub)
    recipe_register(sub)
    corpus_cert_register(sub)
    change_proof_register(sub)
    display_register(sub)
    adapter_register(sub)
    capeval_register(sub)
    return parser


def main() -> None:
    parser = build_parser()
    if isinstance(sys.stdout, io.TextIOWrapper):
        sys.stdout.reconfigure(encoding="utf-8")
    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()

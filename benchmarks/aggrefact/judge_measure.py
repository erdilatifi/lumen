import argparse
import hashlib
import json
import subprocess
import sys
import time
import urllib.error
import urllib.request
from collections import Counter
from collections.abc import Callable, Iterable
from dataclasses import dataclass
from functools import partial
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

import judge_power
import keep
import numpy as np
from absence_eval import bacc

HERE = Path(__file__).resolve().parent
FORMAT = "lumen-verify/0.1"
LEDGER_FORMAT = "lumen-judge-ledger/1"
SCOPE = "ten subsets, without RAGTruth"
QWEN = ("qwen3-4b", "qwen3-8b")
MINICHECK = "minicheck-flan-t5"
MINICHECK_REVISION = "96eafd01cee2d16cf81aaa2fb226b14f422a37b3"
MINICHECK_SHA256 = "41291881e13c6235ed47149cec903bee9493e45d9d7325587a9fa2e266c526c0"
WIDEST = (0.05, 0.99)
LOWS = (0.05, 0.1, 0.15, 0.2, 0.3)
HIGHS = (0.9, 0.95, 0.97, 0.98, 0.99)
JUDGE_CUTS = (0.0, 0.5, 0.6, 0.7, 0.8, 0.9)
MINICHECK_CUTS = tuple(round(0.05 * n, 2) for n in range(1, 20))
SENT_CAP = 0.48
BROKEN_CAP = 0.02
TRIES = 3
JOB_CALLS = 150
CALL_SECONDS = 900
SEED = 0

Key = tuple[str, int]
Row = dict[str, Any]


@dataclass(frozen=True)
class Item:
    claim: str
    sentence: int
    subset: str
    index: int

    @property
    def key(self) -> Key:
        return self.claim, self.sentence


class Broken(Exception):
    pass


class ServerGone(Broken):
    pass


class Steps:
    def __init__(self, command: list[str]) -> None:
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8")

    def __call__(self, op: str, **fields: Any) -> Any:
        assert self.process.stdin and self.process.stdout
        self.process.stdin.write(json.dumps({"op": op, **fields}) + "\n")
        self.process.stdin.flush()
        answer = json.loads(self.process.stdout.readline())
        if "error" in answer:
            raise SystemExit(f"judge_steps {op}: {answer['error']}")
        return answer["ok"]


def request(claim: str, passages: list[str], question: str | None = None) -> dict[str, Any]:
    return {"format": FORMAT, "answer": claim, "passages": passages, "question": question}


def key(row: Row) -> str:
    return f"{row['subset']}:{row['i']}"


def practice_rows(directory: Path) -> list[Row]:
    rows = judge_power.load(directory)
    second = keep.dev_b(rows)
    return [r for r, b in zip(rows, second, strict=True) if not b and r["subset"] != judge_power.EXCLUDED]


def open_sentence(sentence: Row, band: tuple[float, float]) -> bool:
    inside = band[0] <= sentence["score"] < band[1]
    return inside and judge_power.checkable(sentence) and not judge_power.refused(sentence)


def items(rows: list[Row]) -> list[Item]:
    return [
        Item(key(row), number, row["subset"], row["i"])
        for row in rows
        for number, sentence in enumerate(row["entry"]["sentences"])
        if open_sentence(sentence, WIDEST)
    ]


def ledger(paths: Iterable[Path]) -> list[Row]:
    rows: list[Row] = []
    seen = set()
    for path in sorted(paths):
        for line in path.read_text(encoding="utf-8").splitlines():
            row = json.loads(line)
            if row["format"] != LEDGER_FORMAT:
                raise SystemExit(f"{path.name}: unknown ledger format {row['format']}")
            if line not in seen:
                seen.add(line)
                rows.append(row)
    return rows


def answers(rows: list[Row], model: str, prompt: str) -> dict[Key, Row]:
    out: dict[Key, Row] = {}
    for row in rows:
        if row["model"] != model or row["broken"]:
            continue
        if row["prompt"] != prompt:
            raise SystemExit(f"{model}: an answer was given to another prompt ({row['prompt'][:12]})")
        out.setdefault((row["claim"], row["sentence"]), row)
    return out


def pending(wanted: list[Item], rows: list[Row], model: str, prompt: str) -> list[Item]:
    done = answers(rows, model, prompt)
    tries = Counter((r["claim"], r["sentence"]) for r in rows if r["model"] == model and r["broken"])
    return [i for i in wanted if i.key not in done and tries[i.key] < TRIES]


def job(wanted: list[Item], part: int) -> list[Item]:
    return wanted[part * JOB_CALLS : (part + 1) * JOB_CALLS]


def plan(wanted: list[Item], rows: list[Row], models: list[str], prompt: str) -> list[dict[str, Any]]:
    return [
        {"model": model, "part": part}
        for model in models
        for part in range(-(-len(pending(wanted, rows, model, prompt)) // JOB_CALLS))
    ]


def match(row: Row, asks: list[Row | None]) -> None:
    sentences = row["entry"]["sentences"]
    if len(asks) != len(sentences):
        raise SystemExit(f"{key(row)}: {len(asks)} sentences now, {len(sentences)} when it was scored")
    for number, (asked, sentence) in enumerate(zip(asks, sentences, strict=True)):
        if (asked is not None) != judge_power.checkable(sentence):
            raise SystemExit(f"{key(row)}: sentence {number} is checkable in only one of the two runs")


def texts(rows: list[Row], load: Callable[[str], list[Row]]) -> dict[str, tuple[str, str]]:
    loaded: dict[str, list[Row]] = {}
    out = {}
    for row in rows:
        source = loaded.setdefault(row["subset"], load(row["subset"]))[row["i"]]
        if int(source["label"]) != row["label"] or len(source["claim"]) != row["claim_chars"]:
            raise SystemExit(f"{key(row)}: the dataset row is not the one that was scored")
        out[key(row)] = (source["doc"], source["claim"])
    return out


def dataset(subset: str) -> list[Row]:
    import os

    import run

    return run.load_subset(subset, "dev", os.environ.get("HF_TOKEN"))


def body(prompt: Row, user: str) -> dict[str, Any]:
    return {
        "messages": [{"role": "system", "content": prompt["system"]}, {"role": "user", "content": user}],
        "temperature": 0,
        "seed": SEED,
        "max_tokens": prompt["max_tokens"],
        "chat_template_kwargs": {"enable_thinking": False},
        "response_format": {
            "type": "json_schema",
            "json_schema": {"name": "judge_answer", "strict": True, "schema": prompt["schema"]},
        },
    }


def send(url: str, message: dict[str, Any]) -> str:
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    call = urllib.request.Request(
        f"{url}/v1/chat/completions", json.dumps(message).encode(), {"content-type": "application/json"}
    )
    try:
        with opener.open(call, timeout=CALL_SECONDS) as response:
            reply = json.loads(response.read())
    except TimeoutError as error:
        raise Broken("timeout") from error
    except urllib.error.HTTPError as error:
        raise Broken(f"http {error.code}") from error
    except (urllib.error.URLError, ConnectionError, ValueError) as error:
        if isinstance(getattr(error, "reason", None), TimeoutError):
            raise Broken("timeout") from error
        raise ServerGone("server gone") from error
    return reply["choices"][0]["message"].get("content") or ""


Judge = Callable[[dict[str, Any], int, Row], Row]


def qwen_judge(steps: Steps, prompt: Row, ask: Callable[[dict[str, Any]], str], cut: float = 0.0) -> Judge:
    def answer(checked: dict[str, Any], sentence: int, asked: Row) -> Row:
        reply = ask(body(prompt, asked["user"]))
        ruling = steps("settle", request=checked, sentence=sentence, reply=reply, confidence_cut=cut)
        return {**ruling, "passages_cut": asked["cut"], "reply_sha256": hashlib.sha256(reply.encode()).hexdigest()}

    return answer


def minicheck_judge(steps: Steps, score: Callable[[str, str], tuple[float, str]]) -> Judge:
    def answer(checked: dict[str, Any], sentence: int, asked: Row) -> Row:
        probability, best = score(checked["passages"][0], asked["claim"])
        rule = steps("refusal", request=checked, sentence=sentence, text=best)
        return {"probability": round(probability, 6), "rule": rule}

    return answer


def load_minicheck() -> Callable[[str, str], tuple[float, str]]:
    from huggingface_hub import hf_hub_download, model_info
    from minicheck.minicheck import MiniCheck

    repo = "lytang/MiniCheck-Flan-T5-Large"
    if model_info(repo).sha != MINICHECK_REVISION:
        raise SystemExit(f"{repo} moved away from {MINICHECK_REVISION}")
    weights = Path(hf_hub_download(repo, "pytorch_model.bin", revision=MINICHECK_REVISION, cache_dir="ckpts"))
    with weights.open("rb") as file:
        if hashlib.file_digest(file, "sha256").hexdigest() != MINICHECK_SHA256:
            raise SystemExit(f"{repo}: the weights are not the registered ones")
    scorer = MiniCheck(model_name="flan-t5-large", cache_dir="ckpts")

    def score(doc: str, claim: str) -> tuple[float, str]:
        _, _, chunks, probabilities = scorer.score(docs=[doc], claims=[claim])
        best = int(np.argmax(probabilities[0]))
        return float(probabilities[0][best]), chunks[0][best]

    return score


def answer_all(
    chosen: list[Item],
    rows: dict[str, Row],
    source: dict[str, tuple[str, str]],
    steps: Steps,
    judge: Judge,
    stamp: Row,
    out: Path,
    seconds: float,
) -> None:
    started = time.monotonic()
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("a", encoding="utf-8", newline="\n") as file:
        for item in chosen:
            if time.monotonic() - started > seconds:
                print("the time for this job is used up; the rest stays open", flush=True)
                return
            doc, claim = source[item.claim]
            checked = request(claim, [doc])
            asks = steps("ask", request=checked)
            match(rows[item.claim], asks)
            row = {"format": LEDGER_FORMAT, **stamp, "claim": item.claim, "sentence": item.sentence, "broken": None}
            began = time.perf_counter()
            stop = False
            try:
                row |= judge(checked, item.sentence, asks[item.sentence])
            except Broken as error:
                row["broken"] = str(error)
                stop = isinstance(error, ServerGone)
            row["ms"] = round(1000 * (time.perf_counter() - began))
            file.write(json.dumps(row) + "\n")
            file.flush()
            if stop:
                raise SystemExit("the model server stopped; the rest stays open")


def judged(row: Row | None, cut: float) -> bool:
    if row is None:
        return False
    if "probability" in row:
        return row["probability"] >= cut and row["rule"] is None
    return row["opinion"] == "supported" and row["confidence"] >= cut


def local(row: Row) -> int:
    checked = [s for s in row["entry"]["sentences"] if judge_power.checkable(s)]
    return int(bool(checked) and all(s["verdict"] == "supported" for s in checked))


def second_look(row: Row, found: dict[Key, Row], band: tuple[float, float], cut: float) -> int:
    results = [
        judged(found.get((key(row), n)), cut) if open_sentence(s, band) else s["verdict"] == "supported"
        for n, s in enumerate(row["entry"]["sentences"])
        if judge_power.checkable(s)
    ]
    return int(bool(results) and all(results))


def combinations(rows: list[Row], found: dict[Key, Row], cuts: tuple[float, ...]) -> list[Row]:
    labels = np.array([r["label"] for r in rows])
    subsets = np.array([r["subset"] for r in rows])
    out = []
    for low in LOWS:
        for high in HIGHS:
            band = (low, high)
            share = float(np.mean([judge_power.sent(r, band) > 0 for r in rows]))
            if share > SENT_CAP:
                continue
            for cut in cuts:
                preds = np.array([second_look(r, found, band, cut) for r in rows])
                out.append({"band": list(band), "cut": cut, "claims_sent": share, "bacc": bacc(labels, preds, subsets)})
    return out


def best(options: list[Row]) -> Row:
    def rank(o: Row) -> tuple[float, float, float, float]:
        low, high = o["band"]
        return -round(o["bacc"], 12), o["claims_sent"], round(high - low, 12), o["cut"]

    return min(options, key=rank)


def progress(wanted: list[Item], rows: list[Row], models: list[str], prompt: str) -> dict[str, Row]:
    out = {}
    for model in models:
        done = answers(rows, model, prompt)
        left = pending(wanted, rows, model, prompt)
        broken = len(wanted) - len(left) - sum(i.key in done for i in wanted)
        out[model] = {
            "calls": len(wanted),
            "open": len(left),
            "broken": broken,
            "broken_share": broken / len(wanted),
            "ms_p50": float(np.median([r["ms"] for r in done.values()])) if done else None,
            "ms_total": sum(r["ms"] for r in rows if r["model"] == model),
        }
    return out


def fit(rows: list[Row], state: dict[str, Row], ledger_rows: list[Row], prompt: str) -> Row:
    labels = np.array([r["label"] for r in rows])
    subsets = np.array([r["subset"] for r in rows])
    base = bacc(labels, np.array([local(r) for r in rows]), subsets)
    out: Row = {"scope": SCOPE, "claims": len(rows), "local_bacc": base, "models": {}, "judge": None}
    for model, counts in state.items():
        if counts["broken_share"] > BROKEN_CAP:
            out["models"][model] = {"dropped": "over 2% of the calls are broken"}
            continue
        found = answers(ledger_rows, model, prompt)
        options = combinations(rows, found, MINICHECK_CUTS if model == MINICHECK else JUDGE_CUTS)
        causes = Counter(
            c if isinstance(c := r.get("cause", r.get("rule")), str) else json.dumps(c) for r in found.values()
        )
        out["models"][model] = {"best": best(options), "causes": dict(sorted(causes.items())), "combinations": options}
    left = [m for m in QWEN if "best" in out["models"].get(m, {})]
    if left:
        judge = max(left, key=lambda m: (round(out["models"][m]["best"]["bacc"], 12), -QWEN.index(m)))
        out["judge"] = judge
        out["gain"] = out["models"][judge]["best"]["bacc"] - base
        out["scored_run"] = round(out["gain"], 12) > 0
    return out


def examples(steps: Steps, judge: Judge, path: Path) -> list[Row]:
    out = []
    for case in json.loads(path.read_text(encoding="utf-8")):
        checked = request(case["claim"], case["passages"], case.get("question"))
        (asked,) = steps("ask", request=checked)
        out.append({"name": case["name"], "expected": case["expected"], **judge(checked, 0, asked)})
    return out


def write(path: Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=1) + "\n", encoding="utf-8", newline="\n")


def ledger_files(directory: Path | None) -> list[Path]:
    return sorted(directory.rglob("*.jsonl")) if directory else []


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=("plan", "ask", "report", "examples"))
    parser.add_argument("--steps", required=True, help="path of the built judge_steps example")
    parser.add_argument("--shards", type=Path, default=judge_power.SHARDS)
    parser.add_argument("--ledger", type=Path, help="folder with the ledgers of earlier runs")
    parser.add_argument("--models", default=",".join((*QWEN, MINICHECK)))
    parser.add_argument("--model")
    parser.add_argument("--part", type=int, default=0)
    parser.add_argument("--minutes", type=float, default=300)
    parser.add_argument("--url", default="http://127.0.0.1:8080")
    parser.add_argument("--examples", type=Path, default=HERE / "judge_examples.json")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    steps = Steps([args.steps])
    prompt = steps("prompt")
    sha = prompt["sha256"]
    models = args.models.split(",")
    unknown = set(models) - {*QWEN, MINICHECK}
    if unknown:
        raise SystemExit(f"unknown models: {sorted(unknown)}")
    if args.command == "examples":
        results = examples(steps, qwen_judge(steps, prompt, partial(send, args.url)), args.examples)
        write(args.out, {"model": args.model, "prompt": sha, "results": results})
        return

    rows = practice_rows(args.shards)
    wanted = items(rows)
    earlier = ledger(ledger_files(args.ledger))
    if args.command == "plan":
        source = texts(rows, dataset)
        for row in rows:
            doc, claim = source[key(row)]
            match(row, steps("ask", request=request(claim, [doc])))
        write(args.out, plan(wanted, earlier, models, sha))
    elif args.command == "ask":
        if args.model not in models:
            raise SystemExit("name the model with --model")
        chosen = job(pending(wanted, earlier, args.model, sha), args.part)
        needed = {i.claim for i in chosen}
        held = {key(r): r for r in rows if key(r) in needed}
        judge = (
            minicheck_judge(steps, load_minicheck())
            if args.model == MINICHECK
            else qwen_judge(steps, prompt, partial(send, args.url))
        )
        stamp = {"model": args.model, "prompt": sha}
        source = texts(list(held.values()), dataset)
        answer_all(chosen, held, source, steps, judge, stamp, args.out, 60 * args.minutes)
    else:
        state = progress(wanted, earlier, models, sha)
        result: Row = {"prompt": sha, "progress": state, "result": None}
        if not any(s["open"] for s in state.values()):
            result["result"] = fit(rows, state, earlier, sha)
        write(args.out, result)


if __name__ == "__main__":
    main()

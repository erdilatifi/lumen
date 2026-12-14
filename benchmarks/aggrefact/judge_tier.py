import argparse
import datetime
import hashlib
import json
import math
import os
import re
import sys
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

import cascade
import cover
import keep
import numpy as np
import run
from ablation import read
from absence_eval import bacc

MODELS = Path(__file__).resolve().parent / "judge_models.json"
KEY_ENV = "JUDGE_API_KEY"
ENDPOINT = "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
CHARS_PER_TOKEN = 4
CASCADE_TARGET = 0.771
ESCALATED_CAP = 0.5
LOCAL_P50_MS = 200.0
ANSWER = re.compile(r"^\W*(yes|no)\b", re.IGNORECASE)

Transport = Callable[[str, dict[str, Any]], dict[str, Any]]


@dataclass(frozen=True)
class Item:
    key: str
    claim: str
    doc: str


@dataclass(frozen=True)
class Model:
    name: str
    input: float
    output: float
    max_output_tokens: int
    system: str
    user: str

    @property
    def prompt_sha(self) -> str:
        return hashlib.sha256(f"{self.system}\n{self.user}".encode()).hexdigest()[:16]

    def request(self, item: Item, sentence: str) -> dict[str, Any]:
        text = self.user.replace("{claim}", sentence).replace(
            "{document}", item.doc.replace("</document>", "<\\/document>")
        )
        return {
            "systemInstruction": {"parts": [{"text": self.system}]},
            "contents": [{"role": "user", "parts": [{"text": text}]}],
            "generationConfig": {"temperature": 0, "maxOutputTokens": self.max_output_tokens},
        }

    def cost(self, input_tokens: int, output_tokens: int) -> float:
        return (input_tokens * self.input + output_tokens * self.output) / 1e6


def models(path: Path = MODELS, today: str | None = None) -> dict[str, Model]:
    config = json.loads(path.read_text(encoding="utf-8"))
    today = today or datetime.date.today().isoformat()
    out = {}
    for name, m in config["models"].items():
        later = today >= m.get("later_from", "9999")
        prompt = config["prompts"][m["prompt"]]
        out[name] = Model(
            name,
            m["input_later"] if later else m["input"],
            m["output_later"] if later else m["output"],
            m["max_output_tokens"],
            prompt["system"],
            prompt["user"],
        )
    return out


def tokens(text: str) -> int:
    return math.ceil(len(text) / CHARS_PER_TOKEN)


def request_tokens(body: dict[str, Any]) -> int:
    return tokens(body["systemInstruction"]["parts"][0]["text"] + body["contents"][0]["parts"][0]["text"])


def estimate(model: Model, items: list[Item]) -> dict[str, Any]:
    calls = input_tokens = 0
    for item in items:
        for sentence in cover.sentences(item.claim):
            calls += 1
            input_tokens += request_tokens(model.request(item, sentence))
    output_tokens = calls * model.max_output_tokens
    return {
        "model": model.name,
        "claims": len(items),
        "calls": calls,
        "input_tokens": input_tokens,
        "max_output_tokens": output_tokens,
        "input_usd": model.cost(input_tokens, 0),
        "worst_case_usd": model.cost(input_tokens, output_tokens),
    }


def gemini(key: str) -> Transport:
    import httpx

    def send(model: str, body: dict[str, Any]) -> dict[str, Any]:
        response = httpx.post(ENDPOINT.format(model=model), json=body, headers={"x-goog-api-key": key}, timeout=300)
        response.raise_for_status()
        return response.json()

    return send


def parse(reply: dict[str, Any]) -> int | None:
    parts = (reply.get("candidates") or [{}])[0].get("content", {}).get("parts", [])
    text = "".join(p.get("text", "") for p in parts if not p.get("thought"))
    found = ANSWER.match(text.strip())
    return None if not found else int(found.group(1).lower() == "yes")


def ledger(path: Path) -> list[dict[str, Any]]:
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line]


def ask(model: Model, items: list[Item], path: Path, cap: float, send: Transport) -> dict[str, Any]:
    rows = ledger(path)
    spent = sum(r["usd"] for r in rows)
    done = {(r["key"], r["sentence"]) for r in rows if r["model"] == model.name and r["prompt_sha"] == model.prompt_sha}
    path.parent.mkdir(parents=True, exist_ok=True)
    calls = 0
    with path.open("a", encoding="utf-8", newline="\n") as out:
        for item in items:
            for number, sentence in enumerate(cover.sentences(item.claim)):
                if (item.key, number) in done:
                    continue
                body = model.request(item, sentence)
                worst = model.cost(request_tokens(body), model.max_output_tokens)
                if spent + worst > cap:
                    return {"calls": calls, "spent_usd": spent, "stopped": "spending cap"}
                reply = send(model.name, body)
                usage = reply.get("usageMetadata", {})
                input_tokens = usage.get("promptTokenCount", request_tokens(body))
                billed = usage.get("candidatesTokenCount", 0) + usage.get("thoughtsTokenCount", 0)
                output_tokens = billed if usage else model.max_output_tokens
                usd = model.cost(input_tokens, output_tokens)
                row = {
                    "key": item.key,
                    "sentence": number,
                    "sentences": len(cover.sentences(item.claim)),
                    "model": model.name,
                    "prompt_sha": model.prompt_sha,
                    "verdict": parse(reply),
                    "input_tokens": input_tokens,
                    "output_tokens": output_tokens,
                    "usd": usd,
                }
                out.write(json.dumps(row) + "\n")
                out.flush()
                spent += usd
                calls += 1
    return {"calls": calls, "spent_usd": spent, "stopped": None}


def verdicts(rows: list[dict[str, Any]], model: Model) -> dict[str, dict[str, Any]]:
    grouped: dict[str, dict[int, dict[str, Any]]] = {}
    for row in rows:
        if row["model"] == model.name and row["prompt_sha"] == model.prompt_sha:
            grouped.setdefault(row["key"], {})[row["sentence"]] = row
    out = {}
    for key, found in grouped.items():
        values = [r["verdict"] for r in found.values()]
        complete = len(found) == next(iter(found.values()))["sentences"] and None not in values
        out[key] = {"pred": int(all(values)) if complete else None, "usd": sum(r["usd"] for r in found.values())}
    return out


def route(record: dict[str, Any], entry: dict[str, Any], rule: dict[str, Any]) -> int:
    if entry.get("error") or entry.get("score") is None:
        return cascade.UNDECIDED
    if "model" in rule:
        return cascade.local_decision(rule["model"], record, entry)
    low, high = rule["band"]
    return cascade.UNDECIDED if low <= entry["score"] < high else int(entry["pred"])


def band(args: argparse.Namespace) -> dict[str, Any]:
    if args.thresholds:
        return {"model": cascade.frozen(Path(args.thresholds)), "name": Path(args.thresholds).name}
    if args.band:
        return {"band": args.band, "name": f"band {args.band[0]} to {args.band[1]}"}
    raise SystemExit("name the escalation rule with --thresholds or --band")


def heads(directories: list[Path]) -> list[dict[str, Any]]:
    return [json.loads(p.read_text(encoding="utf-8")) for d in directories for p in sorted(d.glob("*.json"))]


def shard_rows(args: argparse.Namespace) -> tuple[str, list[dict[str, Any]]]:
    directories = [Path(d) for d in args.shards]
    splits = {h["split"] for h in heads(directories)}
    if len(splits) != 1:
        raise SystemExit(f"mixed splits: {sorted(splits)}")
    split_name = splits.pop()
    if split_name == "test":
        passed = args.dev_result and json.loads(Path(args.dev_result).read_text(encoding="utf-8"))
        if not passed or not passed["passes"]:
            raise SystemExit("test is read only after a passing dev result, given with --dev-result")
    return split_name, keep.table(read(directories), [args.system])


def key(row: dict[str, Any]) -> str:
    return f"{row['subset']}:{row['i']}"


def items(rows: list[dict[str, Any]], split_name: str, load: Callable[..., list[dict[str, Any]]]) -> list[Item]:
    loaded: dict[str, list[dict[str, Any]]] = {}
    out = []
    for row in rows:
        subset = row["subset"]
        if subset not in loaded:
            loaded[subset] = load(subset, split_name, os.environ.get("HF_TOKEN"))
        source = loaded[subset][row["i"]]
        if (int(source["label"]), len(source["claim"])) != (row["label"], row["claim_chars"]):
            raise SystemExit(f"{key(row)}: the dataset row does not match the shard record")
        out.append(Item(key(row), source["claim"], source["doc"]))
    return out


def part_of(rows: list[dict[str, Any]], part: str) -> list[dict[str, Any]]:
    if part == "all":
        return rows
    held = keep.dev_b(rows)
    return [r for r, b in zip(rows, held, strict=True) if bool(b) == (part == "b")]


def floor_rows(path: Path, rule: dict[str, Any]) -> dict[str, list[dict[str, Any]]]:
    found = json.loads(path.read_text(encoding="utf-8"))
    for rows in found.values():
        for row in rows:
            record = {"claim_words": row["claim_words"], "claim_named": row["claim_named"]}
            row["local"] = route(record, row["entry"], rule)
    return found


def floor_items(path: Path, rule: dict[str, Any], sources: dict[str, Path]) -> list[Item]:
    escalated = floor_rows(path, rule)
    out = []
    for name, source in sources.items():
        texts = {r["id"]: r for r in map(json.loads, source.read_text(encoding="utf-8").splitlines())}
        for row in escalated[name]:
            if row["local"] == cascade.UNDECIDED:
                text = texts[row["id"]]
                out.append(Item(f"{name}:{row['id']}", text["claim"], text["premise"]["text"]))
    return out


def floor_sources() -> dict[str, Path]:
    import cover_swaps
    from premises import HUMAN

    return {"swaps": cover_swaps.CLAIMS, "human": HUMAN}


def decisions(
    rows: list[dict[str, Any]], system: str, rule: dict[str, Any], judged: dict[str, dict[str, Any]]
) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    preds, escalated, usd = [], [], []
    for row in rows:
        local = route(row, row["systems"][system], rule)
        asked = local == cascade.UNDECIDED
        if asked and judged.get(key(row), {}).get("pred") is None:
            raise SystemExit(f"{key(row)}: the judge gave no complete Yes or No answer; ask again")
        preds.append(judged[key(row)]["pred"] if asked else local)
        escalated.append(asked)
        usd.append(judged[key(row)]["usd"] if asked else 0.0)
    return np.array(preds, float), np.array(escalated), np.array(usd)


def cascade_bacc(rows: list[dict[str, Any]], preds: np.ndarray) -> float:
    labels = np.array([r["label"] for r in rows])
    return bacc(labels, preds, np.array([r["subset"] for r in rows]))


def measure(
    rows: list[dict[str, Any]], system: str, rule: dict[str, Any], judged: dict[str, dict[str, Any]]
) -> dict[str, Any]:
    preds, escalated, usd = decisions(rows, system, rule, judged)
    p50 = keep.latency([r["systems"][system]["ms"] for r in rows], "fast")["p50_ms"]
    return {
        "claims": len(rows),
        "bacc": cascade_bacc(rows, preds),
        "escalated_share": float(escalated.mean()),
        "local_p50_ms": p50,
        "usd_per_1000_claims": float(1000 * usd.sum() / len(rows)),
    }


def score(args: argparse.Namespace, available: dict[str, Model]) -> dict[str, Any]:
    split_name, rows = shard_rows(args)
    rule = band(args)
    answers = ledger(Path(args.ledger))
    if split_name == "test":
        previous = json.loads(Path(args.dev_result).read_text(encoding="utf-8"))
        chosen = previous["chosen"]
        model = available[chosen]
        if previous["prompt_sha"] != model.prompt_sha or previous["rule"] != rule["name"]:
            raise SystemExit("the test read uses the prompt and escalation rule of the dev result")
        measured = measure(rows, args.system, rule, verdicts(answers, model))
        return {"split": "test", "chosen": chosen, "rule": rule["name"], **measured}
    fitting, held = part_of(rows, "a"), part_of(rows, "b")
    on_a = {
        name: cascade_bacc(fitting, decisions(fitting, args.system, rule, verdicts(answers, available[name]))[0])
        for name in args.models
    }
    chosen = max(on_a, key=lambda n: on_a[n])
    model = available[chosen]
    judged = verdicts(answers, model)
    measured = measure(held, args.system, rule, judged)

    def decide(row: dict[str, Any]) -> int:
        if row["local"] != cascade.UNDECIDED:
            return row["local"]
        found = judged.get(row["key"], {}).get("pred")
        return -1 if found is None else found

    floors = {"swaps": None, "human": None, "ragtruth_risk": None}
    path = Path(args.floors) if args.floors else None
    if path:
        found = floor_rows(path, rule)
        for name, group in found.items():
            for row in group:
                row["key"] = f"{name}:{row['id']}"
        for name, total in (("swaps", keep.SWAPS_TOTAL), ("human", keep.HUMAN_TOTAL)):
            group = found.get(name, [])
            if len(group) == total and all(decide(r) != -1 for r in group):
                floors[name] = sum((r["label"] == "supported") == bool(decide(r)) for r in group)
    if args.risk:
        floors["ragtruth_risk"] = keep.risk(Path(args.risk))
    floors["swaps_passes"] = None if floors["swaps"] is None else floors["swaps"] >= keep.SWAPS_REQUIRED
    floors["human_passes"] = None if floors["human"] is None else floors["human"] >= keep.HUMAN_REQUIRED
    floors["ragtruth_passes"] = None if floors["ragtruth_risk"] is None else floors["ragtruth_risk"] <= keep.RISK_CAP
    floors["passes"] = all(floors[f"{n}_passes"] is True for n in ("swaps", "human", "ragtruth"))
    checks = {
        "cascade at least 77.1": measured["bacc"] >= CASCADE_TARGET - 1e-12,
        "at most 50% escalate": measured["escalated_share"] <= ESCALATED_CAP,
        "local p50 at most 0.20 s": measured["local_p50_ms"] <= LOCAL_P50_MS,
        "floors": floors["passes"],
    }
    return {
        "split": "dev-B",
        "chosen": chosen,
        "dev_a_bacc": on_a,
        "rule": rule["name"],
        "prompt_sha": model.prompt_sha,
        **measured,
        "floors": floors,
        "checks": {k: bool(v) for k, v in checks.items()},
        "passes": bool(all(checks.values())),
    }


def report(result: dict[str, Any]) -> list[str]:
    lines = [
        f"# P-B11: judge tier on {result['split']}, hosted judge `{result['chosen']}`",
        "",
        "Not a local result: escalated claims are decided by a hosted model.",
        "",
        f"- Escalation: {result['rule']}.",
        f"- Cascade balanced accuracy {keep.points(result['bacc'])} over {result['claims']} claims.",
        f"- Escalated {100 * result['escalated_share']:.1f}%; local p50 {result['local_p50_ms']:.0f} ms.",
        f"- Cost per 1,000 claims: ${result['usd_per_1000_claims']:.2f}.",
    ]
    if "checks" in result:
        lines += [f"- {keep.floor_line(result['floors'])}", "", "| check | passed |", "| --- | --- |"]
        lines += [f"| {name} | {'yes' if ok else 'no'} |" for name, ok in result["checks"].items()]
    return lines


def work(args: argparse.Namespace, available: dict[str, Model]) -> list[Item]:
    rule = band(args)
    if args.floors_only:
        return floor_items(Path(args.floors), rule, floor_sources())
    split_name, rows = shard_rows(args)
    if split_name == "dev":
        rows = part_of(rows, args.part)
    rows = [r for r in rows if route(r, r["systems"][args.system], rule) == cascade.UNDECIDED]
    return items(rows, split_name, run.load_subset)


def run_ask(args: argparse.Namespace, available: dict[str, Model], send: Transport | None = None) -> None:
    chosen = work(args, available)
    for name in args.models:
        print(json.dumps(estimate(available[name], chosen), indent=2))
    if not args.live:
        print("Dry run: no API call was made. Token counts are estimated at 4 characters per token.")
        return
    if args.cap_usd is None:
        raise SystemExit("a live run needs --cap-usd, the spending cap the owner approved")
    if send is None:
        secret = os.environ.get(KEY_ENV)
        if not secret:
            raise SystemExit(f"set {KEY_ENV}")
        send = gemini(secret)
    for name in args.models:
        print(json.dumps({"model": name, **ask(available[name], chosen, Path(args.ledger), args.cap_usd, send)}))


def parser() -> argparse.ArgumentParser:
    available = sorted(models())
    out = argparse.ArgumentParser(description="B11: a hosted judge for the cascade's undecided claims")
    commands = out.add_subparsers(dest="command", required=True)
    shared = argparse.ArgumentParser(add_help=False)
    shared.add_argument("--shards", nargs="+")
    shared.add_argument("--system")
    shared.add_argument("--thresholds", help="frozen stage 6 style thresholds")
    shared.add_argument("--band", nargs=2, type=float, metavar=("LOW", "HIGH"), help="escalate LOW <= score < HIGH")
    shared.add_argument("--models", nargs="+", choices=available, default=available)
    shared.add_argument("--ledger", required=True, help="JSONL of judge answers, no dataset text")
    shared.add_argument("--floors", help="floors-<system>.json from premises.py floors")
    shared.add_argument("--dev-result", help="the passing dev JSON, required to read test")
    asking = commands.add_parser("ask", parents=[shared], help="dry run by default")
    asking.add_argument("--part", choices=("a", "b", "all"), default="a")
    asking.add_argument("--floors-only", action="store_true", help="ask about the escalated floor claims")
    asking.add_argument("--live", action="store_true", help="make paid calls")
    asking.add_argument("--cap-usd", type=float, help="total spend allowed across the ledger")
    scoring = commands.add_parser("score", parents=[shared])
    scoring.add_argument("--risk", help="RAGTruth fit report of the cascade")
    scoring.add_argument("--out", required=True)
    return out


def main() -> None:
    args = parser().parse_args()
    available = models()
    if args.command == "ask":
        run_ask(args, available)
        return
    result = score(args, available)
    keep.write(Path(args.out), result, report(result))


if __name__ == "__main__":
    main()

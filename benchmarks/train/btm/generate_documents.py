import json
import random
import re
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from typing import Any

import llama
import generate

SEED = 1
PART, PARTS = 0, 2
LIMIT = 0
SMALL = ("Qwen/Qwen3-1.7B-GGUF", "90862c4b9d2787eaed51d12237eafdfe7c5f6077", "Qwen3-1.7B-Q8_0.gguf")
WORKERS = 24
BUDGET_HOURS = 10.0
SUPPORTED, UNSUPPORTED = 0.7, 0.05
CHAINS = 2
REACH = 6
LONGEST_COPY = 5
REPEATS = 0.5
WORD = re.compile(r"[a-z0-9]+")
SPLIT = re.compile(r"(?<=[.!?])\s+(?=[A-Z\"'(])")
SHORTENED = re.compile(
    r"\b(?:[A-Z]|St|Mr|Mrs|Ms|Dr|Jr|Sr|Prof|Gen|Col|Capt|Lt|Sgt|Rev|Hon|Gov|Sen|Rep|Mt|Ft|No|Nos|Fig|vs|Inc|Co|Corp"
    r"|Ltd)\.$"
)
HOLE = re.compile(
    r"\b(?:of|in|by|the|from|with|for|at|on|to|about|and|or|was|is|are|a|an) [.,;)](?![\w.])"
)
UNCLEAR = {"he", "she", "it", "they", "this", "these", "those", "that", "his", "her", "their", "its", "however"}
COMMON = set(
    "a an and are as at be been but by for from had has have in into is it its of on or that the their them they this "
    "to was were which who will with".split()
)
CHAIN = (
    "Passage:\n{passage}\n\nEvidence sentences from the passage:\n{evidence}\n\nWrite one sentence of at most 45 words "
    "that a careful summary writer could produce from the evidence sentences. Use information from every one of them. "
    "Use your own words: never copy more than five words in a row. Replace pronouns with names. Keep numbers, dates, "
    "units and hedges such as 'may' or 'some' exactly equivalent, and add nothing that the passage does not say. "
    + generate.RULES
)
TASKS = (
    "Summarise the passage in four sentences.",
    "Write a four-sentence news brief that tells a reader what matters most in the passage.",
    "Explain to a colleague, in four sentences, who or what the passage is about, what happened and why it matters.",
    "Answer in four sentences: what are the most important facts, numbers and names in the passage?",
)
NATURAL = (
    "Passage:\n{passage}\n\n{task} Use only the passage. Name people and things instead of using pronouns. "
    "Write plain sentences with no list, no heading and no introduction."
)


def words(text: str) -> list[str]:
    return WORD.findall(text.lower())


def longest_copy(claim: str, passage: str) -> int:
    left, right = words(claim), words(passage)
    best, previous = 0, [0] * (len(right) + 1)
    for a in left:
        current = [0] * (len(right) + 1)
        for j, b in enumerate(right, 1):
            if a == b:
                current[j] = previous[j - 1] + 1
                best = max(best, current[j])
        previous = current
    return best


def shared(claim: str, sentence: str) -> int:
    return len((set(words(claim)) & set(words(sentence))) - COMMON)


def rouge_l(first: str, second: str) -> float:
    left, right = words(first), words(second)
    if not left or not right:
        return 0.0
    row = [0] * (len(right) + 1)
    for a in left:
        diagonal = 0
        for j, b in enumerate(right, 1):
            diagonal, row[j] = row[j], diagonal + 1 if a == b else max(row[j], row[j - 1])
    return 2 * row[-1] / (len(left) + len(right))


def removal(claim: str, sentences: list[str], evidence: list[int]) -> list[int]:
    key = max(evidence, key=lambda i: shared(claim, sentences[i]))
    return [i for i, s in enumerate(sentences) if i == key or rouge_l(s, sentences[key]) > REPEATS]


def nearest(claim: str, sentences: list[str]) -> list[int]:
    size = min(REACH, len(sentences))
    starts = range(len(sentences) - size + 1)
    best = max(starts, key=lambda i: shared(claim, " ".join(sentences[i : i + size])))
    return list(range(best, best + size))


def whole(sentences: list[str]) -> bool:
    return HOLE.search(" ".join(sentences)) is None


def split_claims(text: str) -> list[str]:
    parts: list[str] = []
    for part in SPLIT.split(" ".join(text.split())):
        if parts and SHORTENED.search(parts[-1]):
            parts[-1] += " " + part
        else:
            parts.append(part)
    out = []
    for part in parts:
        claim = generate.one_line(part)
        first = words(part)[:1]
        if claim is None or claim[-1] not in ".!?" or SHORTENED.search(claim) or HOLE.search(claim):
            continue
        if len(claim.split()) >= 6 and first and first[0] not in UNCLEAR:
            out.append(claim)
    return out


def verdict(scores: list[float]) -> int | None:
    if min(scores) >= SUPPORTED:
        return 1
    if max(scores) < UNSUPPORTED:
        return 0
    return None


class Builder:
    def __init__(self, writer: Any, second: Any, small: Any, out: Any) -> None:
        self.writer, self.second, self.small, self.out = writer, second, small, out
        self.lock = threading.Lock()
        self.stats: dict[str, int] = {}

    def count(self, key: str) -> None:
        with self.lock:
            self.stats[key] = self.stats.get(key, 0) + 1

    def judged(self, passage: str, claim: str, expected: int | None) -> tuple[int, list[float]] | None:
        prompt = generate.JUDGE.format(passage=passage, claim=claim)
        scores: list[float] = []
        for judge in (self.writer, self.second):
            score = judge.yes(prompt)
            if score is None:
                return None
            scores.append(round(score, 4))
            label = verdict(scores)
            if label is None or (expected is not None and label != expected):
                return None
        label = verdict(scores)
        return None if label is None else (label, scores)

    def keep(self, base: dict[str, Any], kind: str, passage: str, claim: str, expected: int | None,
             **extra: Any) -> dict[str, Any] | None:
        self.count(f"{kind} tried")
        found = self.judged(passage, claim, expected)
        if found is None:
            return None
        label, scores = found
        item = {**base, "kind": kind, "claim": claim, "label": label, "judges": scores,
                "evidence": None, "removed": [], "swapped": None, **extra}
        if kind == "natural" and label == 1:
            item["evidence"] = self.located(claim, base["sentences"])
        item.pop("sentences")
        with self.lock:
            self.out.write(json.dumps(item) + "\n")
            self.out.flush()
        self.count(f"{kind} {label} kept")
        return item

    def located(self, claim: str, sentences: list[str]) -> list[int] | None:
        near = nearest(claim, sentences)
        score = self.writer.yes(generate.JUDGE.format(passage=" ".join(sentences[i] for i in near), claim=claim))
        return near if score is not None and score >= SUPPORTED else None

    def chain(self, base: dict[str, Any], evidence: list[int], rng: random.Random) -> None:
        sentences = base["sentences"]
        passage = " ".join(sentences)
        listed = "\n".join(f"[{n}] {sentences[i]}" for n, i in enumerate(evidence, 1))
        prompt = CHAIN.format(passage=passage, evidence=listed)
        claim = None
        for _ in range(2):
            written = generate.one_line(self.writer.chat(prompt, 120, 0.7, rng.randrange(1 << 30)))
            if written and longest_copy(written, passage) <= LONGEST_COPY:
                claim = written
                break
            self.count("chain copied or malformed")
        if claim is None or self.keep(base, "chain", passage, claim, 1, evidence=evidence) is None:
            return
        self.deletion(base, claim, evidence)
        self.edit(base, "swap", claim, evidence, rng)
        self.edit(base, rng.choice(("negation", "addition")), claim, evidence, rng)

    def deletion(self, base: dict[str, Any], claim: str, evidence: list[int]) -> None:
        gone = removal(claim, base["sentences"], evidence)
        reduced = " ".join(s for i, s in enumerate(base["sentences"]) if i not in gone)
        self.keep(base, "deletion", reduced, claim, 0, evidence=evidence, removed=gone)

    def edit(self, base: dict[str, Any], family: str, claim: str, evidence: list[int], rng: random.Random) -> None:
        passage = " ".join(base["sentences"])
        for _ in range(2):
            swapped = None
            instruction = generate.EDITS[family]
            if family == "swap":
                options = [k for k in generate.SWAP_WEIGHTS if generate.NUMBER.search(claim) or k in ("entity", "word")]
                swapped = rng.choices(options, [generate.SWAP_WEIGHTS[k] for k in options])[0]
                instruction = instruction.format(target=generate.SWAPS[swapped])
            prompt = generate.EDIT.format(passage=passage, claim=claim, instruction=instruction)
            changed = generate.one_line(self.writer.chat(prompt, 140, 0.7, rng.randrange(1 << 30)))
            if changed and changed.lower() != claim.lower():
                self.keep(base, family, passage, changed, 0, evidence=evidence, swapped=swapped)
                return
            self.count(f"{family} unchanged")

    def natural(self, base: dict[str, Any], rng: random.Random) -> None:
        passage = " ".join(base["sentences"])
        prompt = NATURAL.format(passage=passage, task=rng.choice(TASKS))
        located = []
        for claim in split_claims(self.small.chat(prompt, 260, 0.9, rng.randrange(1 << 30))):
            item = self.keep(base, "natural", passage, claim, None)
            if item is not None and item["evidence"] is not None:
                located.append(item)
                self.deletion(base, claim, item["evidence"])
        if located:
            chosen = rng.choice(located)
            self.edit(base, "swap", chosen["claim"], chosen["evidence"], rng)

    def document(self, at: int, record: dict[str, Any], w: int) -> None:
        sentences = record["windows"][w]
        rng = random.Random(f"{SEED}-{at}-{w}")
        base = {"group": f"{at}-{w}", "at": at, "window": w, "source": record["source"],
                "document": record["document"], "sentences": sentences}
        starts = rng.sample(range(len(sentences) - 3), CHAINS)
        for n, start in enumerate(starts):
            size = rng.randint(2, 4)
            self.chain({**base, "chain": f"{at}-{w}-{n}"}, list(range(start, start + size)), rng)
        self.natural({**base, "chain": None}, rng)


def finished() -> set[str]:
    paths = llama.INPUT.rglob("document-items-*.jsonl")
    return {json.loads(x)["group"] for path in paths for x in path.read_text(encoding="utf-8").splitlines()}


def main() -> None:
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "huggingface_hub[hf_transfer]"], check=True)
    started = time.time()
    binary = llama.build()
    writer = llama.Server(binary, generate.download(generate.GENERATOR), 0, 8080, 12, 32768)
    second = llama.Server(binary, generate.download(generate.SECOND), 1, 8081, 12, 32768)
    small = llama.Server(binary, generate.download(SMALL), 1, 8082, 6, 16384)
    right = generate.JUDGE.format(passage="The meeting was held on Monday.", claim="The meeting was held on Monday.")
    wrong = generate.JUDGE.format(passage="The meeting was held on Monday.", claim="The meeting was held on Friday.")
    checks = [writer.yes(right), second.yes(right), writer.yes(wrong), second.yes(wrong)]
    print("judge sanity", checks, flush=True)
    if None in checks or min(checks[:2]) < 0.5 or max(checks[2:]) >= 0.5:
        raise SystemExit("a judge fails the sanity pair")
    path = next(llama.INPUT.rglob("documents.jsonl"))
    records = [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]
    jobs = [(at, r, w) for at, r in enumerate(records) for w in range(len(r["windows"])) if whole(r["windows"][w])]
    random.Random(SEED).shuffle(jobs)
    jobs = jobs[PART::PARTS][: LIMIT or None]
    before = finished()
    jobs = [job for job in jobs if f"{job[0]}-{job[2]}" not in before]
    print("jobs", len(jobs), "passages done before", len(before), flush=True)
    with open(llama.OUT / f"document-items-{PART}.jsonl", "w", encoding="utf-8") as out:
        builder = Builder(writer, second, small, out)

        def work(job: tuple[int, dict[str, Any], int]) -> None:
            if time.time() - started > BUDGET_HOURS * 3600:
                builder.count("skipped on time budget")
                return
            builder.document(*job)

        with ThreadPoolExecutor(WORKERS) as pool:
            for done, future in enumerate(as_completed([pool.submit(work, job) for job in jobs]), 1):
                if future.exception() is not None:
                    pool.shutdown(wait=False, cancel_futures=True)
                future.result()
                if done % 50 == 0:
                    print(f"{done}/{len(jobs)} {time.time() - started:.0f}s {builder.stats}", flush=True)
    meta = {"stats": builder.stats, "jobs": len(jobs), "part": [PART, PARTS], "seconds": round(time.time() - started),
            "writer": generate.GENERATOR, "second_judge": generate.SECOND, "small_writer": SMALL,
            "llama_cpp": llama.LLAMA_COMMIT}
    (llama.OUT / f"document-items-{PART}-meta.json").write_text(json.dumps(meta, indent=2))
    print(json.dumps(meta), flush=True)


if __name__ == "__main__":
    main()

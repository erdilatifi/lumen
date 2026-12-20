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

SEED = 0
GENERATOR = ("Qwen/Qwen3-8B-GGUF", "7c41481f57cb95916b40956ab2f0b139b296d974", "Qwen3-8B-Q8_0.gguf")
SECOND = ("google/gemma-4-12B-it-qat-q4_0-gguf", "29d097773436b69ff9feafd636ab4cf873786537",
          "gemma-4-12b-it-qat-q4_0.gguf")
SWAPS = {"number": "number or amount", "date": "date or year", "entity": "name of a person, place or organisation",
         "unit": "unit of measurement or currency",
         "word": "key noun, verb or adjective (swap in a closely related word with a different meaning)"}
SWAP_WEIGHTS = {"entity": 0.4, "word": 0.35, "number": 0.1, "date": 0.1, "unit": 0.05}
WORKERS = 32
BUDGET_HOURS = 9.0
NUMBER = re.compile(r"\d+")
RULES = (
    "Output only the sentence, on one line, with no quotes and no explanation."
)
CLAIM = (
    "Passage:\n{passage}\n\nWrite one sentence of at most 45 words that states two or three facts from the "
    "passage in your own words. State only what the passage says: add no cause, order, comparison, quantity or "
    "detail of your own, and keep every hedge such as 'may', 'some' or 'according to'. " + RULES
)
CROSS = (
    "Passage one:\n{first}\n\nPassage two:\n{second}\n\nWrite one sentence of at most 50 words that combines one "
    "fact from passage one with one fact from passage two, using only what they say. " + RULES
)
USES = (
    "Numbered passage:\n{numbered}\n\nClaim: {claim}\n\nList the numbers of every sentence that states or "
    "repeats any fact in the claim. Answer with the numbers only, separated by commas."
)
EDITS = {
    "swap": "Change exactly one {target} in the claim to a different plausible value so "
            "that the claim becomes false according to the passage. Keep every other word.",
    "negation": "Rewrite the claim so that it states the opposite of what the passage says, by negating or "
                "reversing one statement. Keep the other words.",
    "scope": "Make the claim say more than the passage does by changing one quantifier, hedge or scope word to a "
             "stronger one, for example 'some' to 'all', 'may' to 'will', 'usually' to 'always', or 'one of' to "
             "'the only'. Keep every other word.",
    "addition": "Add one short specific detail to the claim that sounds plausible but that the passage does not "
                "state or imply, such as a cause, a date, a place, a purpose or an amount. Keep the rest.",
}
EDIT = "Passage:\n{passage}\n\nClaim: {claim}\n\n{instruction} " + RULES
JUDGE = (
    "Passage:\n{passage}\n\nClaim: {claim}\n\nIs every part of the claim stated by the passage or a direct "
    "consequence of it? Check each name, number, relation, cause, time and qualifier. If any part is missing, "
    "stronger than the passage, or attributed to the wrong thing, answer no. Answer with one word: yes or no."
)


def download(spec: tuple[str, str, str]) -> str:
    from huggingface_hub import hf_hub_download

    return hf_hub_download(spec[0], spec[2], revision=spec[1], local_dir=f"/tmp/{spec[0].split('/')[-1]}")


def one_line(text: str) -> str | None:
    text = text.strip().strip('"').strip()
    return text if 20 <= len(text) <= 400 and "\n" not in text else None


class Builder:
    def __init__(self, writer: llama.Server, second: llama.Server) -> None:
        self.writer, self.second = writer, second
        self.lock = threading.Lock()
        self.handle = open(llama.OUT / "items.jsonl", "w", encoding="utf-8")
        self.stats: dict[str, int] = {}

    def count(self, key: str) -> None:
        with self.lock:
            self.stats[key] = self.stats.get(key, 0) + 1

    def judged(self, kind: str, premise: str, claim: str, label: int) -> list[float] | None:
        self.count(f"{kind} tried")
        prompt = JUDGE.format(passage=premise, claim=claim)
        first = self.writer.yes(prompt)
        if first is None or (first >= 0.5) != bool(label):
            return None
        second = self.second.yes(prompt)
        if second is None or (second >= 0.5) != bool(label):
            return None
        return [round(first, 4), round(second, 4)]

    def keep(self, group: str, record: dict[str, Any], kind: str, premise: str, claim: str, label: int,
             swapped: str | None = None) -> bool:
        scores = self.judged(kind, premise, claim, label)
        if scores is None:
            return False
        item = {"group": group, "source": record["source"], "document": record["document"], "kind": kind,
                "claim": claim, "premise": premise, "label": label, "judges": scores, "swapped": swapped}
        with self.lock:
            self.handle.write(json.dumps(item) + "\n")
            self.handle.flush()
            name = f"swap {swapped}" if swapped else kind
            self.stats[f"{name} kept"] = self.stats.get(f"{name} kept", 0) + 1
        return True

    def window(self, group: str, record: dict[str, Any], sentences: list[str], rng: random.Random) -> None:
        passage = " ".join(sentences)
        claim = one_line(self.writer.chat(CLAIM.format(passage=passage), 120, 0.7, rng.randrange(1 << 30)))
        if claim is None or not self.keep(group, record, "positive", passage, claim, 1):
            return
        numbered = "\n".join(f"[{i}] {s}" for i, s in enumerate(sentences))
        uses = {int(x) for x in NUMBER.findall(self.writer.chat(USES.format(numbered=numbered, claim=claim), 40, 0.0, 0))}
        kept = [s for i, s in enumerate(sentences) if i not in uses]
        if uses and len(kept) >= 3:
            self.keep(group, record, "deletion", " ".join(kept), claim, 0)
        families = ["swap"]
        if rng.random() < 0.7:
            families.append("negation")
        if rng.random() < 0.4:
            families.append(rng.choice(("scope", "addition")))
        for family in families:
            swapped = None
            if family == "swap":
                kinds = [k for k in SWAP_WEIGHTS if NUMBER.search(claim) or k in ("entity", "word")]
                swapped = rng.choices(kinds, [SWAP_WEIGHTS[k] for k in kinds])[0]
            instruction = EDITS[family].format(target=SWAPS[swapped]) if swapped else EDITS[family]
            prompt = EDIT.format(passage=passage, claim=claim, instruction=instruction)
            changed = one_line(self.writer.chat(prompt, 140, 0.7, rng.randrange(1 << 30)))
            if changed and changed.lower() != claim.lower():
                self.keep(group, record, family, passage, changed, 0, swapped)

    def cross(self, group: str, record: dict[str, Any], first: list[str], second: list[str], rng: random.Random) -> None:
        one, two = " ".join(first), " ".join(second)
        claim = one_line(self.writer.chat(CROSS.format(first=one, second=two), 140, 0.7, rng.randrange(1 << 30)))
        if claim is None or not self.keep(group, record, "cross_positive", one + " " + two, claim, 1):
            return
        self.keep(group, record, "cross_missing", rng.choice((one, two)), claim, 0)


def main() -> None:
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "huggingface_hub[hf_transfer]"], check=True)
    started = time.time()
    binary = llama.build()
    writer = llama.Server(binary, download(GENERATOR), 0, 8080, 16, 32768)
    second = llama.Server(binary, download(SECOND), 1, 8081, 16, 32768)
    sanity = JUDGE.format(passage="The meeting was held on Monday.", claim="The meeting was held on Monday.")
    wrong = JUDGE.format(passage="The meeting was held on Monday.", claim="The meeting was held on Friday.")
    checks = [writer.yes(sanity), second.yes(sanity), writer.yes(wrong), second.yes(wrong)]
    print("judge sanity", checks, flush=True)
    if None in checks or min(checks[:2]) < 0.5 or max(checks[2:]) >= 0.5:
        raise SystemExit("a judge fails the sanity pair")
    path = next(llama.INPUT.rglob("documents.jsonl"))
    records = [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]
    jobs: list[tuple[str, dict, list[str], list[str] | None]] = []
    for at, record in enumerate(records):
        for i, sentences in enumerate(record["windows"]):
            jobs.append((f"{at}-{i}", record, sentences, None))
        if len(record["windows"]) >= 2:
            jobs.append((f"{at}-x", record, record["windows"][0], record["windows"][-1]))
    random.Random(SEED).shuffle(jobs)
    print("jobs", len(jobs), flush=True)
    builder = Builder(writer, second)

    def work(job: tuple[str, dict, list[str], list[str] | None]) -> None:
        group, record, first, other = job
        if time.time() - started > BUDGET_HOURS * 3600:
            builder.count("skipped on time budget")
            return
        rng = random.Random(f"{SEED}-{group}")
        if other is None:
            builder.window(group, record, first, rng)
        else:
            builder.cross(group, record, first, other, rng)

    with ThreadPoolExecutor(WORKERS) as pool:
        done = 0
        for future in as_completed([pool.submit(work, job) for job in jobs]):
            future.result()
            done += 1
            if done % 500 == 0:
                print(f"{done}/{len(jobs)} {time.time() - started:.0f}s {builder.stats}", flush=True)
    builder.handle.close()
    meta = {"stats": builder.stats, "jobs": len(jobs), "seconds": round(time.time() - started),
            "generator": GENERATOR, "second_judge": SECOND, "llama_cpp": llama.LLAMA_COMMIT}
    (llama.OUT / "generate-meta.json").write_text(json.dumps(meta, indent=2))
    print(json.dumps(meta), flush=True)


if __name__ == "__main__":
    main()

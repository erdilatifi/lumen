import bz2
import json
import random
import re
import shutil
import subprocess
import time
import urllib.request
from pathlib import Path
from typing import Any
from xml.etree import ElementTree

from negatives import content, delete_edge, swap_value

SEED = 0
GENERATOR = "Qwen/Qwen3-8B"
REPOS = {
    "rust-book": ("https://github.com/rust-lang/book", "src"),
    "rust-reference": ("https://github.com/rust-lang/reference", "src"),
    "rmcp": ("https://github.com/modelcontextprotocol/rust-sdk", "."),
}
WIKINEWS = "https://dumps.wikimedia.org/enwikinews/latest/enwikinews-latest-pages-articles.xml.bz2"
CODE_WINDOWS = 1500
NEWS_WINDOWS = 2500
CHAINS = 2
BATCH = 24
SENTENCE = re.compile(r"(?<=[.!?])\s+(?=[A-Z\"'`(])")
TERM = re.compile(r"\d[\d,.]*\d|\d|(?<=[^.!?\s] )[A-Z][A-Za-z0-9_]+")


def sentences(text: str) -> list[str]:
    return [s.strip() for s in SENTENCE.split(" ".join(text.split())) if 30 <= len(s.strip()) <= 400]


def markdown_blocks(text: str) -> list[str]:
    text = re.sub(r"```.*?```|~~~.*?~~~|<!--.*?-->", "\n\n", text, flags=re.S)
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)|\[([^\]]*)\]\[[^\]]*\]", lambda m: m.group(1) or m.group(2) or "", text)
    blocks = []
    for part in re.split(r"\n#{1,6} [^\n]*", "\n" + text):
        lines = [x for x in part.splitlines() if not re.match(r"\s*(\||<|\[[^\]]*\]:|r\[)", x)]
        blocks.append(re.sub(r"[*_>`]", "", " ".join(lines)))
    return blocks


def windows(blocks: list[str], rng: random.Random) -> list[list[str]]:
    out = []
    for block in blocks:
        parts = sentences(block)
        while len(parts) >= 6:
            size = rng.randint(6, 12)
            out.append(parts[:size])
            parts = parts[size:]
    return out


def clone(url: str, name: str, attempts: int = 3) -> None:
    for attempt in range(1, attempts + 1):
        done = subprocess.run(["git", "clone", "-q", "--depth", "1", url, name])
        if done.returncode == 0:
            return
        if attempt == attempts:
            raise subprocess.CalledProcessError(done.returncode, done.args)
        shutil.rmtree(name, ignore_errors=True)
        time.sleep(10 * attempt)


def code_corpus(rng: random.Random) -> list[dict[str, Any]]:
    out = []
    for name, (url, folder) in REPOS.items():
        clone(url, name)
        commit = subprocess.run(["git", "-C", name, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
        print(name, commit, flush=True)
        for path in sorted((Path(name) / folder).rglob("*.md")):
            for window in windows(markdown_blocks(path.read_text(encoding="utf-8", errors="ignore")), rng):
                out.append(
                    {"source": name, "document": f"{name}/{path.relative_to(name).as_posix()}", "window": window}
                )
    rng.shuffle(out)
    return out[:CODE_WINDOWS]


def news_corpus(rng: random.Random) -> list[dict[str, Any]]:
    import mwparserfromhell

    request = urllib.request.Request(WIKINEWS, headers={"User-Agent": "training-data-builder"})
    with urllib.request.urlopen(request) as response:
        Path("wikinews.xml.bz2").write_bytes(response.read())
        print("wikinews dump", response.headers.get("Last-Modified"), flush=True)
    pages = []
    with bz2.open("wikinews.xml.bz2") as handle:
        for _, node in ElementTree.iterparse(handle):
            if node.tag.rsplit("}", 1)[-1] != "page":
                continue
            fields = {child.tag.rsplit("}", 1)[-1]: child for child in node.iter()}
            text = fields["text"].text or ""
            if fields["ns"].text == "0" and re.search(r"\{\{\s*publish\s*\}\}", text, re.I) and len(text) > 1500:
                pages.append((fields["title"].text, text))
            node.clear()
    rng.shuffle(pages)
    out: list[dict[str, Any]] = []
    for title, text in pages:
        body = re.split(r"\n==", text)[0]
        body = re.sub(r"\[\[(File|Image|Category):[^\n]*", "", body, flags=re.I)
        plain = mwparserfromhell.parse(body).strip_code()
        found = windows([plain], rng)
        if found:
            out.append({"source": "wikinews", "document": f"wikinews/{title}", "window": found[0]})
        if len(out) == NEWS_WINDOWS:
            break
    return out


class Model:
    def __init__(self) -> None:
        import torch
        from huggingface_hub import model_info
        from transformers import AutoModelForCausalLM, AutoTokenizer

        revision = model_info(GENERATOR).sha
        print("generator", GENERATOR, revision, flush=True)
        self.torch = torch
        self.tokenizer = AutoTokenizer.from_pretrained(GENERATOR, revision=revision, padding_side="left")
        self.model = AutoModelForCausalLM.from_pretrained(
            GENERATOR, revision=revision, torch_dtype=torch.float16, device_map="auto", attn_implementation="sdpa"
        ).eval()

    def ask(self, prompts: list[str], limit: int) -> list[str]:
        out = [""] * len(prompts)
        order = sorted(range(len(prompts)), key=lambda i: len(prompts[i]))
        for start in range(0, len(order), BATCH):
            ids = order[start : start + BATCH]
            texts = [
                self.tokenizer.apply_chat_template(
                    [{"role": "user", "content": prompts[i]}],
                    tokenize=False,
                    add_generation_prompt=True,
                    enable_thinking=False,
                )
                for i in ids
            ]
            batch = self.tokenizer(texts, return_tensors="pt", padding=True).to(self.model.device)
            with self.torch.inference_mode():
                made = self.model.generate(
                    **batch, max_new_tokens=limit, do_sample=False, pad_token_id=self.tokenizer.eos_token_id
                )
            for i, row in zip(ids, made, strict=True):
                out[i] = self.tokenizer.decode(row[batch["input_ids"].shape[1] :], skip_special_tokens=True).strip()
            if start % (BATCH * 25) == 0:
                print(f"  {start} of {len(order)}", flush=True)
        return out


def numbered(window: list[str]) -> str:
    return "\n".join(f"[{i}] {s}" for i, s in enumerate(window))


def extract_prompt(window: list[str]) -> str:
    return (
        "List the factual statements in the numbered sentences below. Write one line per fact in the form\n"
        "number | subject | relation | object\n"
        "where number is the sentence that states the fact. Resolve pronouns to names. Output only the lines.\n\n"
        + numbered(window)
    )


def parse_facts(text: str, size: int) -> list[tuple[int, str, str, str]]:
    out = []
    for line in text.splitlines():
        parts = [p.strip() for p in line.strip().strip("|").split("|")]
        if len(parts) == 4 and (found := re.search(r"\d+", parts[0])) and int(found.group()) < size and all(parts[1:]):
            out.append((int(found.group()), parts[1], parts[2], parts[3]))
    return out


def chains(facts: list[tuple[int, str, str, str]], rng: random.Random) -> list[list[tuple[int, str, str, str]]]:
    out: list[list[tuple[int, str, str, str]]] = []
    used: set[frozenset[int]] = set()
    starts = list(facts)
    rng.shuffle(starts)
    for first in starts:
        chain = [first]
        want = rng.randint(2, 4)
        while len(chain) < want:
            terms = set().union(*(content(f[1]) | content(f[3]) for f in chain))
            taken = {f[0] for f in chain}
            linked = [f for f in facts if f[0] not in taken and terms & (content(f[1]) | content(f[3]))]
            if not linked:
                break
            chain.append(rng.choice(linked))
        key = frozenset(f[0] for f in chain)
        if len(chain) >= 2 and key not in used:
            used.add(key)
            out.append(chain)
        if len(out) == CHAINS:
            break
    return out


def claim_prompt(window: list[str], chain: list[tuple[int, str, str, str]]) -> str:
    facts = "\n".join(f"- {s} | {r} | {o} (from sentence {i})" for i, s, r, o in chain)
    return (
        "Passage:\n" + numbered(window) + "\n\nFacts taken from the passage:\n" + facts + "\n\n"
        "Write one sentence of at most 45 words that states all of these facts in your own words. "
        "State only what the passage says: add no cause, order, comparison, quantity or detail of your own, "
        "and keep every hedge such as 'may', 'some' or 'according to'. Output only the sentence."
    )


def verify_prompt(window: list[str], claim: str) -> str:
    return (
        "Passage:\n" + " ".join(window) + "\n\nClaim: " + claim + "\n\n"
        "Is every part of the claim stated by the passage or a direct consequence of it? "
        "Check each name, number, relation, cause, time and qualifier. If any part is missing, stronger than "
        "the passage, or attributed to the wrong thing, answer no. Answer with one word: yes or no."
    )


def grounded(claim: str, window: list[str]) -> bool:
    text = " ".join(window).lower()
    return all(t.lower().rstrip("s") in text for t in TERM.findall(claim))


def main() -> None:
    rng = random.Random(SEED)
    corpus = code_corpus(rng) + news_corpus(rng)
    print("windows", len(corpus), flush=True)
    model = Model()
    extracted = model.ask([extract_prompt(c["window"]) for c in corpus], 700)
    jobs = [
        (c, chain)
        for c, text in zip(corpus, extracted, strict=True)
        for chain in chains(parse_facts(text, len(c["window"])), rng)
    ]
    print("chains", len(jobs), flush=True)
    claims = model.ask([claim_prompt(c["window"], chain) for c, chain in jobs], 120)
    jobs = [
        (c, chain, claim.strip().strip('"'))
        for (c, chain), claim in zip(jobs, claims, strict=True)
        if 20 <= len(claim) <= 400 and "\n" not in claim and grounded(claim, c["window"])
    ]
    verdicts = model.ask([verify_prompt(c["window"], claim) for c, _, claim in jobs], 4)
    jobs = [job for job, v in zip(jobs, verdicts, strict=True) if v.lower().startswith("yes")]
    print("positives", len(jobs), flush=True)
    items: list[dict[str, Any]] = []
    deleted: list[dict[str, Any]] = []
    for group, (c, chain, claim) in enumerate(jobs):
        base = {"group": group, "source": c["source"], "document": c["document"], "claim": claim}
        items.append({**base, "kind": "positive", "premise": " ".join(c["window"]), "label": 1})
        kept = delete_edge(c["window"], {rng.choice(chain)[0]})
        if kept:
            deleted.append({**base, "kind": "deletion", "window": kept})
        swapped = swap_value(claim, c["window"])
        if swapped:
            items.append({**base, "claim": swapped, "kind": "swap", "premise": " ".join(c["window"]), "label": 0})
    still = model.ask([verify_prompt(d["window"], d["claim"]) for d in deleted], 4)
    for d, v in zip(deleted, still, strict=True):
        if v.lower().startswith("no"):
            window = d.pop("window")
            items.append({**d, "premise": " ".join(window), "label": 0})
    with open("items.jsonl", "w", encoding="utf-8") as handle:
        for item in items:
            handle.write(json.dumps(item) + "\n")
    counts: dict[str, int] = {}
    for item in items:
        counts[item["kind"]] = counts.get(item["kind"], 0) + 1
    print("items", len(items), counts, flush=True)
    for name in (*REPOS, "wikinews.xml.bz2"):
        subprocess.run(["rm", "-rf", name], check=True)


if __name__ == "__main__":
    main()

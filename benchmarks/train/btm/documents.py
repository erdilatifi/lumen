import bz2
import hashlib
import io
import json
import random
import re
import subprocess
import sys
import urllib.request
import zipfile
from collections.abc import Callable, Iterable, Iterator
from pathlib import Path
from typing import Any
from xml.etree import ElementTree

SEED = 0
GRAM = 8
WIKIPEDIA = ("wikimedia/wikipedia", "b04c8d1ceb2f5cd4588862100d08de323dccfbaa")
GUTENBERG = ("manu/project_gutenberg", "164853d214065df26a630ee1ab91a0c39e461caf")
WIKINEWS = "https://dumps.wikimedia.org/enwikinews/latest/enwikinews-latest-pages-articles.xml.bz2"
WICE = "https://raw.githubusercontent.com/ryokamoi/wice/main/data/entailment_retrieval/claim/{split}.jsonl"
FEDERAL = "https://www.govinfo.gov/bulkdata/FR/2024/{month:02d}/FR-2024-{month:02d}.zip"
QUOTA = {"wikipedia": 5000, "wikinews": 2000, "gutenberg": 2000, "federal": 2000}
WINDOWS_PER_DOCUMENT = 3
BOOK_WINDOWS = 3
AGENT = "training-data-builder"
SENTENCE = re.compile(r"(?<=[.!?])\s+(?=[A-Z\"'`(])")
WORD = re.compile(r"[a-z0-9]+")
OUT = Path("/kaggle/working")
INPUT = Path("/kaggle/input")


def fetch(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": AGENT})
    with urllib.request.urlopen(request, timeout=600) as response:
        return response.read()


def shingles(text: str) -> Iterator[int]:
    words = WORD.findall(text.lower())
    for i in range(len(words) - GRAM + 1):
        yield int.from_bytes(hashlib.blake2b(" ".join(words[i : i + GRAM]).encode(), digest_size=8).digest(), "big")


def sentences(text: str) -> list[str]:
    return [s.strip() for s in SENTENCE.split(" ".join(text.split())) if 30 <= len(s.strip()) <= 400]


def windows(blocks: Iterable[str], rng: random.Random, limit: int) -> list[list[str]]:
    out = []
    for block in blocks:
        parts = sentences(block)
        while len(parts) >= 6:
            size = rng.randint(6, 12)
            out.append(parts[:size])
            parts = parts[size:]
    if len(out) <= limit:
        return out
    return [out[i] for i in sorted(rng.sample(range(len(out)), limit))]


Cut = Callable[[Iterable[str], random.Random, int], list[list[str]]]


class Filter:
    def __init__(self) -> None:
        import pandas

        self.banned: set[int] = set()
        frame = pandas.concat(pandas.read_parquet(p) for p in sorted(INPUT.rglob("aggrefact-text-*.parquet")))
        if set(frame.columns) != {"doc", "claim"}:
            raise SystemExit(f"unexpected columns {list(frame.columns)}")
        for text in (*frame["doc"], *frame["claim"]):
            self.banned.update(shingles(text))
        print("aggrefact rows", len(frame), "shingles", len(self.banned), flush=True)
        self.titles: set[str] = set()
        for split in ("train", "dev", "test"):
            for line in fetch(WICE.format(split=split)).decode("utf-8").splitlines():
                self.titles.add(json.loads(line)["meta"]["claim_title"].strip().lower())
        print("wice titles", len(self.titles), flush=True)
        self.seen = {"documents": 0, "overlap": 0, "title": 0}

    def clean(self, text: str) -> bool:
        self.seen["documents"] += 1
        if any(h in self.banned for h in shingles(text)):
            self.seen["overlap"] += 1
            return False
        return True


def wikipedia(check: Filter, rng: random.Random, cut: Cut) -> Iterator[dict[str, Any]]:
    import pandas
    from huggingface_hub import hf_hub_download

    repo, revision = WIKIPEDIA
    for shard in rng.sample(range(41), 4):
        path = hf_hub_download(repo, f"20231101.en/train-{shard:05d}-of-00041.parquet", repo_type="dataset",
                               revision=revision)
        frame = pandas.read_parquet(path, columns=["title", "text"])
        for row in frame.iloc[rng.sample(range(len(frame)), len(frame))].itertuples():
            if len(row.text) < 1500:
                continue
            if row.title.strip().lower() in check.titles:
                check.seen["title"] += 1
                continue
            if not check.clean(row.title + " " + row.text):
                continue
            found = cut([b for b in row.text.split("\n\n") if len(b) > 200], rng, WINDOWS_PER_DOCUMENT)
            if found:
                yield {"source": "wikipedia", "document": row.title, "windows": found}


def wikinews(check: Filter, rng: random.Random, cut: Cut) -> Iterator[dict[str, Any]]:
    import mwparserfromhell

    Path("/tmp/wikinews.xml.bz2").write_bytes(fetch(WIKINEWS))
    pages = []
    with bz2.open("/tmp/wikinews.xml.bz2") as handle:
        for _, node in ElementTree.iterparse(handle):
            if node.tag.rsplit("}", 1)[-1] != "page":
                continue
            fields = {child.tag.rsplit("}", 1)[-1]: child for child in node.iter()}
            text = fields["text"].text or ""
            if fields["ns"].text == "0" and re.search(r"\{\{\s*publish\s*\}\}", text, re.I) and len(text) > 1500:
                pages.append((fields["title"].text, text))
            node.clear()
    rng.shuffle(pages)
    for title, text in pages:
        body = re.split(r"\n==", text)[0]
        body = re.sub(r"\[\[(File|Image|Category):[^\n]*", "", body, flags=re.I)
        plain = mwparserfromhell.parse(body).strip_code()
        if not check.clean(title + " " + plain):
            continue
        found = cut([plain], rng, WINDOWS_PER_DOCUMENT)
        if found:
            yield {"source": "wikinews", "document": title, "windows": found}


def gutenberg(check: Filter, rng: random.Random, cut: Cut) -> Iterator[dict[str, Any]]:
    import pandas
    from huggingface_hub import hf_hub_download, list_repo_files

    repo, revision = GUTENBERG
    shards = sorted(f for f in list_repo_files(repo, repo_type="dataset", revision=revision)
                    if f.startswith("data/en-"))
    for name in rng.sample(shards, 6):
        frame = pandas.read_parquet(hf_hub_download(repo, name, repo_type="dataset", revision=revision))
        for row in frame.iloc[rng.sample(range(len(frame)), len(frame))].itertuples():
            start = re.search(r"\*\*\* ?START OF [^\n]*\*\*\*", row.text)
            end = re.search(r"\*\*\* ?END OF [^\n]*\*\*\*", row.text)
            if not start or not end or re.search(r"COPYRIGHTED|copyrighted Project Gutenberg", row.text[:4000]):
                continue
            body = row.text[start.end() : end.start()]
            body = body[len(body) // 10 : -len(body) // 10 or None]
            blocks = [b for b in body.split("\n\n")
                      if len(b) > 300 and "gutenberg" not in b.lower() and "[Illustration" not in b]
            if not blocks or not check.clean(body):
                continue
            found = cut(blocks, rng, BOOK_WINDOWS)
            if found:
                yield {"source": "gutenberg", "document": str(row.id), "windows": found}


def federal(check: Filter, rng: random.Random, cut: Cut) -> Iterator[dict[str, Any]]:
    entries: list[tuple[str, str]] = []
    for month in rng.sample(range(1, 13), 4):
        archive = zipfile.ZipFile(io.BytesIO(fetch(FEDERAL.format(month=month))))
        for name in archive.namelist():
            root = ElementTree.fromstring(archive.read(name))
            for node in root.iter():
                if node.tag not in ("RULE", "PRORULE", "NOTICE"):
                    continue
                paragraphs = [" ".join("".join(p.itertext()).split()) for p in node.iter("P")]
                body = "\n\n".join(p for p in paragraphs if len(p) > 200)
                number = node.findtext(".//FRDOC") or f"{name}-{len(entries)}"
                if len(body) > 1500:
                    entries.append((number.strip(), body))
    rng.shuffle(entries)
    for number, body in entries:
        if not check.clean(body):
            continue
        found = cut(body.split("\n\n"), rng, WINDOWS_PER_DOCUMENT)
        if found:
            yield {"source": "federal", "document": number, "windows": found}


def collect(cut: Cut) -> None:
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "mwparserfromhell"], check=True)
    check = Filter()
    makers = {"wikipedia": wikipedia, "wikinews": wikinews, "gutenberg": gutenberg, "federal": federal}
    counts: dict[str, int] = {}
    with (OUT / "documents.jsonl").open("w", encoding="utf-8") as handle:
        for name, make in makers.items():
            used = 0
            for record in make(check, random.Random(f"{SEED}-{name}"), cut):
                record["windows"] = record["windows"][: QUOTA[name] - used]
                handle.write(json.dumps(record) + "\n")
                used += len(record["windows"])
                if used >= QUOTA[name]:
                    break
            counts[name] = used
            print(name, used, check.seen, flush=True)
    (OUT / "documents-meta.json").write_text(json.dumps({"windows": counts, "filter": check.seen}))


def main() -> None:
    collect(windows)


if __name__ == "__main__":
    main()

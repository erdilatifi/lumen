import html
import re
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab.client import Lumen

CUTOFFS = (1, 5, 10)
FENCE = re.compile(r"^(```|~~~)")
HEADING = re.compile(r"^(#{1,6})\s+(.*)$")
BULLET = re.compile(r"^\s*(?:[*+-]|(\d+\.))\s+(.*)$")
REFERENCE = re.compile(r"^\[[^\]]+\]:\s")
INLINE = (
    (re.compile(r"`([^`]+)`"), r"<code>\1</code>"),
    (re.compile(r"\*\*([^*]+)\*\*"), r"<strong>\1</strong>"),
    (re.compile(r"(?<![\w*])[*_]([^*_\n]+)[*_](?![\w*])"), r"<em>\1</em>"),
    (re.compile(r"\[([^\]]+)\]\(([^)\s]+)\)"), r'<a href="\2">\1</a>'),
    (re.compile(r"\[([^\]]+)\]\[[^\]]*\]"), r'<a href="#">\1</a>'),
)
ENTITY = re.compile(r"&(?:#\d+|#x[0-9a-fA-F]+|[a-zA-Z]+);")
MARKUP = re.compile(r"<[^>]*>")


def inline(text: str) -> str:
    out = html.escape(text, quote=False)
    for pattern, replacement in INLINE:
        out = pattern.sub(replacement, out)
    return out


def blocks(markdown: str) -> Iterator[str]:
    lines = markdown.replace("\r\n", "\n").split("\n")
    i = 0
    while i < len(lines):
        line = lines[i]
        if FENCE.match(line):
            body = []
            i += 1
            while i < len(lines) and not FENCE.match(lines[i]):
                body.append(lines[i])
                i += 1
            yield f'<pre><code class="language-rust">{html.escape(chr(10).join(body), quote=False)}</code></pre>'
            i += 1
        elif m := HEADING.match(line):
            level = len(m.group(1))
            yield f"<h{level}>{inline(m.group(2))}</h{level}>"
            i += 1
        elif BULLET.match(line):
            items = []
            while i < len(lines) and lines[i].strip():
                if b := BULLET.match(lines[i]):
                    items.append(f"{b.group(1)} {b.group(2)}" if b.group(1) else b.group(2))
                elif items:
                    items[-1] += " " + lines[i].strip()
                i += 1
            yield "<ul>" + "".join(f"<li>{inline(item)}</li>" for item in items) + "</ul>"
        elif line.strip() and not REFERENCE.match(line) and not line.lstrip().startswith("<"):
            para = []
            while (
                i < len(lines)
                and lines[i].strip()
                and not (FENCE.match(lines[i]) or HEADING.match(lines[i]) or BULLET.match(lines[i]))
            ):
                para.append(lines[i].strip())
                i += 1
            tag = "blockquote" if para[0].startswith(">") else "p"
            text = " ".join(p.lstrip("> ") for p in para)
            yield f"<{tag}>{inline(text)}</{tag}>"
        else:
            i += 1


COOKIE_NOTICE = "This site stores your theme choice in local storage. Accept"


def page(title: str, markdown: str, chapters: list[tuple[str, str]], at: int, main: bool) -> str:
    toc = "".join(
        f'<li class="chapter-item"><a href="{href}"{" class=active" if n == at else ""}>{name}</a></li>'
        for n, (name, href) in enumerate(chapters)
    )
    prev_link = f'<a rel="prev" href="{chapters[at - 1][1]}">Previous chapter</a>' if at else ""
    next_link = f'<a rel="next" href="{chapters[at + 1][1]}">Next chapter</a>' if at + 1 < len(chapters) else ""
    body = "\n".join(blocks(markdown))
    open_tag, close_tag = ("<main>", "</main>") if main else ('<div id="content" class="content">', "</div>")
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{html.escape(title)} - The Rust Programming Language</title>
<style>.sidebar {{ width: 300px; }} .hidden-print {{ display: none; }}</style>
<script>var pathToRoot = "./"; window.playgroundCopyable = true; document.documentElement.classList.add("js");</script>
</head>
<body>
<div id="cookie-banner" class="banner" style="display:none">{COOKIE_NOTICE}</div>
<nav id="sidebar" class="sidebar" aria-label="Table of contents"><ol class="chapter">{toc}</ol></nav>
<div id="menu-bar" class="menu-bar" role="banner">
<button aria-label="Toggle Table of Contents">Menu</button>
<button aria-label="Change theme">Theme</button>
<input type="search" id="searchbar" placeholder="Search this book ..." role="search">
<h1 class="menu-title">The Rust Programming Language</h1>
<a href="print.html" title="Print this book">Print</a>
</div>
{open_tag}
{body}
{close_tag}
<nav class="nav-wrapper" aria-label="Page navigation">{prev_link} {next_link}</nav>
<footer>Edit this page on the project repository. Licensed under MIT or Apache 2.0.</footer>
<script src="elasticlunr.min.js"></script>
<script>window.search = window.search || {{}}; window.search.index = {{"doc_urls": [], "index": {{}}}};</script>
</body>
</html>
"""


@dataclass(frozen=True)
class Corpus:
    key: str
    label: str
    suffix: str
    markup: bool


CORPORA = (
    Corpus("markdown", "Markdown source", "md", False),
    Corpus("html-main", "HTML with <main>, cleaner on", "html", False),
    Corpus("html-body", "HTML without <main>, cleaner on", "html", False),
    Corpus("raw", "HTML with <main>, cleaner off", "txt", True),
)


def write_site(sources: list[tuple[str, str, str]], out: Path) -> dict[str, Path]:
    folders = {c.key: out / c.key for c in CORPORA}
    for folder in folders.values():
        folder.mkdir(parents=True, exist_ok=True)
    chapters = [(heading, f"{name}.html") for name, heading, _ in sources]
    for at, (name, heading, markdown) in enumerate(sources):
        texts = {
            "markdown": markdown,
            "html-main": page(heading, markdown, chapters, at, main=True),
            "html-body": page(heading, markdown, chapters, at, main=False),
        }
        texts["raw"] = texts["html-main"]
        for c in CORPORA:
            (folders[c.key] / f"{name}.{c.suffix}").write_text(texts[c.key], encoding="utf-8", newline="\n")
    return folders


def letters(text: str, skip_markup: bool) -> tuple[str, list[int]]:
    kept: list[str] = []
    where: list[int] = []
    i = 0
    while i < len(text):
        if skip_markup and text[i] == "<" and (m := MARKUP.match(text, i)):
            i = m.end()
            continue
        if skip_markup and text[i] == "&" and (m := ENTITY.match(text, i)):
            decoded = html.unescape(m.group(0))
            for ch in decoded:
                if ch.isalnum():
                    kept.append(ch.lower())
                    where.append(i)
            i = m.end()
            continue
        if text[i].isalnum():
            kept.append(text[i].lower())
            where.append(i)
        i += 1
    return "".join(kept), where


def needle(fragment: str, corpus: Corpus) -> str:
    rendered = fragment if corpus.key == "markdown" else "\n".join(blocks(fragment))
    return letters(rendered, skip_markup=corpus.key != "markdown")[0]


def locate(wanted: str, indexed: tuple[str, list[int]]) -> tuple[int, int] | None:
    hay, where = indexed
    at = hay.find(wanted) if wanted else -1
    if at < 0:
        return None
    return where[at], where[at + len(wanted) - 1] + 1


def overlaps(hit: dict[str, Any], gold: dict[str, Any]) -> bool:
    chunk = hit["chunk"]
    return bool(
        chunk["document_id"] == gold["document_id"] and chunk["start"] < gold["end"] and chunk["end"] > gold["start"]
    )


def judge(hits: list[dict[str, Any]], gold: list[dict[str, Any]]) -> dict[str, Any]:
    ranks = [i for i, h in enumerate(hits) if any(overlaps(h, g) for g in gold)]
    first = ranks[0] if ranks else None
    row: dict[str, Any] = {f"recall@{k}": first is not None and first < k for k in CUTOFFS}
    row["rr"] = 1.0 / (first + 1) if first is not None else 0.0
    return row


def table(groups: dict[str, list[dict[str, Any]]]) -> str:
    head = ("Corpus", "Questions", *(f"Recall@{k}" for k in CUTOFFS), "MRR@10")
    lines = ["| " + " | ".join(head) + " |", "|" + " --- |" * len(head)]
    for name, rows in groups.items():
        n = len(rows)
        cells = [f"{sum(r[f'recall@{k}'] for r in rows) / n:.1%}" for k in CUTOFFS]
        mrr = sum(r["rr"] for r in rows) / n
        lines.append(f"| {name} | {n} | " + " | ".join(cells) + f" | {mrr:.3f} |")
    return "\n".join(lines)


def stem(uri: str) -> str:
    return uri.replace("\\", "/").rsplit("/", 1)[-1].rsplit(".", 1)[0]


def title(markdown: str, fallback: str) -> str:
    return next((m.group(2) for line in markdown.splitlines() if (m := HEADING.match(line))), fallback)


def indexed(client: Lumen, collection: str, corpus: Corpus) -> dict[str, tuple[str, tuple[str, list[int]]]]:
    out = {}
    for d in client.get(f"/v1/collections/{collection}/documents"):
        text = client.get(f"/v1/documents/{d['id']}")["text"]
        out[stem(d["uri"])] = (d["id"], letters(text, corpus.markup))
    return out


def place(
    fragments: list[tuple[str, str]], corpus: Corpus, docs: dict[str, tuple[str, tuple[str, list[int]]]]
) -> list[dict[str, Any]]:
    spans = []
    for name, fragment in fragments:
        found = locate(needle(fragment, corpus), docs[name][1]) if name in docs else None
        if found:
            spans.append({"document_id": docs[name][0], "start": found[0], "end": found[1]})
    return spans

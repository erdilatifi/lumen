import re
from dataclasses import dataclass
from pathlib import Path

LABEL_TYPES = (
    "synthetic-retrieval-labelled",
    "human-labelled",
    "model-judged",
    "constructed",
    "measured",
    "simulated",
)
EXEMPT = ("Rust 1.92", "Python 3.13", "Node 20", "Apache-2.0")
CLAIM_SECTIONS = ("What it checks", "Assurance presets", "Limits")
FREE_SECTIONS = ("Licence",)

FENCE = re.compile(r"^(```|~~~)")
TABLE_RULE = re.compile(r"\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)*\|?")
ITEM = re.compile(r"(?:[-*+]|\d+[.)])\s+(.*)")
CODE = re.compile(r"`[^`]*`")
AUTOLINK = re.compile(r"<[a-z]+://[^>\s]+>")
LINK = re.compile(r"!?\[([^\]]*)\]\(([^)\s]+)\)")
LEDGER_TARGET = re.compile(r"(?:\.\./)*(?:docs/)?claims-ledger\.md#claim-(\d+)")
NUMBER = re.compile(r"(?<![\w./@])\d+(?:[.,]\d+)*(?![\w@])")
ANY_NUMBER = re.compile(r"\d+(?:[.,]\d+)*")
ROW = re.compile(r'^\| <a id="claim-(\d+)"></a>\d+ \|')
TEST_PATH = re.compile(r"(^|/)tests?/|(^|/)test_[^/]+$|_test\.\w+$|\.test\.\w+$")


@dataclass(frozen=True)
class Block:
    line: int
    section: str
    kind: str
    text: str


@dataclass(frozen=True)
class Row:
    numbers: frozenset[str]
    label_types: frozenset[str]


def blocks(markdown: str) -> list[Block]:
    lines = markdown.splitlines()
    out: list[Block] = []
    section = ""
    fenced = False
    current: list[str] = []
    start = 0
    kind = "paragraph"

    def flush() -> None:
        if current:
            out.append(Block(start, section, kind, " ".join(current)))
            current.clear()

    for number, line in enumerate(lines, 1):
        stripped = line.strip()
        if FENCE.match(stripped):
            flush()
            fenced = not fenced
            continue
        if fenced:
            continue
        if not stripped or stripped.startswith("<"):
            flush()
            continue
        if stripped.startswith("#"):
            flush()
            section = stripped.lstrip("#").strip()
            continue
        if stripped.startswith("|"):
            flush()
            is_header = number < len(lines) and TABLE_RULE.fullmatch(lines[number].strip())
            if not TABLE_RULE.fullmatch(stripped) and not is_header:
                out.append(Block(number, section, "row", stripped))
            continue
        item = ITEM.match(stripped)
        if item:
            flush()
            start, kind = number, "item"
            current.append(item.group(1))
            continue
        if not current:
            start, kind = number, "paragraph"
        current.append(stripped)
    flush()
    return out


def normalise(number: str) -> str:
    return number.replace(",", "")


def numbers(text: str) -> list[str]:
    text = CODE.sub(" ", text)
    text = AUTOLINK.sub(" ", text)
    text = LINK.sub(lambda m: " " if LEDGER_TARGET.fullmatch(m.group(2)) else m.group(1), text)
    for exempt in EXEMPT:
        text = text.replace(exempt, " ")
    return [normalise(n) for n in NUMBER.findall(text)]


def links(text: str) -> list[str]:
    return [m.group(2) for m in LINK.finditer(CODE.sub(" ", text))]


def ledger_rows(ledger: str) -> dict[int, Row]:
    rows: dict[int, Row] = {}
    for line in ledger.splitlines():
        match = ROW.match(line)
        if not match:
            continue
        cells = line.split(" | ")
        label = cells[3].lower() if len(cells) > 3 else ""
        rows[int(match.group(1))] = Row(
            frozenset(normalise(n) for n in ANY_NUMBER.findall(line)),
            frozenset(t for t in LABEL_TYPES if t in label),
        )
    return rows


def is_local(target: str) -> bool:
    return not re.match(r"[a-z]+:|#|//", target)


def broken_links(markdown: str, base: Path, root: Path) -> list[str]:
    found: list[str] = []
    for block in blocks(markdown):
        for target in links(block.text):
            if not is_local(target):
                continue
            path = target.split("#", 1)[0]
            resolved = (root / path) if path.startswith("/") else (base / path)
            if path and not resolved.exists():
                found.append(f"{block.line}: link target {target} does not exist")
    return found


def check(readme: str, ledger: str, root: Path, base: Path | None = None) -> list[str]:
    rows = ledger_rows(ledger)
    found = broken_links(readme, base or root, root)
    for block in blocks(readme):
        if block.section in FREE_SECTIONS:
            continue
        targets = links(block.text)
        cited = [int(m.group(1)) for t in targets if (m := LEDGER_TARGET.fullmatch(t))]
        tests = [t for t in targets if is_local(t) and TEST_PATH.search(t.split("#", 1)[0])]
        values = numbers(block.text)
        missing = [n for n in cited if n not in rows]
        found += [f"{block.line}: claim {n} is not a ledger row" for n in missing]
        needs_link = bool(values) or (block.section in CLAIM_SECTIONS and block.kind != "paragraph")
        if needs_link and not cited and not tests:
            found.append(f"{block.line}: no ledger row or test link")
            continue
        known = [rows[n] for n in cited if n in rows]
        if not known:
            continue
        stated = set().union(*(r.numbers for r in known))
        found += [f"{block.line}: {v} is not in claim {', '.join(map(str, cited))}" for v in values if v not in stated]
        types = set().union(*(r.label_types for r in known))
        if not any(t in block.text.lower() for t in types):
            found.append(f"{block.line}: names none of the label types {sorted(types)}")
    return found


def check_files(readme: Path, ledger: Path) -> list[str]:
    root = readme.resolve().parent
    return [
        f"{readme}:{finding}"
        for finding in check(readme.read_text(encoding="utf-8"), ledger.read_text(encoding="utf-8"), root)
    ]

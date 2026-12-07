import math
import re
from collections import Counter, defaultdict
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

from lumen_lab import reference
from lumen_lab.llm import parse_json

QUESTION_CANDIDATE = 0.4
PASSAGE_NEAR = 0.5
LEVELS = (0.3, 0.5, 0.7, 0.9)
SHINGLE = 5
WORD = re.compile(r"[a-z0-9]+")
JUDGE = (
    "Two search questions are below. Answer with JSON only: "
    '{{"same": true or false, "reason": "one sentence"}}. '
    "`same` is true when a correct answer to one is a correct answer to the other, "
    "that is, they ask for the same information in other words.\n\n"
    "Question A: {a}\nQuestion B: {b}"
)


class Unlogged(Exception):
    pass


@dataclass(frozen=True)
class Item:
    key: str
    group: str
    split: str
    text: str


def logged_split(sha256: str, entries: Iterable[Mapping[str, Any]]) -> str:
    for e in entries:
        if e.get("kind") == "read" and e.get("status") == "completed" and e.get("output_sha256") == sha256:
            return str(e["split"])
    raise Unlogged(f"no completed read in the access log wrote a file with sha256 {sha256}")


def words(text: str) -> list[str]:
    return WORD.findall(text.lower())


def grams(text: str, n: int = 3) -> Counter[str]:
    out: Counter[str] = Counter()
    for w in words(text):
        padded = f" {w} "
        out.update(padded[i : i + n] for i in range(max(1, len(padded) - n + 1)))
    return out


def tfidf(texts: Sequence[str]) -> list[dict[str, float]]:
    counts = [grams(t) for t in texts]
    df: Counter[str] = Counter(g for c in counts for g in c)
    n = len(texts)
    vectors = []
    for c in counts:
        v = {g: tf * math.log((1 + n) / (1 + df[g])) + tf for g, tf in c.items()}
        norm = math.sqrt(sum(x * x for x in v.values())) or 1.0
        vectors.append({g: x / norm for g, x in v.items()})
    return vectors


def cosine(a: Mapping[str, float], b: Mapping[str, float]) -> float:
    small, large = (a, b) if len(a) <= len(b) else (b, a)
    return sum(x * large.get(g, 0.0) for g, x in small.items())


def shingles(text: str, k: int = SHINGLE) -> frozenset[str]:
    w = words(text)
    return frozenset(" ".join(w[i : i + k]) for i in range(max(1, len(w) - k + 1)))


def jaccard(a: frozenset[str], b: frozenset[str]) -> float:
    return len(a & b) / len(a | b) if a or b else 0.0


def items(records_by_split: Mapping[str, Sequence[Mapping[str, Any]]]) -> tuple[list[Item], list[Item]]:
    everything = [dict(r) for rs in records_by_split.values() for r in rs]
    group = reference.group_of(everything)
    split = {r["id"]: s for s, rs in records_by_split.items() for r in rs}
    questions: dict[str, Item] = {}
    passages: dict[str, Item] = {}
    for r in everything:
        g, s = group[r["id"]], split[r["id"]]
        questions.setdefault(r["source_id"], Item(r["source_id"], g, s, r["question"]))
        for p in r["passages"]:
            passages.setdefault(reference.digest(reference.normalise(p)), Item(r["source_id"], g, s, p))
    return list(questions.values()), list(passages.values())


def question_pairs(questions: Sequence[Item]) -> list[tuple[Item, Item, float]]:
    vectors = tfidf([q.text for q in questions])
    out = []
    for i in range(len(questions)):
        for j in range(i + 1, len(questions)):
            if questions[i].group != questions[j].group:
                out.append((questions[i], questions[j], cosine(vectors[i], vectors[j])))
    return out


def passage_pairs(passages: Sequence[Item]) -> list[tuple[Item, Item, float]]:
    sets = [shingles(p.text) for p in passages]
    index: dict[str, list[int]] = defaultdict(list)
    for i, s in enumerate(sets):
        for sh in s:
            index[sh].append(i)
    seen: set[tuple[int, int]] = set()
    for members in index.values():
        for x in range(len(members)):
            for y in range(x + 1, len(members)):
                seen.add((members[x], members[y]))
    out = []
    for i, j in sorted(seen):
        if passages[i].group != passages[j].group:
            out.append((passages[i], passages[j], jaccard(sets[i], sets[j])))
    return out


def judge(chat: Callable[[str], str], a: str, b: str) -> dict[str, Any]:
    try:
        parsed = parse_json(chat(JUDGE.format(a=a, b=b)))
    except ValueError:
        parsed = {}
    if not isinstance(parsed, dict):
        parsed = {}
    same = parsed.get("same")
    return {"same": same if isinstance(same, bool) else None, "reason": str(parsed.get("reason", ""))}


def at_levels(scores: Iterable[float]) -> dict[float, int]:
    values = list(scores)
    return {level: sum(1 for s in values if s >= level) for level in LEVELS}


def kind(a: Item, b: Item) -> str:
    return "within " + a.split if a.split == b.split else "across " + "/".join(sorted((a.split, b.split)))


def report(
    header: Sequence[str],
    splits: Mapping[str, int],
    questions: Sequence[tuple[Item, Item, float]],
    passages: Sequence[tuple[Item, Item, float]],
    judged: Sequence[Mapping[str, Any]],
    groups: int,
    judge_model: str,
) -> str:
    paraphrase = [j for j in judged if j["same"] is True]
    involved = {g for j in paraphrase for g in (j["group_a"], j["group_b"])}
    near = [p for p in passages if p[2] >= PASSAGE_NEAR]
    near_groups = {g for a, b, _ in near for g in (a.group, b.group)}
    lines = [
        "# RAGTruth QA: near-duplicate questions and passages across groups",
        "",
        *header,
        f"- Splits read: {', '.join(f'{s} ({n} answers)' for s, n in splits.items())}; {groups} question groups",
        f"- Judge for candidate question pairs: `{judge_model}`. Label type: model-judged.",
        "",
        "Grouping joins sources with the same normalised question or one identical passage. This scan looks for "
        "what that misses. Question pairs from different groups are scored by TF-IDF cosine over character "
        f"3-grams; pairs at {QUESTION_CANDIDATE} or more go to the judge, which says whether one correct answer "
        f"answers both. Passage pairs from different groups are scored by Jaccard over {SHINGLE}-word shingles; "
        f"pairs at {PASSAGE_NEAR} or more count as lightly edited copies. No label, answer or verifier score is read.",
        "",
        "## Question pairs across groups",
        "",
        "| Cosine at least | Pairs |",
        "| --- | --- |",
        *(f"| {level} | {n} |" for level, n in at_levels(s for _, _, s in questions).items()),
        "",
        f"Pairs scored: {len(questions)}. Sent to the judge: {len(judged)}. "
        f"Judged the same question: {len(paraphrase)}"
        + (f", joining {len(involved)} of {groups} groups ({len(involved) / groups:.1%})." if groups else "."),
        f"Judge gave no verdict: {sum(1 for j in judged if j['same'] is None)}.",
        "",
    ]
    if judged:
        lines += ["| Pair | Cosine | Same | Where |", "| --- | --- | --- | --- |"]
        for j in judged:
            lines.append(f"| `{j['source_a']}` / `{j['source_b']}` | {j['cosine']:.3f} | {j['same']} | {j['where']} |")
        lines.append("")
    lines += [
        "## Passage pairs across groups",
        "",
        "| Jaccard at least | Pairs |",
        "| --- | --- |",
        *(f"| {level} | {n} |" for level, n in at_levels(s for _, _, s in passages).items()),
        "",
        f"Pairs sharing at least one shingle: {len(passages)}. Near copies (Jaccard {PASSAGE_NEAR} or more): "
        f"{len(near)}, joining {len(near_groups)} of {groups} groups.",
        "",
        f"Where the pairs fall: {dict(Counter(kind(a, b) for a, b, _ in near)) or 'none'} (passages); "
        f"{dict(Counter(j['where'] for j in paraphrase)) or 'none'} (questions judged the same).",
        "",
    ]
    return "\n".join(lines)

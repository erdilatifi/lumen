import random
from collections.abc import Iterable

import documents

SEED = 1
QUOTA = {"wikipedia": 4000, "wikinews": 2000, "gutenberg": 1400, "federal": 2000}
SHORTEST, LONGEST = 200, 1000


def passages(blocks: Iterable[str], rng: random.Random, limit: int) -> list[list[str]]:
    parts = [s for block in blocks for s in documents.sentences(block)]
    out: list[list[str]] = []
    while parts and len(out) < limit:
        target = rng.randint(SHORTEST, LONGEST)
        passage: list[str] = []
        words = 0
        for sentence in parts:
            size = len(sentence.split())
            if words + size > target:
                break
            passage.append(sentence)
            words += size
        parts = parts[max(1, len(passage)) :]
        if words >= SHORTEST * 0.8 and len(passage) >= 8:
            out.append(passage)
    return out


def main() -> None:
    documents.SEED = SEED
    documents.QUOTA = QUOTA
    documents.WINDOWS_PER_DOCUMENT = 1
    documents.BOOK_WINDOWS = 2
    documents.collect(passages)


if __name__ == "__main__":
    main()

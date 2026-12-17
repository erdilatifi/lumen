import argparse
import json
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from extractive import SEED, build
from generate import code_corpus, news_corpus


def main() -> None:
    parser = argparse.ArgumentParser(description="Write rehearsal pairs from licensed documents, with no language model")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    rng = random.Random(SEED)
    corpus = code_corpus(rng) + news_corpus(rng)
    windows = [{"source": c["source"], "document": c["document"], "premise": " ".join(c["window"])} for c in corpus]
    items = build(windows, random.Random(SEED))
    rows = [
        {
            "premise": i["premise"],
            "claim": i["claim"],
            "label": i["label"],
            "source": i["source"],
            "construction": i["kind"],
        }
        for i in items
    ]
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows), encoding="utf-8")
    print("windows", len(windows), "pairs", len(rows))


if __name__ == "__main__":
    main()

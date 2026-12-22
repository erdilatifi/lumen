import argparse
import json
from collections import Counter
from pathlib import Path
from typing import Any, Protocol

from lumen_lab import runner, tiers
from lumen_lab.client import Lumen

PURPOSE = "stage 4: export of the dev question texts"


class Client(Protocol):
    def get(self, path: str, **params: Any) -> Any: ...

    def cases(self, eval_set_id: str) -> list[dict[str, Any]]: ...


SETS = (
    ("rust", "rust-learner-60", "rust-learner-60-g1", 28),
    ("rust", "rust-synth-300", "rust-synth-300-g1", 68),
    ("rmcp", "rmcp-synth-300", "rmcp-synth-300-g4", 199),
)


def export(client: Client) -> list[dict[str, Any]]:
    listed = []
    for collection, name, split, count in SETS:
        found = next((s for s in client.get("/v1/eval-sets", collection=collection) if s["name"] == name), None)
        if found is None:
            raise ValueError(f"no eval set {name} in collection {collection}")
        cases = runner.scored(client.cases(found["id"]))
        if len(tiers.load(split).cases[tiers.DEV]) != count:
            raise ValueError(f"the dev tier of {split} does not hold {count} cases")
        listed.append((collection, split, cases))
    rows = []
    for collection, split, cases in listed:
        for case in tiers.open_tier(split, tiers.DEV, cases, PURPOSE, None, None):
            rows.append(
                {
                    "id": case["id"],
                    "collection": collection,
                    "set": "K",
                    "kind": case["kind"],
                    "question": case["question"],
                }
            )
    return rows


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="export the 295 known dev questions of Stage 4")
    parser.add_argument("--url", default="http://127.0.0.1:7878", help="a Lumen server that holds the eval sets")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    rows = export(Lumen(args.url))
    text = "".join(json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n" for r in rows)
    args.out.write_text(text, encoding="utf-8", newline="\n")
    print(json.dumps(Counter(r["collection"] for r in rows)))


if __name__ == "__main__":
    main()

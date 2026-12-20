import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))

from lumen_lab import reference


def shown(records: list[dict], path: str) -> list[tuple[list[str], bool]]:
    reports = reference.read_jsonl(Path(path))
    verdicts = {str(r["id"]): [s["verdict"] for s in r["sentences"]] for r in reports}
    items = reference.answers(records, reports)
    return [(verdicts[str(r["id"])], reference.outcome(a, None)[0]) for r, a in zip(records, items, strict=True)]


def main() -> None:
    parser = argparse.ArgumentParser(description="answers that differ between two product runs; counts only")
    parser.add_argument("--records", required=True)
    parser.add_argument("--before", required=True)
    parser.add_argument("--after", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    records = reference.read_jsonl(Path(args.records))
    before, after = shown(records, args.before), shown(records, args.after)
    pairs = list(zip(before, after, strict=True))
    result = {
        "answers": len(records),
        "verdicts_changed": sum(b[0] != a[0] for b, a in pairs),
        "newly_released": sum(a[1] and not b[1] for b, a in pairs),
        "no_longer_released": sum(b[1] and not a[1] for b, a in pairs),
    }
    Path(args.out).write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(result)


if __name__ == "__main__":
    main()

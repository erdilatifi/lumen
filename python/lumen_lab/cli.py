import argparse
from pathlib import Path

from lumen_lab import corpora, latency


def cmd_corpora(args: argparse.Namespace) -> None:
    for corpus in corpora.load_corpora():
        if args.names and corpus.name not in args.names:
            continue
        record = corpora.fetch(corpus)
        files = record["files"]
        assert isinstance(files, dict)
        print(f"{corpus.name}: {len(files)} files at {corpus.commit[:12]}")


def cmd_latency(args: argparse.Namespace) -> None:
    report = latency.measure(args.url, args.collection, Path(args.out), args.rounds)
    print(latency.table(report))


def main() -> None:
    parser = argparse.ArgumentParser(prog="lumen-lab")
    sub = parser.add_subparsers(required=True)
    p = sub.add_parser("corpora", help="fetch the pinned benchmark corpora into data/corpora")
    p.add_argument("names", nargs="*")
    p.set_defaults(func=cmd_corpora)
    p = sub.add_parser("latency", help="measure per-stage retrieval latency against a running server")
    p.add_argument("--url", default="http://127.0.0.1:7700")
    p.add_argument("--collection", default="rust")
    p.add_argument("--rounds", type=int, default=3)
    p.add_argument("--out", default="../benchmarks/latency/m1.json")
    p.set_defaults(func=cmd_latency)
    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()

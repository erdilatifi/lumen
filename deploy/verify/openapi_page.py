import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
SPEC = ROOT / "web/src/api/openapi.json"
PAGE = ROOT / "docs/book/src/verify.openapi.json"
PREFIX = "#/components/schemas/"


def references(node):
    if isinstance(node, dict):
        for key, value in node.items():
            if key == "$ref" and value.startswith(PREFIX):
                yield value.removeprefix(PREFIX)
            else:
                yield from references(value)
    elif isinstance(node, list):
        for value in node:
            yield from references(value)


def subset(spec):
    path = spec["paths"]["/v1/verify"]
    schemas = spec["components"]["schemas"]
    needed = set()
    queue = list(references(path))
    while queue:
        name = queue.pop()
        if name not in needed:
            needed.add(name)
            queue.extend(references(schemas[name]))
    return {
        "openapi": spec["openapi"],
        "info": {"title": "Lumen verify API", "version": "0.1"},
        "servers": [{"url": "http://127.0.0.1:7700"}],
        "paths": {"/v1/verify": path},
        "components": {"schemas": {name: schemas[name] for name in sorted(needed)}},
    }


def main():
    text = json.dumps(subset(json.loads(SPEC.read_text(encoding="utf-8"))), indent=2) + "\n"
    if "--check" not in sys.argv:
        PAGE.write_text(text, encoding="utf-8", newline="\n")
        return 0
    if PAGE.read_text(encoding="utf-8") != text:
        print(f"{PAGE} is out of date: run python deploy/verify/openapi_page.py", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

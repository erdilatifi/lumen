import argparse
import json
import pathlib
import re
import sys
import time
import urllib.error
import urllib.request

from jsonschema import Draft202012Validator

from openapi_page import PAGE, subset

ROOT = pathlib.Path(__file__).resolve().parents[2]
BOOK = ROOT / "docs/book/src/verify.md"
FORMAT = "lumen-verify/0.1"
TEXT = "The cache is flushed when the server stops."


def block(start):
    for body in re.findall(r"^```sh\n(.*?)^```$", BOOK.read_text(encoding="utf-8"), re.M | re.S):
        if body.startswith(start):
            return body.strip()
    raise SystemExit(f"{BOOK} has no sh block starting with {start!r}")


def request(base, path, body=None, headers=None):
    data = None if body is None else json.dumps(body).encode()
    call = urllib.request.Request(base + path, data=data, headers={"Content-Type": "application/json", **(headers or {})})
    try:
        with urllib.request.urlopen(call, timeout=120) as response:
            return response.status, response.headers.get_content_type(), json.load(response)
    except urllib.error.HTTPError as error:
        return error.code, error.headers.get_content_type(), json.load(error)


def wait(base):
    deadline = time.monotonic() + 300
    while True:
        try:
            urllib.request.urlopen(base + "/health", timeout=5).close()
            return
        except OSError:
            if time.monotonic() > deadline:
                raise
            time.sleep(2)


def errors(spec, schema, value):
    validator = Draft202012Validator({**schema, "components": spec["components"]})
    return [f"{list(e.absolute_path)}: {e.message}" for e in validator.iter_errors(value)]


def cases(current):
    plain = {"format": FORMAT, "answer": TEXT, "passages": [TEXT]}
    full = {
        "format": FORMAT,
        "id": "r1",
        "question": "When is the cache flushed?",
        "answer": TEXT,
        "passages": [{"id": "a", "text": TEXT, "source": "ops.md", "revision": "1", "offset": 10}],
        "answer_sentences": [[0, len(TEXT)]],
        "citations": [{"sentence": 0, "passages": ["a"]}],
        "options": {"mode": "default", "assurance": "standard"},
    }
    if current:
        full["options"]["signals"] = True
    exact = {**plain, "options": {"assurance": "exact"}}
    yield "standard", plain, True, 200
    yield "every field", full, True, 200
    yield "exact", exact, True, 200
    yield "unknown field", {**plain, "extra": 1}, False, 400
    yield "no passages", {"format": FORMAT, "answer": TEXT}, False, 400
    yield "one-number span", {**plain, "answer_sentences": [[0]]}, False, 400
    yield "passage without id", {**plain, "passages": [{"text": TEXT}]}, False, 400
    yield "wrong format", {**plain, "format": "other/1"}, True, 400
    yield "too many passages", {**plain, "passages": [TEXT] * 65}, True, 413


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("action", choices=["command", "curl", "check"])
    parser.add_argument("--base", default="http://127.0.0.1:7700")
    parser.add_argument("--book", action="store_true")
    args = parser.parse_args()
    if args.action != "check":
        print(block("docker run" if args.action == "command" else "curl"))
        return 0

    wait(args.base)
    status, _, spec = request(args.base, "/openapi.json")
    assert status == 200, status
    failures = []
    if args.book:
        page = json.loads(PAGE.read_text(encoding="utf-8"))
        served = subset(spec)
        for part in ("paths", "components"):
            if page[part] != served[part]:
                failures.append(f"the book's {part} differ from the server's /openapi.json")

    operation = spec["paths"]["/v1/verify"]["post"]
    request_schema = operation["requestBody"]["content"]["application/json"]["schema"]

    def judge(name, expected, status, kind, body):
        if status != expected:
            failures.append(f"{name}: status {status}, expected {expected}: {body}")
            return
        declared = operation["responses"].get(str(status))
        if declared is None:
            failures.append(f"{name}: status {status} is not in the schema")
            return
        media, content = next(iter(declared["content"].items()))
        if args.book and media != kind:
            failures.append(f"{name}: content type {kind}, schema says {media}")
        failures.extend(f"{name}: {e}" for e in errors(spec, content["schema"], body))
        print(f"{name}: {status} {kind}")

    for name, body, valid, expected in cases(args.book):
        found = errors(spec, request_schema, body)
        if valid and found:
            failures.append(f"{name}: request does not match the schema: {found}")
        if args.book and not valid and not found:
            failures.append(f"{name}: the schema accepts a request the server should refuse")
        status, kind, reply = request(args.base, "/v1/verify", body)
        judge(name, expected, status, kind, reply)
        if name == "standard" and status == 200 and reply["status"] != "supported":
            failures.append(f"standard: a verbatim sentence is {reply['status']}")

    if args.book:
        status, kind, reply = request(args.base, "/v1/verify", {}, {"Host": "example.com"})
        judge("foreign host", 403, status, kind, reply)

    for failure in failures:
        print(failure, file=sys.stderr)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

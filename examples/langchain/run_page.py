import re
import sys
from pathlib import Path

PAGE = Path(__file__).resolve().parents[2] / "docs" / "book" / "src" / "langchain.md"
REFUSAL = "I could not verify an answer to this from the provided sources."


def page_code(text: str) -> str:
    blocks = re.findall(r"```python\n(.*?)```", text, re.S)
    if len(blocks) != 1:
        raise SystemExit(f"expected one python block in {PAGE.name}, found {len(blocks)}")
    return blocks[0]


def main() -> int:
    scope: dict[str, object] = {"__name__": "__page__"}
    exec(compile(page_code(PAGE.read_text(encoding="utf-8")), str(PAGE), "exec"), scope)
    reply = scope["reply"]
    headers = {k.lower(): v for k, v in reply.response_metadata["headers"].items()}
    status = headers.get("x-lumen-status")
    model = reply.response_metadata.get("model_name")
    print(f"langchain page: x-lumen-status={status} model={model}")
    if status != "verified":
        print(f"expected x-lumen-status verified, got {status} ({headers.get('x-lumen-reason')})")
        return 1
    if not reply.content.strip() or reply.content.strip() == REFUSAL:
        print(f"expected a checked answer, got {reply.content!r}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

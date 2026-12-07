"""Keep the README's first example true.

With no argument: run the README's Python snippet against the installed
`lumen_verify` and compare what it prints with the block under it. Also check
that the quickstart shows the same snippet and that the terminal cast is current.

`--cast`: rewrite docs/images/check.svg from the README's two blocks (no model).
"""

import re
import subprocess
import sys
from html import escape
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CAST = ROOT / "docs" / "images" / "check.svg"
EXAMPLE = re.compile(r"```python\n(.*?)```\s*```text\n(.*?)```", re.DOTALL)


def example(page: str) -> tuple[str, str]:
    match = EXAMPLE.search((ROOT / page).read_text(encoding="utf-8"))
    if not match:
        sys.exit(f"{page}: no python block followed by a text block")
    return match.group(1), match.group(2)


def cast(code: str, output: str) -> str:
    lines = [("cmd", "pip install lumen-verify")]
    lines += [("cmd", "python -m lumen_verify pull nli-deberta-v3-xsmall")]
    lines += [("cmd", "cat check.py")]
    lines += [("code", line) for line in code.rstrip().split("\n")]
    lines += [("cmd", "python check.py")]
    lines += [("bad" if line.startswith("unsupported") else "out", line) for line in output.rstrip().split("\n")]

    width = 48 + round(max(len(text) + 2 for _, text in lines) * 8.4)
    height = 64 + 22 * len(lines)
    body, delay = [], 0.3
    for number, (kind, text) in enumerate(lines):
        y = 62 + 22 * number
        delay += {"cmd": 0.9, "code": 0.12, "out": 0.7, "bad": 0.7}[kind]
        parts = []
        if kind == "bad":
            parts.append(f'<rect class="mark" x="18" y="{y - 15}" width="{round(len(text) * 8.4) + 12}" height="21"/>')
        shown = f"$ {text}" if kind == "cmd" else text
        parts.append(f'<text class="{kind}" x="24" y="{y}" xml:space="preserve">{escape(shown)}</text>')
        body.append(f'<g style="animation-delay:{delay:.2f}s">{"".join(parts)}</g>')

    return "\n".join(
        [
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"'
            ' role="img" aria-label="Terminal: one sentence of an answer is supported, the other is unsupported">',
            "<style>",
            "text{font:14px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;fill:#bdbdbd}",
            ".cmd{fill:#fff;font-weight:700}.out{fill:#fff}.bad{fill:#000;font-weight:700}.mark{fill:#fff}",
            "g{opacity:0;animation:show .01s forwards}@keyframes show{to{opacity:1}}",
            "@media (prefers-reduced-motion:reduce){g{opacity:1;animation:none}}",
            "</style>",
            f'<rect width="{width}" height="{height}" rx="10" fill="#0a0a0a" stroke="#333"/>',
            '<g style="opacity:1;animation:none" fill="#444">'
            '<circle cx="24" cy="22" r="5"/><circle cx="42" cy="22" r="5"/><circle cx="60" cy="22" r="5"/></g>',
            *body,
            "</svg>",
            "",
        ]
    )


def main() -> None:
    code, expected = example("README.md")
    if sys.argv[1:] == ["--cast"]:
        CAST.write_text(cast(code, expected), encoding="utf-8", newline="\n")
        return
    if example("docs/book/src/quickstart.md") != (code, expected):
        sys.exit("docs/book/src/quickstart.md shows a different example from the README")
    if CAST.read_text(encoding="utf-8") != cast(code, expected):
        sys.exit("docs/images/check.svg is stale: run examples/readme-check/readme_check.py --cast")
    printed = subprocess.run(
        [sys.executable, "-c", code], capture_output=True, text=True, encoding="utf-8", check=True
    ).stdout
    if printed.split("\n") != expected.split("\n"):
        sys.exit(f"the README snippet printed:\n{printed}\nbut the README shows:\n{expected}")
    print("readme-check: ok")


if __name__ == "__main__":
    main()

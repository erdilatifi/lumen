import argparse
import io
import json
import os
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

FACTS = {
    "notes.md": ("# Shed\n\nThe shed roof is covered with green cedar shingles installed in May 2024.\n", "what covers the shed roof"),
    "plain.txt": (
        "The water heater in the basement holds 190 litres and was serviced by Kovac Plumbing.\r\n",
        "how many litres does the water heater hold",
    ),
    "page.html": (
        "<html><body><h1>Garden</h1><p>The apricot tree in the garden was planted by Mirela in spring 2019.</p>"
        "<script>var x=1</script></body></html>",
        "who planted the apricot tree",
    ),
    "tool.py": (
        'def boiler_pressure():\n    """Return the boiler target pressure of 1.7 bar."""\n    return 1.7\n',
        "what is the boiler target pressure",
    ),
    "lib.rs": (
        "/// The fence gate latch uses a brass spring rated for 40000 cycles.\npub fn latch_cycles() -> u32 { 40000 }\n",
        "how many cycles is the latch spring rated for",
    ),
    "spec.docx": ("The attic insulation is mineral wool with a thickness of 300 millimetres.", "how thick is the attic insulation"),
    "chimney.pdf": ("The chimney was relined with stainless steel in October 2021.", "what was the chimney relined with"),
}
UNANSWERABLE = {
    "what colour is the garage door": None,
    "when was the Zorbulator calibrated": "unmentioned_term",
    "what does fence_gate_v2 do": "unmentioned_term",
}
DEAD_PROXY = "http://127.0.0.1:9"


def docx(text: str) -> bytes:
    body = (
        '<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/'
        f'wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:body></w:document>'
    )
    types = (
        '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" '
        'ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>'
    )
    rels = (
        '<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/'
        'officeDocument" Target="word/document.xml"/></Relationships>'
    )
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as z:
        z.writestr("[Content_Types].xml", types)
        z.writestr("_rels/.rels", rels)
        z.writestr("word/document.xml", body)
    return buffer.getvalue()


def pdf(text: str) -> bytes:
    stream = f"BT /F1 12 Tf 72 720 Td ({text}) Tj ET".encode()
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R "
        b"/Resources << /Font << /F1 5 0 R >> >> >>",
        b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ]
    out = b"%PDF-1.4\n"
    offsets = []
    for i, body in enumerate(objects, 1):
        offsets.append(len(out))
        out += b"%d 0 obj\n" % i + body + b"\nendobj\n"
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    out += b"".join(b"%010d 00000 n \n" % o for o in offsets)
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objects) + 1, xref)
    return out


def corpus(folder: Path) -> None:
    folder.mkdir(parents=True)
    for name, (text, _) in FACTS.items():
        if name.endswith(".docx"):
            (folder / name).write_bytes(docx(text))
        elif name.endswith(".pdf"):
            (folder / name).write_bytes(pdf(text))
        else:
            (folder / name).write_bytes(text.encode())


def run(binary: Path, args: list[str], env: dict[str, str], cwd: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run([str(binary), *args], env=env, cwd=cwd, capture_output=True, text=True, encoding="utf-8")


def ask(binary: Path, question: str, env: dict[str, str], cwd: Path) -> list[dict]:
    done = run(binary, ["ask", question, "--collection", "m48", "--no-llm", "--json"], env, cwd)
    return json.loads(done.stdout)


def spans_match(events: list[dict], cwd: Path) -> tuple[bool, bool, str]:
    hits = {h["chunk"]["document_id"]: h for e in events if e["type"] == "retrieval" for h in e["hits"]}
    stored, raw, verdicts = True, True, []
    for event in events:
        if event["type"] != "claim_check":
            continue
        verdicts.append(event["verdict"])
        for evidence in event["evidence"]:
            hit = hits[evidence["document_id"]]
            chunk = hit["chunk"]
            offset = evidence["start"] - chunk["start"]
            stored &= chunk["text"][offset : offset + evidence["end"] - evidence["start"]] == evidence["text"]
            source = cwd / hit["document_uri"]
            if source.suffix in {".md", ".txt", ".py", ".rs"}:
                text = source.read_bytes().decode().replace("\r\n", "\n")
                raw &= text[evidence["start"] : evidence["end"]] == evidence["text"]
    return stored, raw, ",".join(verdicts)


def main() -> None:
    parser = argparse.ArgumentParser(description="Exercise Lumen's capability claims against a built binary")
    parser.add_argument("binary", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--network", action="store_true", help="also ingest a public web page and a public git repo")
    args = parser.parse_args()
    binary = args.binary.resolve()
    work = Path(tempfile.mkdtemp(prefix="lumen-m48-"))
    corpus(work / "corpus")
    env = {**os.environ, "LUMEN_DATA_DIR": str(work / "data"), "HTTP_PROXY": DEAD_PROXY, "HTTPS_PROXY": DEAD_PROXY}
    lines = ["| Check | Input | Result | Pass |", "| --- | --- | --- | --- |"]
    failures = 0

    def row(check: str, given: str, result: str, ok: bool) -> None:
        nonlocal failures
        failures += not ok
        lines.append(f"| {check} | {given} | {result} | {'yes' if ok else 'NO'} |")

    report = json.loads(run(binary, ["ingest", "corpus", "--collection", "m48"], env, work).stdout)
    row("ingest", "7 files: md, txt (CRLF), html, py, rs, docx, pdf", f"{report['documents']} documents", report["documents"] == 7)
    for name, (_, question) in FACTS.items():
        events = ask(binary, question, env, work)
        done = next(e for e in events if e["type"] == "done")
        stored, raw, verdicts = spans_match(events, work)
        ok = not done["abstained"] and stored and raw and "supported" in verdicts
        row(f"cited answer from {name}", question, f"verdicts {verdicts}; spans match stored text {stored}, LF source {raw}", ok)
    for question, reason in UNANSWERABLE.items():
        events = ask(binary, question, env, work)
        abstain = next((e for e in events if e["type"] == "abstain"), None)
        got = abstain["reason"] if abstain else "answered"
        row("abstains", question, got, abstain is not None and (reason is None or got == reason))
    for assurance, answer, expected in [
        ("standard", "The water heater holds 400 litres.", "contradicted"),
        ("standard", "The water heater holds 190 litres.", "supported"),
        ("exact", "The water heater holds 190 litres.", "uncertain"),
        ("exact", FACTS["plain.txt"][0].strip(), "supported"),
    ]:
        passage = FACTS["plain.txt"][0].strip()
        done = run(binary, ["verify", "--answer", answer, "--passage", passage, "--assurance", assurance], env, work)
        status = next((ln.split(": ", 1)[1] for ln in done.stdout.splitlines() if ln.startswith("status: ")), "none")
        row(f"verify --assurance {assurance}", answer, status, status == expected)
    if args.network:
        net = {**env, "HTTP_PROXY": "", "HTTPS_PROXY": ""}
        for source in ["https://example.com/", "https://github.com/octocat/Hello-World"]:
            done = run(binary, ["ingest", source, "--collection", "m48net"], net, work)
            ok = done.returncode == 0 and json.loads(done.stdout[done.stdout.index("{") :])["documents"] >= 1
            row("ingest", source, f"exit {done.returncode}", ok)
        done = run(binary, ["ingest", "http://127.0.0.1:9/page.html", "--collection", "m48net"], net, work)
        row("refuses a private address", "http://127.0.0.1:9/page.html", f"exit {done.returncode}", done.returncode != 0)
    args.out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("\n".join(lines))
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()

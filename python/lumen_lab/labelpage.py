import argparse
import csv
import html
import io
import json
import os
import re
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from lumen_lab import audit, claimaudit, revbench, spanaudit
from lumen_lab.repair.sheet import VALUES as REPAIR_ANSWERS

OPTIONS: dict[str, list[str]] = {
    name: list(values)
    for name, values in {
        **audit.FIELDS,
        **spanaudit.FIELDS,
        **claimaudit.FIELDS,
        "class": revbench.CLASSES,
        "supported": REPAIR_ANSWERS,
        "helpful": REPAIR_ANSWERS,
    }.items()
}
ITEM_HEADING = re.compile(r"^## ([A-Z]\d+)\s*$", re.MULTILINE)
LINK = re.compile(r"\[([^\]]+)\]\((https?://[^)\s]+)\)")
BOLD = re.compile(r"\*\*(.+?)\*\*")
CODE = re.compile(r"`([^`]+)`")


def inline(text: str) -> str:
    out = html.escape(text, quote=False)
    out = LINK.sub(r'<a href="\2" target="_blank" rel="noreferrer">\1</a>', out)
    out = BOLD.sub(r"<strong>\1</strong>", out)
    return CODE.sub(r"<code>\1</code>", out)


def render(markdown: str) -> str:
    parts: list[str] = []
    code: list[str] | None = None
    for line in markdown.splitlines():
        if line.startswith("```"):
            if code is None:
                code = []
            else:
                body = html.escape("\n".join(code), quote=False)
                body = body.replace("⟦", "<mark>").replace("⟧", "</mark>")
                parts.append(f"<pre>{body}</pre>")
                code = None
        elif code is not None:
            code.append(line)
        elif line.startswith("#"):
            parts.append(f"<h3>{inline(line.lstrip('#').strip())}</h3>")
        elif line.startswith("- "):
            parts.append(f"<p class=bullet>{inline(line[2:])}</p>")
        elif line.strip():
            parts.append(f"<p>{inline(line)}</p>")
    return "\n".join(parts)


def split_sheet(text: str) -> tuple[str, dict[str, str]]:
    marks = list(ITEM_HEADING.finditer(text))
    preamble = text[: marks[0].start()] if marks else text
    items = {
        m.group(1): text[m.end() : marks[i + 1].start() if i + 1 < len(marks) else len(text)]
        for i, m in enumerate(marks)
    }
    return preamble, items


def read_labels(path: Path) -> tuple[list[str], list[dict[str, str]]]:
    with path.open(encoding="utf-8", newline="") as f:
        reader = csv.DictReader(f)
        return list(reader.fieldnames or []), list(reader)


def write_labels(path: Path, columns: list[str], rows: list[dict[str, str]]) -> None:
    buffer = io.StringIO()
    writer = csv.DictWriter(buffer, fieldnames=columns, lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    temp = path.with_suffix(path.suffix + ".tmp")
    temp.write_text(buffer.getvalue(), encoding="utf-8", newline="")
    os.replace(temp, path)


class Session:
    def __init__(self, sheet: Path, labels: Path) -> None:
        if sheet.name == "key.json" or labels.name == "key.json":
            raise SystemExit("the key file is not opened by the labelling page")
        self.labels = labels
        self.columns, self.rows = read_labels(labels)
        if not self.columns or self.columns[0] != "item":
            raise SystemExit(f"{labels} must start with an item column")
        preamble, sections = split_sheet(sheet.read_text(encoding="utf-8"))
        missing = [r["item"] for r in self.rows if r["item"] not in sections]
        if missing:
            raise SystemExit(f"items not in {sheet.name}: {', '.join(missing[:5])}")
        self.page = page(sheet.name, labels.name, render(preamble), self.columns, self.rows, sections)

    def save(self, item: str, values: dict[str, str]) -> None:
        row = next((r for r in self.rows if r["item"] == item), None)
        if row is None:
            raise KeyError(item)
        for column in self.columns[1:]:
            value = values.get(column, "").strip()
            allowed = OPTIONS.get(column)
            if allowed is not None and value and value not in allowed:
                raise ValueError(f"{column} must be one of {allowed}")
            row[column] = value
        write_labels(self.labels, self.columns, self.rows)


def page(
    sheet: str,
    labels: str,
    preamble: str,
    columns: list[str],
    rows: list[dict[str, str]],
    sections: dict[str, str],
) -> str:
    data = {
        "columns": columns[1:],
        "options": {c: OPTIONS[c] for c in columns[1:] if c in OPTIONS},
        "items": [{"id": r["item"], "html": render(sections[r["item"]]), "values": r} for r in rows],
    }
    payload = json.dumps(data).replace("</", "<\\/")
    title = html.escape(f"{sheet} → {labels}")
    return TEMPLATE.replace("{{title}}", title).replace("{{preamble}}", preamble).replace("{{data}}", payload)


def handler_for(session: Session) -> type[BaseHTTPRequestHandler]:
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: object) -> None:
            return

        def reply(self, status: int, body: bytes, kind: str) -> None:
            self.send_response(status)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self) -> None:
            if self.path != "/":
                self.reply(404, b"not found", "text/plain")
                return
            self.reply(200, session.page.encode("utf-8"), "text/html; charset=utf-8")

        def do_POST(self) -> None:
            if self.path != "/save":
                self.reply(404, b"not found", "text/plain")
                return
            length = int(self.headers.get("Content-Length", "0"))
            try:
                body = json.loads(self.rfile.read(length))
                session.save(str(body["item"]), {k: str(v) for k, v in body["values"].items()})
            except (KeyError, ValueError, TypeError) as error:
                self.reply(400, str(error).encode("utf-8"), "text/plain")
                return
            self.reply(200, b"saved", "text/plain")

    return Handler


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(prog="lumen-lab-label", description="label a blind audit sheet in the browser")
    parser.add_argument("--sheet", required=True, type=Path)
    parser.add_argument("--labels", required=True, type=Path)
    parser.add_argument("--port", type=int, default=7790)
    parser.add_argument("--no-browser", action="store_true")
    args = parser.parse_args(argv)
    session = Session(args.sheet, args.labels)
    server = ThreadingHTTPServer(("127.0.0.1", args.port), handler_for(session))
    url = f"http://127.0.0.1:{args.port}/"
    print(f"labelling {args.sheet.name} into {args.labels} at {url}", flush=True)
    if not args.no_browser:
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        server.server_close()


TEMPLATE = """<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{{title}}</title>
<style>
:root { --bg:#fff; --fg:#111; --mute:#666; --line:#ddd; --soft:#f4f4f4; --mark:#111; --markfg:#fff; }
@media (prefers-color-scheme: dark) {
  :root { --bg:#0d0d0d; --fg:#eee; --mute:#999; --line:#333; --soft:#1a1a1a; --mark:#eee; --markfg:#000; }
}
* { box-sizing:border-box; }
body { margin:0; background:var(--bg); color:var(--fg); font:15px/1.5 system-ui, sans-serif; }
header { position:sticky; top:0; background:var(--bg); border-bottom:1px solid var(--line);
  padding:10px 16px; display:flex; gap:12px; align-items:center; flex-wrap:wrap; z-index:2; }
header b { font-variant-numeric:tabular-nums; }
.bar { flex:1; min-width:120px; height:6px; background:var(--soft); }
.bar i { display:block; height:100%; background:var(--fg); width:0; }
main { display:grid; grid-template-columns:minmax(0,1fr) 340px; gap:16px; padding:16px; }
@media (max-width:860px) { main { grid-template-columns:1fr; } }
article { min-width:0; }
pre { background:var(--soft); padding:10px; overflow:auto; white-space:pre-wrap; word-break:break-word; }
mark { background:var(--mark); color:var(--markfg); }
code { background:var(--soft); padding:0 3px; }
a { color:inherit; }
aside { position:sticky; top:64px; align-self:start; border:1px solid var(--line); padding:12px; }
.field { margin-bottom:14px; }
.field h4 { margin:0 0 6px; font-size:13px; text-transform:uppercase; letter-spacing:.05em; color:var(--mute); }
.field.active h4 { color:var(--fg); }
.field.active h4::before { content:"▸ "; }
.opts { display:flex; gap:6px; flex-wrap:wrap; }
button { font:inherit; padding:6px 10px; border:1px solid var(--fg); cursor:pointer;
  background:var(--bg); color:var(--fg); }
button.on { background:var(--fg); color:var(--bg); }
textarea, input { width:100%; font:inherit; padding:6px; border:1px solid var(--line);
  background:var(--bg); color:var(--fg); }
textarea { min-height:60px; }
.nav { display:flex; gap:8px; margin-top:8px; }
.status { color:var(--mute); font-size:13px; min-height:20px; }
details { padding:0 16px; }
.keys { color:var(--mute); font-size:13px; }
</style></head><body>
<header><b id="pos"></b><div class="bar"><i id="fill"></i></div><span id="done"></span>
<button id="next-open">Next unlabelled</button></header>
<details><summary>Rubric and instructions</summary>{{preamble}}</details>
<main><article id="item"></article>
<aside><div id="fields"></div>
<div class="nav"><button id="prev">← Back</button><button id="save">Save and next →</button></div>
<p class="status" id="status"></p>
<p class="keys">Number keys pick an option for the marked field. Enter saves and moves on.
← and → move without saving.</p>
</aside></main>
<script type="application/json" id="data">{{data}}</script>
<script>
const data = JSON.parse(document.getElementById("data").textContent);
const items = data.items;
const optionFields = data.columns.filter(c => data.options[c]);
let index = 0, active = 0, draft = {};
const $ = id => document.getElementById(id);
const complete = it => optionFields.every(c => it.values[c]) || (it.values.class === "deleted");
function firstOpen(from) {
  for (let k = 0; k < items.length; k++) { const j = (from + k) % items.length; if (!complete(items[j])) return j; }
  return -1;
}
function show() {
  const it = items[index];
  draft = Object.assign({}, it.values);
  active = Math.max(0, optionFields.findIndex(c => !draft[c]));
  $("item").innerHTML = "<h2>" + it.id + "</h2>" + it.html;
  const done = items.filter(complete).length;
  $("pos").textContent = (index + 1) + " / " + items.length;
  $("done").textContent = done + " done";
  $("fill").style.width = (100 * done / items.length) + "%";
  renderFields();
  $("status").textContent = complete(it) ? "Saved earlier." : "";
  window.scrollTo(0, 0);
}
function renderFields() {
  const box = $("fields"); box.innerHTML = "";
  data.columns.forEach(c => {
    const f = document.createElement("div"); f.className = "field";
    if (optionFields[active] === c) f.classList.add("active");
    f.innerHTML = "<h4>" + c + "</h4>";
    if (data.options[c]) {
      const o = document.createElement("div"); o.className = "opts";
      data.options[c].forEach((v, k) => {
        const b = document.createElement("button");
        b.textContent = (k + 1) + " " + v;
        if (draft[c] === v) b.classList.add("on");
        b.onclick = () => { pick(c, v); };
        o.appendChild(b);
      });
      f.appendChild(o);
    } else {
      const t = document.createElement(c === "accept" ? "input" : "textarea");
      t.value = draft[c] || "";
      t.oninput = () => { draft[c] = t.value; };
      f.appendChild(t);
    }
    box.appendChild(f);
  });
}
function pick(c, v) {
  draft[c] = v;
  const k = optionFields.indexOf(c);
  if (k >= 0 && k + 1 < optionFields.length) active = k + 1;
  renderFields();
}
async function save() {
  const it = items[index];
  const res = await fetch("/save", { method: "POST", headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ item: it.id, values: draft }) });
  if (!res.ok) { $("status").textContent = "Not saved: " + await res.text(); return false; }
  it.values = Object.assign({}, draft);
  return true;
}
async function saveNext() { if (await save()) { if (index + 1 < items.length) index++; show(); } }
function move(step) { index = Math.min(items.length - 1, Math.max(0, index + step)); show(); }
$("save").onclick = saveNext;
$("prev").onclick = () => move(-1);
$("next-open").onclick = () => { const j = firstOpen(index); if (j >= 0) { index = j; show(); } };
document.addEventListener("keydown", e => {
  const typing = ["TEXTAREA", "INPUT"].includes(document.activeElement.tagName);
  if (e.key === "Enter" && !e.shiftKey && (!typing || document.activeElement.tagName === "INPUT")) {
    e.preventDefault(); saveNext(); return;
  }
  if (typing) return;
  if (e.key === "ArrowRight") move(1);
  else if (e.key === "ArrowLeft") move(-1);
  else if (/^[1-9]$/.test(e.key)) {
    const c = optionFields[active]; const opts = c && data.options[c]; const v = opts && opts[+e.key - 1];
    if (v) pick(c, v);
  }
});
const start = firstOpen(0); index = start >= 0 ? start : 0; show();
</script></body></html>
"""

if __name__ == "__main__":
    main()

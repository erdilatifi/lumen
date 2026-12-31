import argparse
import html
import json
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "python"))

POSITIVE = ("positive", "cross_positive")
NEGATIVE = ("deletion", "swap", "negation", "scope", "addition", "cross_missing")
POSITIVES = 80
NEGATIVES = 120
FAMILY_LIMIT = 2
STRICT = 0.05
DROPPED = ("scope",)

PAGE = """<!doctype html><meta charset="utf-8"><title>Label check</title>
<style>body{font:16px/1.5 system-ui;margin:0 auto;max-width:860px;padding:16px}
.item{border:1px solid #8886;border-radius:8px;padding:12px;margin:16px 0}
.claim{font-weight:600}button{font:inherit;padding:6px 18px;margin-right:8px}
.on{background:#222;color:#fff}header{position:sticky;top:0;background:Canvas;padding:8px 0;border-bottom:1px solid #8886}
:root{color-scheme:light dark}</style>
<header><span id="count"></span> <button id="save">Download answers</button></header>
<p>For each item answer one question: <b>is every part of the claim stated by the passage, or a direct consequence of it?</b>
Use only the passage, not your own knowledge. If any part is missing, stronger than the passage, or attributed to the
wrong thing, answer No. Marked sentences share the most words with the claim. The marking knows nothing about the answer,
and the proof can also be elsewhere.</p><div id="list"></div>
<script>
const items = __ITEMS__, key = "btm-b3-__SEED__";
const answers = JSON.parse(localStorage.getItem(key) || "{}");
const list = document.getElementById("list");
function count() { document.getElementById("count").textContent = Object.keys(answers).length + " of " + items.length + " answered"; }
for (const it of items) {
  const box = document.createElement("div"); box.className = "item";
  const add = (tag, text, cls) => { const e = document.createElement(tag); e.textContent = text; if (cls) e.className = cls; box.appendChild(e); return e; };
  add("div", "#" + it.id); add("p", "Claim: " + it.claim, "claim");
  const passage = add("p", it.sentences ? "" : it.passage);
  (it.sentences || []).forEach((text, n) => { const e = document.createElement(it.near.includes(n) ? "mark" : "span"); e.textContent = text + " "; passage.appendChild(e); });
  for (const value of ["yes", "no"]) {
    const b = add("button", value === "yes" ? "Yes, supported" : "No, not supported");
    b.dataset.value = value; if (answers[it.id] === value) b.className = "on";
    b.onclick = () => { answers[it.id] = value; localStorage.setItem(key, JSON.stringify(answers));
      box.querySelectorAll("button").forEach(x => x.className = x.dataset.value === value ? "on" : ""); count(); };
  }
  list.appendChild(box);
}
count();
document.getElementById("save").onclick = () => {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([JSON.stringify(answers, null, 1)], {type: "application/json"}));
  a.download = "answers-__SEED__.json"; a.click();
};
</script>
"""


def spread(total: int, groups: dict[str, list], rng: random.Random) -> list[dict]:
    out = []
    names = sorted(groups)
    for at, name in enumerate(names):
        take = total // len(names) + (at < total % len(names))
        out += rng.sample(groups[name], take)
    return out


def read_items(path: Path) -> list[dict]:
    return [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]


def redesigned(items: list[dict]) -> list[dict]:
    return [i for i in items if i["kind"] not in DROPPED and (i["label"] == 1 or max(i["judges"]) < STRICT)]


def redesign(args: argparse.Namespace) -> None:
    items = read_items(args.items)
    kept = redesigned(items)
    args.out.write_text("".join(json.dumps(i) + "\n" for i in kept), encoding="utf-8")
    print(len(kept), "of", len(items), "items kept")


def seen(path: Path) -> set[tuple[str, str]]:
    body = path.read_text(encoding="utf-8").split("const items = ", 1)[1].split(', key = "', 1)[0]
    return {(i["passage"], i["claim"]) for i in json.loads(body)}


def sheet(args: argparse.Namespace) -> None:
    items = read_items(args.items)
    if args.seen:
        labelled = seen(args.seen)
        items = [i for i in items if (i["premise"], i["claim"]) not in labelled]
    rng = random.Random(args.seed)
    positives = [i for i in items if i["kind"] in POSITIVE]
    chosen = rng.sample(positives, POSITIVES)
    families = {k: [i for i in items if i["kind"] == k] for k in NEGATIVE}
    chosen += spread(NEGATIVES, {k: v for k, v in families.items() if v}, rng)
    rng.shuffle(chosen)
    shown = [{"id": n, "passage": i["premise"], "claim": i["claim"]} for n, i in enumerate(chosen, 1)]
    write(args, chosen, shown)


def documents(args: argparse.Namespace) -> None:
    import generate_documents

    items = read_items(args.items)
    rng = random.Random(args.seed)
    chosen = []
    for label, total in ((1, POSITIVES), (0, NEGATIVES)):
        kinds = sorted({i["kind"] for i in items if i["label"] == label})
        chosen += spread(total, {k: [i for i in items if i["label"] == label and i["kind"] == k] for k in kinds}, rng)
    rng.shuffle(chosen)
    shown = [{"id": n, "claim": i["claim"], "sentences": i["sentences"],
              "near": generate_documents.nearest(i["claim"], i["sentences"])} for n, i in enumerate(chosen, 1)]
    write(args, chosen, shown)


def write(args: argparse.Namespace, chosen: list[dict], shown: list[dict]) -> None:
    args.out.mkdir(parents=True, exist_ok=True)
    body = json.dumps(shown).replace("</", "<\\/")
    (args.out / f"label-sheet-seed{args.seed}.html").write_text(
        PAGE.replace("__ITEMS__", body).replace("__SEED__", html.escape(str(args.seed))), encoding="utf-8"
    )
    args.key.parent.mkdir(parents=True, exist_ok=True)
    args.key.write_text(
        json.dumps({n: {"label": i["label"], "kind": i["kind"]} for n, i in enumerate(chosen, 1)}), encoding="utf-8"
    )
    print(len(chosen), "items written")


def judge(args: argparse.Namespace) -> None:
    from lumen_lab.stats import clopper_pearson_upper

    key = json.loads(args.key.read_text(encoding="utf-8"))
    answers = json.loads(args.answers.read_text(encoding="utf-8"))
    missing = sorted(set(key) - set(answers), key=int)
    if missing:
        raise SystemExit(f"{len(missing)} items are not answered, first {missing[:10]}")
    wrong: dict[str, int] = {}
    totals: dict[str, int] = {}
    for number, truth in key.items():
        kind = truth["kind"]
        totals[kind] = totals.get(kind, 0) + 1
        wrong.setdefault(kind, 0)
        wrong[kind] += int((answers[number] == "yes") != bool(truth["label"]))
    errors = sum(wrong.values())
    upper = clopper_pearson_upper(errors, len(key), 0.05)
    result = {
        "items": len(key),
        "wrong": errors,
        "upper_95": round(100 * upper, 2),
        "tolerance": args.tolerance,
        "by_family": {k: [wrong[k], totals[k]] for k in sorted(totals)},
        "pass": 100 * upper <= args.tolerance and max(wrong.values()) <= FAMILY_LIMIT,
    }
    print(json.dumps(result, indent=2))


def main() -> None:
    parser = argparse.ArgumentParser(description="Blind label check of generated items under P-B3")
    sub = parser.add_subparsers(required=True)
    make = sub.add_parser("sheet")
    make.add_argument("--items", type=Path, required=True)
    make.add_argument("--seed", type=int, required=True)
    make.add_argument("--out", type=Path, required=True)
    make.add_argument("--key", type=Path, required=True)
    make.add_argument("--seen", type=Path)
    make.set_defaults(run=sheet)
    whole = sub.add_parser("documents")
    whole.add_argument("--items", type=Path, required=True)
    whole.add_argument("--seed", type=int, required=True)
    whole.add_argument("--out", type=Path, required=True)
    whole.add_argument("--key", type=Path, required=True)
    whole.set_defaults(run=documents)
    filtered = sub.add_parser("redesign")
    filtered.add_argument("--items", type=Path, required=True)
    filtered.add_argument("--out", type=Path, required=True)
    filtered.set_defaults(run=redesign)
    check = sub.add_parser("judge")
    check.add_argument("--key", type=Path, required=True)
    check.add_argument("--answers", type=Path, required=True)
    check.add_argument("--tolerance", type=float, required=True)
    check.set_defaults(run=judge)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()

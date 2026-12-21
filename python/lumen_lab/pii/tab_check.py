import argparse
import importlib.util
import json
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from lumen_lab.pii import corpus, run, score


def load_tab(path: Path) -> Any:
    spec = importlib.util.spec_from_file_location("tab_evaluation", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules["tab_evaluation"] = module
    spec.loader.exec_module(module)
    return module


def compare(evaluation: Any, gold: Any, docs: list[score.Doc], spans: dict[str, list[score.Found]]) -> dict[str, Any]:
    scores = score.score_all([score.prepare(d) for d in docs], spans)
    masked = [
        evaluation.MaskedDocument(d.id.removeprefix("tab-"), [(s[0], s[1]) for s in spans.get(d.id, [])]) for d in docs
    ]
    out = {}
    for name, direct in (("direct", True), ("quasi", False)):
        entities = [e for s in scores for e in s.entities if e.direct is direct]
        ours = sum(e.caught for e in entities) / len(entities)
        theirs = gold.get_entity_recall(masked, include_direct=direct, include_quasi=not direct)
        out[name] = {"ours": ours, "tab": theirs}
    return out


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--evaluation", type=Path, required=True)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--predictions", type=Path, required=True)
    parser.add_argument("--system", required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    evaluation = load_tab(args.evaluation)
    docs = corpus.tab_docs("dev", args.cache)
    found = next(p for p in run.load(args.predictions) if p["system"] == args.system)["docs"]
    spans = {d.id: [tuple(s) for s in found[d.id]["spans"]] for d in docs}
    gold = evaluation.GoldCorpus(str(corpus.tab_file("dev", args.cache)))
    defaults = compare(evaluation, gold, docs, spans)
    text = "".join(d.text for d in docs)
    evaluation.POS_TO_IGNORE.clear()
    evaluation.CHARACTERS_TO_IGNORE = "".join({c for c in text if not c.isalnum()})
    evaluation.TOKENS_TO_IGNORE |= {f"{t}." for t in evaluation.TOKENS_TO_IGNORE}
    same = compare(evaluation, gold, docs, spans)
    result = json.dumps({"tab_default_rules": defaults, "tab_same_rules": same}, indent=2)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(result + "\n", encoding="utf-8")
    print(result)
    wrong = [k for k, v in same.items() if abs(v["ours"] - v["tab"]) > 1e-9]
    if wrong:
        raise SystemExit(f"entity recall differs from TAB evaluation.py under the same ignore rules: {wrong}")


if __name__ == "__main__":
    main()

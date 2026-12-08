import re
import sys
from pathlib import Path

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "aggrefact"))

import absence
import absence_eval

ROOT = Path(__file__).resolve().parents[2]


def rust(path: str, name: str) -> str:
    source = (ROOT / path).read_text(encoding="utf-8")
    block = re.search(rf"const {name}\b[^=]*=\s*&?\[(.*?)\];", source, re.DOTALL)
    assert block is not None
    return block[1]


def strings(block: str) -> list[str]:
    return re.findall(r'"([^"]*)"', block)


def test_tables_mirror_the_rust_sources() -> None:
    typed = "crates/lumen-verify/src/typed.rs"
    units = re.findall(r'\("([^"]+)", Dim::\w+, ([\d_.e-]+)', rust(typed, "UNITS"))
    assert absence.UNITS.items() <= {name: float(scale) for name, scale in units}.items()
    assert strings(rust(typed, "MULTIPLIERS")) == list(absence.MULTIPLIERS)
    assert strings(rust(typed, "ONES")) == absence.ONES
    assert strings(rust(typed, "TENS")) == list(absence.TENS)
    assert set(strings(rust("crates/lumen-core/src/text.rs", "STOPWORDS"))) == absence.STOPWORDS
    pairs = strings(rust("crates/lumen-verify/src/claims.rs", "ABBREVIATIONS"))
    assert list(zip(pairs[::2], pairs[1::2], strict=True)) == list(absence.ABBREVIATIONS)


def test_numbers_are_compared_after_normalisation() -> None:
    doc = "The firm lost £5m over 21 days, hiring twelve of 2,000,000 applicants in 2014."
    for claim in ("It lost five million pounds.", "It lasted three weeks.", "There were 2 million applicants."):
        assert not absence.novel_number(doc, claim), claim
    assert not absence.novel_number(doc, "It hired 12 people in 2014.")
    assert not absence.novel_number(doc, "One of them applied about 900 times.")
    assert absence.novel_number(doc, "It hired 13 people.")
    assert absence.novel_number(doc, "It lost £7m.")


def test_names_match_through_aliases() -> None:
    doc = "Barack Obama met leaders of the EU in the U.S. Mr Smith ran `load_config`."
    for claim in (
        "President Obama spoke.",
        "He met the European Union.",
        "It was in the United States.",
        "John Smith called load_config().",
    ):
        assert not absence.novel_name(doc, claim), claim
    assert absence.novel_name(doc, "He met Angela Merkel.")
    assert absence.novel_name(doc, "He ran save_config.")


def test_novel_mass_weights_rare_words() -> None:
    docs = ["The bridge opened today.", "The market opened today.", "The school opened today."]
    idf = absence.document_idf(docs)
    assert absence.novel_mass(docs[0], "The bridge opens.", idf) == 0.0
    rare = absence.novel_mass(docs[0], "The bridge collapsed.", idf)
    common = absence.novel_mass(docs[0], "The bridge market.", idf)
    assert rare > common > 0.0
    assert absence.novel_mass(docs[0], "It is.", idf) == 0.0


def test_rules_are_fitted_on_dev_a_and_bounded_on_dev_b() -> None:
    labels = np.array([0, 1] * 200)
    rows = {
        "subset": np.array(["a"] * 200 + ["b"] * 200),
        "label": labels,
        "pred": np.zeros(400, dtype=int),
        "score": np.full(400, 0.9),
        "number": labels == 0,
        "name": np.zeros(400, dtype=bool),
        "mass": np.where(labels == 0, 0.8, 0.1),
    }
    result = absence_eval.evaluate(rows, rounds=20)
    side = result["unsupported_side"]["novel_number or novel_name"]["dev-B"]
    assert (side["claims"], side["decided"], side["accuracy"]) == (
        160,
        int((labels == 0)[~absence_eval.split(rows["subset"])].sum()),
        1.0,
    )
    assert side["accuracy_lower"] == pytest.approx(0.05 ** (1 / side["decided"]))
    assert result["ship_unsupported_side"]
    assert result["bacc"]["score and mass"]["dev-B"]["bacc"] == 1.0
    assert result["bacc"]["score only"]["dev-B"]["bacc"] == 0.5

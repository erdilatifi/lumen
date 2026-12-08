import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "aggrefact"))

import absence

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
    assert {name: float(scale) for name, scale in units} == absence.UNITS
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

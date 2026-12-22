import ast
import hashlib
import os
import random
import re
import subprocess
import sys
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest

from lumen_lab.paths import ROOT
from lumen_lab.pii import corpus, engine, generator, lumen, operate, run, score, worker
from lumen_lab.pii.score import Doc, Gold, prepare, score_doc

PII = Path(score.__file__).parent
PREREGISTRATION = ROOT / "docs" / "prereg" / "2026-12-20-redaction.md"
DUMMY_SEED = 7
VALIDATION_DIGEST = "47bf56f20db14cad830c86acdea331e01cea7fab1804ec34307f918557fd320c"


def doc(text: str, entities: Iterable[Gold], traps: tuple[tuple[int, int], ...] = (), half: str = "g") -> Doc:
    gold = tuple(entities)
    return Doc("d", half, "en", text, gold, tuple(m for e in gold for m in e.mentions), traps)


def one(text: str, value: str, kind: str = "name") -> Doc:
    start = text.index(value)
    return doc(text, [Gold(kind, ((start, start + len(value)),))])


def found(*spans: tuple[int, int], label: str = "person") -> list[score.Found]:
    return [(start, end, 1.0, label) for start, end in spans]


def scored(document: Doc, spans: list[score.Found]) -> score.DocScore:
    return score_doc(prepare(document), spans)


def test_partial_cover_is_overlap_but_not_caught() -> None:
    result = scored(one("Ask Jane Doe now", "Jane Doe"), found((4, 8)))
    entity = result.entities[0]
    assert (entity.caught, entity.overlapped, entity.covered, entity.chars) == (False, True, 4, 7)


def test_punctuation_and_spaces_need_no_cover() -> None:
    result = scored(one("Ask Jane Doe now", "Jane Doe"), found((4, 8), (9, 12)))
    assert result.entities[0].caught
    assert (result.right, result.redacted) == (7, 7)


def test_nested_and_overlapping_spans_count_once() -> None:
    result = scored(one("Ask Jane Doe now", "Jane Doe"), found((4, 12), (4, 8), (9, 12), (0, 6)))
    assert result.entities[0].caught
    assert (result.right, result.redacted) == (7, 10)


def test_adjacent_entities_are_separate() -> None:
    document = doc("JaneDoe", [Gold("name", ((0, 4),)), Gold("name", ((4, 7),))])
    result = scored(document, found((0, 4)))
    assert [e.caught for e in result.entities] == [True, False]


@pytest.mark.parametrize(
    ("value", "hole"), [("+4\uff14 20", "\uff14"), ("Ja\u200bne", "e"), ("Zo\u00eb\u00a0Lee", "\u00eb")]
)
def test_unicode_characters_count_when_alphanumeric(value: str, hole: str) -> None:
    text = f"see {value} now"
    document = one(text, value)
    whole = (4, 4 + len(value))
    assert scored(document, found(whole)).entities[0].caught
    at = text.index(hole, 4)
    assert not scored(document, found((4, at), (at + 1, whole[1]))).entities[0].caught


def test_zero_width_characters_need_no_cover() -> None:
    result = scored(one("Ja\u200bne", "Ja\u200bne"), found((0, 2), (3, 5)))
    assert result.entities[0].caught


def test_every_mention_must_be_masked() -> None:
    document = doc("Doe met Doe", [Gold("PERSON", ((0, 3), (8, 11)))], half="tab")
    assert not scored(document, found((0, 3))).entities[0].caught
    assert scored(document, found((0, 3), (8, 11))).entities[0].caught


def test_type_is_ignored_for_caught_and_reported_apart() -> None:
    entity = scored(one("x jane@a.com", "jane@a.com", "email"), found((2, 12), label="PERSON")).entities[0]
    assert entity.caught and not entity.typed
    assert scored(one("x jane@a.com", "jane@a.com", "email"), found((2, 12), label="EMAIL_ADDRESS")).entities[0].typed


def test_redacting_everything_hits_traps_and_fails_the_floors() -> None:
    docs = corpus.g_validation(120)
    spans = {d.id: found((0, len(d.text))) for d in docs}
    scores = score.score_all([prepare(d) for d in docs], spans)
    report = score.report(scores)
    assert report["g"]["caught_recall"] == 1.0
    assert report["g"]["precision"] < operate.PRECISION_FLOOR
    assert report["g"]["trap_fp_per_1000"] >= 1000
    everything = {"g": report["g"], "tab": report["g"]}
    failed = operate.floors(everything, everything, everything)
    assert any("precision below" in f for f in failed)
    assert any("trap sentences" in f for f in failed)


def test_redacting_nothing_scores_zero() -> None:
    docs = corpus.g_validation(60)
    report = score.report(score.score_all([prepare(d) for d in docs], {}))
    assert report["primary"] == 0.0
    assert report["g"]["char_coverage"] == 0.0
    assert report["g"]["precision"] is None
    nothing = {"g": report["g"], "tab": report["g"]}
    assert any("precision below" in f for f in operate.floors(nothing, nothing, nothing))


def test_scorer_does_not_import_lumen_redaction() -> None:
    tree = ast.parse((PII / "score.py").read_text(encoding="utf-8"))
    imported = {n.module for n in ast.walk(tree) if isinstance(n, ast.ImportFrom)}
    imported |= {a.name for n in ast.walk(tree) if isinstance(n, ast.Import) for a in n.names}
    assert not any(name and name.startswith("lumen") for name in imported)


def test_the_same_seed_gives_the_same_documents_and_another_seed_does_not() -> None:
    first = generator.generate("validation", 3, 60)
    assert first == generator.generate("validation", 3, 60)
    assert first != generator.generate("validation", 4, 60)


def test_every_process_generates_the_same_documents() -> None:
    code = (
        "import hashlib; from lumen_lab.pii import generator as g; "
        "print([hashlib.sha256(''.join(d.text for d in g.generate(s, 7, 500)).encode()).hexdigest() for s in g.SPLITS])"
    )
    digests = {
        subprocess.run(
            [sys.executable, "-c", code], env=os.environ | {"PYTHONHASHSEED": h}, capture_output=True, check=True
        ).stdout
        for h in ("1", "2", "3")
    }
    assert len(digests) == 1


def test_offsets_point_at_the_values() -> None:
    for document in generator.generate("validation", DUMMY_SEED, 200):
        for entity in document.entities:
            value = document.text[entity.start : entity.end]
            assert value == value.strip() and value
        for start, end in document.traps:
            assert not any(e.start < end and start < e.end for e in document.entities)


def test_every_type_has_every_form_and_layout() -> None:
    documents = generator.generate("validation", generator.VALIDATION_SEED, generator.VALIDATION_DOCUMENTS)
    forms = {(e.kind, e.form) for d in documents for e in d.entities}
    layouts = {(e.kind, d.layout) for d in documents for e in d.entities}
    assert forms == {(k, f) for k in generator.KINDS for f in generator.FORMS}
    assert layouts == {(kind, layout) for kind in generator.KINDS for layout in generator.LAYOUTS}
    assert any(d.stratum == "foreign" for d in documents)
    assert sum(len(d.entities) for d in documents if d.stratum == "en") >= 4000


def shingles(document: generator.Document) -> set[tuple[str, ...]]:
    text, cursor, masked = document.text, 0, []
    for entity in document.entities:
        masked.append(text[cursor : entity.start] + " VALUE ")
        cursor = entity.end
    masked.append(text[cursor:])
    words = ["0" if any(c.isdigit() for c in w) else w.casefold() for w in re.findall(r"\w+", "".join(masked))]
    return {tuple(words[i : i + 8]) for i in range(len(words) - 7)}


def test_no_eight_word_shingle_value_or_pool_is_shared_between_splits() -> None:
    splits = {s: generator.generate(s, DUMMY_SEED, 700) for s in generator.SPLITS}
    grams = {s: set().union(*(shingles(d) for d in docs)) for s, docs in splits.items()}
    pairs = (("fit", "validation"), ("fit", "test"), ("validation", "test"))
    for a, b in pairs:
        assert not grams[a] & grams[b], sorted(grams[a] & grams[b])[:3]
    emails = {
        s: {
            d.text[e.start : e.end].split("@")[1]
            for d in docs
            for e in d.entities
            if e.kind == "email" and e.form == "normal"
        }
        for s, docs in splits.items()
    }
    for a, b in pairs:
        assert not emails[a] & emails[b]
    for index, split in enumerate(generator.SPLITS):
        assert all(generator.bucket(domain) == index for domain in emails[split])


def test_surname_and_street_pools_are_disjoint() -> None:
    pools = [generator.Pools(s, random.Random(1)) for s in generator.SPLITS]
    for locale in generator.LOCALES:
        a, b, c = (set(p.surnames[locale]) for p in pools)
        assert a and b and c and not a & b and not a & c and not b & c
        streets = [{p.street(locale) for _ in range(40)} for p in pools]
        assert not streets[0] & streets[1] and not streets[0] & streets[2] and not streets[1] & streets[2]


def test_generated_checksums_hold() -> None:
    pools = generator.Pools("validation", random.Random(2))
    for _ in range(50):
        number = generator.card(pools).replace(" ", "")
        assert generator.luhn_complete(number[:-1]) == number
        text = generator.iban(pools, "de_DE").replace(" ", "")
        assert int("".join(str(int(c, 36)) for c in text[4:] + text[:4])) % 97 == 1


def test_markers_become_spans() -> None:
    original = "Call +44 20 7946 0958 or mail jane@example.com today [GC]."
    redacted = "Call [PHONE] or mail [EMAIL] today [GC]."
    spans = lumen.spans_from_markers(original, redacted)
    assert [original[s[0] : s[1]] for s in spans] == ["+44 20 7946 0958", "jane@example.com"]
    assert [s[3] for s in spans] == ["phone", "email"]
    assert lumen.spans_from_markers("abc", "abc") == []
    assert [s[:2] for s in lumen.spans_from_markers("a sk-1 jo@x.io", "a [SECRET] [EMAIL]")] == [(2, 6), (7, 14)]
    with pytest.raises(ValueError, match="align"):
        lumen.spans_from_markers("abc", "x[NAME]")


def test_markers_that_split_only_on_punctuation_are_accepted() -> None:
    original = "ref 898.127.849.583.039.209.517 end"
    spans = lumen.spans_from_markers(original, "ref [PHONE].[PHONE] end")
    assert lumen.covered(original, spans) == {i for i in range(4, 31) if original[i].isalnum()}


def test_markers_that_fit_two_ways_with_different_cover_are_refused() -> None:
    with pytest.raises(ValueError, match="more than one way"):
        lumen.spans_from_markers("Dr Ann x Lee x 123 456", "[NAME] x [PHONE]")


def test_tab_entities_follow_tab_rules() -> None:
    def mention(entity: str, start: int, end: int, identifier: str) -> dict[str, object]:
        return {
            "entity_id": entity,
            "start_offset": start,
            "end_offset": end,
            "identifier_type": identifier,
            "entity_type": "PERSON",
        }

    raw = {
        "doc_id": "1",
        "text": "Doe Roe Poe Doe",
        "annotations": {
            "a1": {
                "entity_mentions": [
                    mention("e1", 0, 3, "DIRECT"),
                    mention("e1", 12, 15, "NO_MASK"),
                    mention("e2", 4, 7, "QUASI"),
                    mention("e3", 8, 11, "NO_MASK"),
                ]
            }
        },
    }
    document = corpus.tab_doc(raw)
    assert [(g.direct, g.mentions) for g in document.entities] == [(True, ((0, 3),)), (False, ((4, 7),))]
    assert document.allowed == ((0, 3), (4, 7))
    result = scored(document, found((0, 3), (8, 11)))
    assert (result.right, result.redacted) == (3, 6)


def test_tab_titles_need_no_cover_and_generated_data_has_no_exception() -> None:
    text = "Mr Doe no. 12"
    assert scored(doc(text, [Gold("PERSON", ((0, 6),))], half="tab"), found((3, 6))).entities[0].caught
    assert not scored(doc(text, [Gold("name", ((0, 6),))]), found((3, 6))).entities[0].caught


def test_the_search_agrees_with_the_scorer() -> None:
    docs = [prepare(d) for d in corpus.g_validation(80)]
    spans = {
        p.doc.id: [
            (s, e, 0.2 + 0.1 * (i % 7), ("name", "date", "organization")[i % 3])
            for i, (s, e) in enumerate((*p.doc.allowed, *p.doc.traps))
        ]
        for p in docs
    }
    point = operate.operating_point(docs, spans)
    again = operate.evaluate(docs, spans, point.setting)
    assert again.recall == pytest.approx(point.recall)
    assert again.precision == pytest.approx(point.precision)


def test_shards_merge_and_one_failure_marks_the_system() -> None:
    def part(doc_id: str, peak: float) -> dict[str, object]:
        return {"system": "a", "meta": {"peak_mb": peak, "model_mb": None}, "docs": {doc_id: {}}}

    merged = run.merge([part("x", 2.0), part("y", 5.0)])
    assert merged == [{"system": "a", "meta": {"peak_mb": 5.0, "model_mb": None}, "docs": {"x": {}, "y": {}}}]
    failed = {"system": "a", "not_run": "boom"}
    assert run.merge([part("x", 2.0), failed, part("y", 5.0)]) == [failed]


def test_predictions_over_other_text_are_refused() -> None:
    document = one("Ask Jane Doe now", "Jane Doe")
    prediction = {
        "system": "a",
        "meta": {},
        "docs": {"d": {"ms": 1.0, "spans": [], "text": worker.fingerprint("other text")}},
    }
    with pytest.raises(ValueError, match="other text"):
        run.analyse([document], [prediction])


def test_engine_replies_are_checked_against_the_text() -> None:
    document = one("Ask Jané Doe now", "Jané Doe")
    reply = {"id": "d", "ms": 1.0, "spans": [[4, 12, 1.0, "name"]]}
    row = engine.read([document], [reply])["d"]
    assert row == {"ms": 1.0, "spans": [(4, 12, 1.0, "name")], "text": worker.fingerprint(document.text)}
    for replies in ([], [reply, reply], [reply | {"id": "other"}]):
        with pytest.raises(ValueError, match="every document"):
            engine.read([document], replies)
    for spans in ([[4, 99, 1.0, "name"]], [[4, 4, 1.0, "name"]], [[4, 12, 1.0, "name"], [8, 14, 1.0, "name"]]):
        with pytest.raises(ValueError, match="outside the text"):
            engine.read([document], [reply | {"spans": spans}])
    with pytest.raises(ValueError, match="every score is 1"):
        engine.read([document], [reply | {"spans": [[4, 12, 0.7, "name"]]}])


def test_the_engine_is_measured_as_it_is_and_never_as_a_rival(monkeypatch: pytest.MonkeyPatch) -> None:
    fitted = []
    search = operate.operating_point

    def spy(docs: Sequence[score.Prepared], found: Mapping[str, Sequence[score.Found]]) -> operate.Point:
        fitted.append(found)
        return search(docs, found)

    monkeypatch.setattr(operate, "operating_point", spy)
    docs = corpus.g_validation(60)
    docs += [
        replace(d, id=f"t{d.id}", half="tab", entities=tuple(replace(e, direct=True) for e in d.entities)) for d in docs
    ]

    def prediction(name: str, step: int) -> dict[str, Any]:
        rows = {
            d.id: {
                "ms": 1.0,
                "spans": [(a, b, 1.0, "date") for a, b in d.allowed[::step]],
                "text": worker.fingerprint(d.text),
            }
            for d in docs
        }
        return {"system": name, "meta": {}, "docs": rows}

    names = {"lumen-main": 4, engine.NAME: 1, "a": 2, "b": 3}
    result = run.analyse(docs, [prediction(n, s) for n, s in names.items()])
    assert len(fitted) == 3
    assert result["systems"][engine.NAME]["setting"] == {"variant": "all", "threshold": 0.0, "per_label": {}}
    assert result["best_rival"] == "a"
    assert set(result["engine_minus_rival"]) == set(result["lumen_minus_rival"]) == {"a", "b"}
    assert result["engine_minus_rival"]["a"]["low"] > 0
    assert result["engine_floor_failures"] == []
    assert result["power"]["proxy_pair"] == ["a", "b"]
    assert result["engine_power"]["pair"] == [engine.NAME, "a"]
    for row in result["engine_types"].values():
        assert row["caught"] == row["entities"] and 0 < row["low"] < row["high"] == 1.0


def test_the_validation_data_is_the_same_everywhere() -> None:
    documents = generator.generate("validation", generator.VALIDATION_SEED, generator.VALIDATION_DOCUMENTS)
    joined = "\x00".join(d.text for d in documents).encode("utf-8")
    assert hashlib.sha256(joined).hexdigest() == VALIDATION_DIGEST


def test_tab_test_split_is_refused(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="dev and train"):
        corpus.tab_file("test", tmp_path)


def test_operating_point_takes_the_highest_recall_at_the_precision_floor() -> None:
    document = one("Ask Jane Doe now please", "Jane Doe")
    spans = {"d": [(4, 8, 0.9, "person"), (9, 12, 0.5, "person"), (13, 23, 0.2, "person")]}
    point = operate.operating_point([prepare(document)], spans)
    assert point.reaches and point.recall == 1.0 and point.precision == 1.0
    assert [s[:2] for s in point.setting.apply(spans)["d"]] == [(4, 8), (9, 12)]


def test_a_system_below_the_floor_keeps_its_most_precise_setting_and_is_marked() -> None:
    document = one("Ask Jane Doe now please", "Jane Doe")
    spans = {"d": [(0, 23, 1.0, "person")]}
    point = operate.operating_point([prepare(document)], spans)
    assert not point.reaches


def test_thresholds_are_fitted_per_label() -> None:
    document = one("Ask Jane Doe now please", "Jane Doe")
    spans = {"d": [(4, 12, 0.3, "name"), (13, 23, 0.6, "noise")]}
    point = operate.operating_point([prepare(document)], spans)
    assert point.recall == 1.0 and point.precision == 1.0


def test_paired_interval_holm_and_power() -> None:
    docs = [prepare(d) for d in corpus.g_validation(150)]
    ours = score.score_all(docs, {p.doc.id: found(*p.doc.allowed) for p in docs})
    theirs = score.score_all(docs, {p.doc.id: found(*p.doc.allowed[::2]) for p in docs})
    pair = operate.Pair(ours, theirs)
    result = operate.interval(pair, draws=500)
    assert 0 < result["low"] <= result["difference"] <= result["high"]
    power = operate.power(pair, [1260])
    assert 0 <= power["0.03"]["and_point_at_least_minimum"] <= power["0.03"]["lower_bound_above_zero"] <= 1
    assert operate.holm({"a": 0.01, "b": 0.04, "c": 0.03}) == {"a": 0.03, "c": 0.06, "b": 0.06}


def test_power_sensitivity_covers_sizes_halves_and_pairs() -> None:
    def halves(scores: list[score.DocScore]) -> list[score.DocScore]:
        return [
            replace(s, half="tab", entities=[replace(e, direct=True) for e in s.entities]) if i % 2 else s
            for i, s in enumerate(scores)
        ]

    docs = [prepare(d) for d in corpus.g_validation(150)]
    systems = {
        name: halves(score.score_all(docs, {p.doc.id: found(*p.doc.allowed[::step]) for p in docs}))
        for name, step in (("a", 1), ("b", 2), ("c", 3))
    }
    table = run.sensitivity(systems, "a", ["b", "c"], 1260)
    assert list(table["g_documents"]) == ["1260", "5040", "20000"]
    pair = operate.Pair(systems["a"], systems["b"])
    assert table["best_with"]["b"] == operate.power(pair, [1260, run.TAB_TEST_DOCUMENTS])
    assert table["g_documents"]["1260"] == table["best_with"]["b"]["0.03"]
    alone = table["half_alone_standard_error"]
    combined = table["best_with"]["b"]["standard_error"]
    assert alone["g"] > 0 and alone["tab"] > 0
    assert combined == pytest.approx((alone["g"] ** 2 + alone["tab"] ** 2) ** 0.5 / 2, rel=0.1)


def test_the_preregistration_pins_the_code_it_covers() -> None:
    text = PREREGISTRATION.read_text(encoding="utf-8")
    pinned = dict(re.findall(r"\| `([\w/.]+\.py)` \| `([0-9a-f]{64})` \|", text))
    assert set(pinned) == {f"pii/{n}.py" for n in ("templates", "generator", "corpus", "score", "operate", "worker")}
    for name, digest in pinned.items():
        assert generator.seed_from(PII.parent / name).to_bytes(32, "big").hex() == digest, name

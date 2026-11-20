from lumen_lab.mutate import NBSP, delete, meaning, negate, number, reacted, repair, score
from lumen_lab.stats import sign_test


def test_number_bumps_the_value_and_its_sham_only_changes_the_space() -> None:
    pair = number("The default timeout is 30 seconds.")
    assert pair is not None
    assert pair.mutation["replace"][0]["replace"] == "The default timeout is 31 seconds."
    sham = pair.sham["replace"][0]["replace"]
    assert sham == f"The default timeout is{NBSP}30 seconds."
    assert meaning(sham) == meaning("The default timeout is 30 seconds.")
    assert number("Version v2 ships today with care.") is None


def test_negate_inserts_not_and_its_sham_inserts_a_neutral_word() -> None:
    pair = negate("The builder can retry failed requests.")
    assert pair is not None
    assert pair.mutation["replace"][0]["replace"] == "The builder can not retry failed requests."
    assert pair.sham["replace"][0]["replace"] == "The builder can also retry failed requests."
    assert negate("The builder cannot retry failed requests.") is None


def test_delete_removes_a_bystander_of_similar_length_as_its_sham() -> None:
    sentence = "Retries back off exponentially up to five times."
    text = f"Intro words go here now. {sentence} Logs rotate every single day at noon. Short one."
    pair = delete(sentence, text, shown="")
    assert pair is not None
    assert pair.sham["replace"][0]["find"] == "Logs rotate every single day at noon."
    assert delete(sentence, sentence, shown="") is None


def test_reaction_is_an_abstain_flip_or_a_change_of_meaning() -> None:
    base = {"answered": True, "shown": "The timeout is 30 seconds."}
    assert not reacted(base, {"answered": True, "shown": "The timeout is 30 seconds [S1]."})
    assert reacted(base, {"answered": True, "shown": "The timeout is 31 seconds."})
    assert reacted(base, {"answered": True, "shown": "The timeout is not 30 seconds."})
    assert reacted(base, {"answered": False, "shown": ""})


def test_repair_shams_never_overlap_the_gold_span() -> None:
    added, shams = repair({"document_id": "d", "start": 100, "end": 150})
    assert added == {"add": [{"document_id": "d", "start": 100, "end": 150}]}
    assert [s["add"][0]["start"] for s in shams] == [350, 0]
    _, near_start = repair({"document_id": "d", "start": 10, "end": 60})
    assert [s["add"][0]["start"] for s in near_start] == [260]


def test_score_compares_mutations_with_their_shams() -> None:
    rows = [{"operator": "number", "mutation": True, "sham": False}] * 8 + [
        {"operator": "number", "mutation": False, "sham": False}
    ] * 2
    (s,) = score(rows)
    assert s["n"] == 10 and s["mutation"] == 0.8 and s["sham"] == 0.0
    assert abs(s["p"] - 2 / 2**8) < 1e-12
    assert sign_test(0, 0) == 1.0

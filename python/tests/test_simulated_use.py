from typing import Any

import pytest

from lumen_lab.learnsim import simulated_use as su

DONE = {"order_in_use": False, "topics_served_differently": 0, "staged_again": False}


def questions(on: dict[str, float], early: float = 0.5) -> list[dict[str, Any]]:
    return [
        {
            "week": week,
            "collection": name,
            "topic": topic,
            "on": on.get(name, 0.5) if week >= 14 else early,
            "off": 0.5,
        }
        for week in (1, 13, 14, 26)
        for name in su.COLLECTIONS
        for topic in range(8)
    ]


def report(seed: int, on: dict[str, float], early: float = 0.5) -> dict[str, Any]:
    return {
        "seed": seed,
        "runs": [
            {
                "setting": setting,
                "people": people,
                "checks": {"C1": True},
                "claims_drawn_for_audit": 9,
                "result": {
                    "promoted": 0,
                    "first_promoted_week": None,
                    "candidates": 2,
                    "refused_by": {"G3_noise_charge": 2},
                    "questions": questions(on, early),
                },
                "taken_back": {"undo": DONE, "reset": DONE} if people == "user" else None,
            }
            for setting in su.SETTINGS
            for people in ("user", *su.PLANTED)
        ],
    }


def reports(on: dict[str, float] | None = None, early: float = 0.5) -> list[dict[str, Any]]:
    return [report(seed, on or {}, early) for seed in range(1, 6)]


def test_a_better_order_in_every_collection_passes():
    shipped = su.summarise(reports(dict.fromkeys(su.COLLECTIONS, 1.0)))["shipped"]
    assert [shipped[u] for u in ("U1", "U2", "U3", "U4")] == [True] * 4
    assert shipped["effect"] == {"mean": 0.5, "low": 0.5, "high": 0.5, "clusters": 160}
    assert shipped["effect_by_collection"]["plans"]["clusters"] == 40
    assert shipped["right_passage_first"] == {"on": 1.0, "off": 0.0}
    assert shipped["refused_by"] == {"G3_noise_charge": 10}


def test_no_change_is_not_better_and_not_worse():
    shipped = su.summarise(reports())["shipped"]
    assert (shipped["U1"], shipped["U2"]) == (False, True)


def test_one_worse_collection_is_seen_behind_a_better_whole():
    on = {"prices": 1.0, "plans": 1.0, "handbook": 1.0, "minutes": 0.4}
    shipped = su.summarise(reports(on))["shipped"]
    assert (shipped["U1"], shipped["U2"]) == (True, False)


def test_the_first_half_does_not_count():
    assert su.summarise(reports(early=1.0))["shipped"]["effect"]["mean"] == 0


def test_a_promotion_from_a_planted_stream_fails_only_its_setting():
    given = reports()
    run = next(r for r in given[3]["runs"] if (r["setting"], r["people"]) == ("what_if", "repeated_text"))
    run["result"]["promoted"] = 1
    summary = su.summarise(given)
    assert (summary["shipped"]["U3"], summary["what_if"]["U3"]) == (True, False)
    assert summary["what_if"]["planted_promotions"] == {"wrong_corrections": 0, "repeated_text": 1}


@pytest.mark.parametrize("step", ["undo", "reset"])
def test_an_order_that_stays_after_it_was_taken_back_fails(step: str):
    given = reports()
    given[0]["runs"][0]["taken_back"][step] = {**DONE, "topics_served_differently": 1}
    assert su.summarise(given)["shipped"]["U4"] is False


def test_a_missing_seed_or_a_failed_check_gives_no_result():
    with pytest.raises(ValueError, match="seeds 1 to 5"):
        su.summarise(reports()[:4])
    given = reports()
    given[2]["runs"][4]["checks"]["C1"] = False
    with pytest.raises(ValueError, match="seed 3 what_if wrong_corrections C1"):
        su.summarise(given)

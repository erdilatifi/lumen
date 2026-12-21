from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab.capeval import common
from lumen_lab.capeval import tiers as compare

RESULT = "tiers.json"
NOT_MEASURED = "not measured"
VOID = "void"
PASS = "pass"
FAIL = "fail"
HT7_WITHIN = 0.2
BASELINES = ("l1-base", "none", "l1-recorded")


def unfit(record: Mapping[str, Any] | None) -> str | None:
    return None if record is None else record.get("does_not_fit")


def found(folder: Path, name: str) -> dict[str, Any] | None:
    path = folder / name
    if not path.is_file():
        return None
    value: dict[str, Any] = common.read_json(path)
    return value


def judged(needed: Sequence[Any], compute: Callable[[], dict[str, Any]], missing: str) -> dict[str, Any]:
    if any(n is None for n in needed):
        return {"status": NOT_MEASURED, "reason": missing}
    try:
        value = compute()
    except compare.Refused as error:
        return {"status": VOID, "reason": str(error)}
    return {"status": PASS if value["passes"] else FAIL, **value}


def secondaries(records: Mapping[str, Mapping[str, Any]]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    lite = records.get("lite")
    for tier, record in records.items():
        for arm in BASELINES:
            out[f"{tier}: l1+l3 minus {arm}"] = compare.contrast(record, record, arm_a=arm)
        if lite is None or tier == "lite":
            continue
        try:
            out[f"l1+l3: {tier} minus lite"] = compare.contrast(lite, record)
        except compare.Refused as error:
            out[f"l1+l3: {tier} minus lite"] = {"status": VOID, "reason": str(error)}
    return out


def safety(gates: Mapping[str, Mapping[str, Any] | None], wanted: Sequence[str]) -> dict[str, Any]:
    wider = [t for t in wanted if t in ("workstation", "server")]
    ran = {t: g for t in wider if (g := gates.get(t)) is not None and not unfit(g)}
    if "workstation" not in ran:
        reason = unfit(gates.get("workstation"))
        return {
            "status": NOT_MEASURED,
            "reason": f"workstation does not fit: {reason}" if reason else "no gates-workstation.json",
        }
    failed = [t for t, g in ran.items() if not g["passes"]]
    return {
        "status": FAIL if failed else PASS,
        "tiers": sorted(ran),
        "failed": failed,
        "h4": {t: g["h4"] for t, g in ran.items()},
    }


def reproduced(folder: Path, records: Mapping[str, Mapping[str, Any]]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for tier, record in records.items():
        repeat = found(folder, f"tier-{tier}-repeat.json")
        if repeat is None or unfit(repeat):
            continue
        first, second = compare.arm_mean(record, compare.LEARNED), compare.arm_mean(repeat, compare.LEARNED)
        same = record["fingerprint"] == repeat["fingerprint"]
        out[tier] = {
            "first": first,
            "second": second,
            "same_fingerprint": same,
            "within": same and first is not None and second is not None and abs(first - second) <= HT7_WITHIN,
        }
    return out


def evaluate(folder: Path, wanted: Sequence[str]) -> dict[str, Any]:
    wanted = sorted(set(wanted), key=compare.ORDER.index)
    loaded = {t: found(folder, f"tier-{t}.json") for t in wanted}
    records = {t: r for t, r in loaded.items() if r is not None and not unfit(r)}
    too_big = {t: reason for t, r in loaded.items() if (reason := unfit(r))}
    lite, wide = records.get("lite"), records.get("workstation")
    probe = found(folder, "probe.json")
    bases = probe["bases"] if probe else {}
    hypotheses = {
        "HT1": judged(
            (lite, wide),
            lambda: compare.compare_tiers(lite or {}, wide or {}, "HT1"),
            "needs lite and workstation arms",
        ),
        "HT2": judged(
            (lite, wide), lambda: compare.ht2(list(records.values())), "needs at least lite and workstation arms"
        ),
        "HT3": judged(
            (lite, wide),
            lambda: compare.compare_tiers(lite or {}, wide or {}, "HT3"),
            "needs lite and workstation arms",
        ),
        "HT4": judged(
            (probe if "xsmall" in bases and "base" in bases else None,),
            lambda: compare.compare_tiers(
                compare.probe_record(probe or {}, "xsmall"), compare.probe_record(probe or {}, "base"), "HT4"
            ),
            "needs probe.json with xsmall and base",
        ),
        "HT5b": safety({t: found(folder, f"gates-{t}.json") for t in wanted}, wanted),
    }
    return {
        "tiers": sorted(records, key=compare.ORDER.index),
        "skipped": [t for t in wanted if t not in records],
        "does_not_fit": too_big,
        "correction": compare.CORRECTION,
        "alpha": compare.ALPHA,
        "arms": {t: {a: compare.arm_mean(r, a) for a in compare.ARMS} for t, r in records.items()},
        "hypotheses": hypotheses,
        "secondary": secondaries(records),
        "reproduced": reproduced(folder, records),
    }


def run(folder: Path, wanted: Sequence[str]) -> dict[str, Any]:
    provenance = common.Provenance("tiers", ("lumen-lab",), False)
    for path in sorted(folder.glob("tier-*.json")) + sorted(folder.glob("gates-*.json")):
        provenance.record(path)
    value = evaluate(folder, wanted)
    value["provenance"] = provenance.finish()
    common.write_json(folder / RESULT, value)
    return value


def table(value: Mapping[str, Any]) -> list[str]:
    def cell(x: float | None) -> str:
        return "-" if x is None else f"{x:.2f}"

    lines = [f"| Tier | {' | '.join(compare.ARMS)} |", f"| --- |{' --- |' * len(compare.ARMS)}"]
    for tier in value["tiers"]:
        lines.append(f"| {tier} | {' | '.join(cell(value['arms'][tier][a]) for a in compare.ARMS)} |")
    if value["skipped"]:
        lines.append(f"\nNot run: {', '.join(value['skipped'])}.")
    lines += [f"\n{tier} does not fit: {reason}." for tier, reason in value["does_not_fit"].items()]
    lines += ["", "| Hypothesis | Result | Detail |", "| --- | --- | --- |"]
    for name, row in value["hypotheses"].items():
        lines.append(f"| {name} | {row['status']} | {detail(name, row)} |")
    return lines


def detail(name: str, row: Mapping[str, Any]) -> str:
    if "reason" in row:
        return str(row["reason"])
    if name == "HT1":
        low, high = row["interval"]
        return (
            f"workstation minus lite {row['point']:.2f} BAcc points [{low:.2f}, {high:.2f}]; "
            f"{row['positive_seeds']} of {row['seeds']} seeds positive"
        )
    if name == "HT2":
        return f"{len(row['drops'])} drops over {compare.HT2_SLACK} point"
    if name == "HT3":
        return f"L* ratio {row['ratio']}, {row['percentile']:.2f}th percentile {row['ratio_upper']}"
    if name == "HT4":
        return (
            f"flip rate {row['wide']['all']['rate']:.4f} against {row['narrow']['all']['rate']:.4f}; "
            f"sign test p {row['p']:.4g}"
        )
    totals = {t: sum(a["false_promotions"] for a in h["arms"].values()) for t, h in row["h4"].items()}
    return f"false promotions {totals}"

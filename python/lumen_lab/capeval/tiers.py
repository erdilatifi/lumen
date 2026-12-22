import hashlib
import itertools
import json
import math
import random
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab.aggrefact import balanced_accuracy
from lumen_lab.capeval import common, stats
from lumen_lab.paths import ROOT

FAMILY = 0.05
FAMILY_HYPOTHESES = ("HT1", "HT3", "HT4")
CORRECTION = "Bonferroni"
ALPHA = FAMILY / len(FAMILY_HYPOTHESES)
DRAWS = 1_000
RESAMPLER_SEED = 0
Z95 = 1.959963984540054
ORDER = ("lite", "standard", "workstation", "server")
ARMS = ("none", "l1-recorded", "l1-base", "l3", "l1+l3")
LEARNED = "l1+l3"
MUST_MATCH = ("split_sha256", "data_sha256", "seeds")
HT1_GAIN = 1.0
HT2_SLACK = 0.5
HT3_RATIO = 0.7
HT3_GAIN = 1.0
HT3_COVERAGE = 0.95
HT3_SAMPLERS = ("random", "active+audit")
HT3_CHECKPOINTS = ("100", "250", "500", "1000", "2000", "all")
HT4_RATIO = 0.5
RECORDED_S7 = "benchmarks/results/learnsim/linux-s7.json"
REPRODUCED_ARMS = ("l1-recorded", "l1-base", "l1+l3")


class Refused(ValueError):
    pass


tier_of = common.tier_of


def digest(value: Any) -> str:
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def check_same(a: Mapping[str, Any], b: Mapping[str, Any]) -> None:
    for key in MUST_MATCH:
        if a.get(key) is None or a.get(key) != b.get(key):
            raise Refused(f"the {tier_of(a)} and {tier_of(b)} records differ or lack {key}; the comparison is void")


def keyed(record: Mapping[str, Any]) -> dict[tuple[int, str], Mapping[str, Any]]:
    return {(cell["seed"], cell["collection"]): cell for cell in record["cells"]}


def bacc(labels: Sequence[int], preds: Sequence[int]) -> float | None:
    value = balanced_accuracy(list(labels), list(preds))
    return None if value is None else 100 * value


def bits(text: str) -> list[int]:
    return [int(c) for c in text]


def mean_of(values: Sequence[float | None]) -> float | None:
    found = [v for v in values if v is not None]
    return stats.mean(found) if found else None


def arm_mean(record: Mapping[str, Any], arm: str) -> float | None:
    return mean_of([bacc(bits(c["labels"]), bits(c["preds"][arm])) for c in record["cells"]])


def paired_cells(a: Mapping[str, Any], b: Mapping[str, Any]) -> list[tuple[int, Mapping[str, Any], Mapping[str, Any]]]:
    left, right = keyed(a), keyed(b)
    if left.keys() != right.keys():
        raise Refused("the two records hold different collection and seed pairs; the comparison is void")
    out = []
    for key in sorted(left):
        x, y = left[key], right[key]
        if x["index"] != y["index"] or x["labels"] != y["labels"]:
            raise Refused(f"the eval claims of {key} differ between the two records; the comparison is void")
        out.append((key[0], x, y))
    return out


def contrast(
    a: Mapping[str, Any],
    b: Mapping[str, Any],
    arm_a: str = LEARNED,
    arm_b: str = LEARNED,
    draws: int = DRAWS,
    seed: int = RESAMPLER_SEED,
    alpha: float = ALPHA,
) -> dict[str, Any]:
    check_same(a, b)
    cells = [(s, bits(x["labels"]), bits(x["preds"][arm_a]), bits(y["preds"][arm_b])) for s, x, y in paired_cells(a, b)]

    def differences(picks: Callable[[int], Sequence[int]]) -> list[tuple[int, float]]:
        out = []
        for s, labels, left, right in cells:
            at = picks(len(labels))
            chosen = [labels[i] for i in at]
            low, high = bacc(chosen, [left[i] for i in at]), bacc(chosen, [right[i] for i in at])
            if low is not None and high is not None:
                out.append((s, high - low))
        return out

    found = differences(lambda n: range(n))
    rng = random.Random(f"tiers:{seed}")
    sampled = [
        stats.mean([d for _, d in differences(lambda n: [rng.randrange(n) for _ in range(n)])]) for _ in range(draws)
    ]
    low, high = stats.interval(sampled, alpha)
    per_seed = {s: stats.mean([d for t, d in found if t == s]) for s in sorted({s for s, _ in found})}
    return {
        "point": stats.mean([d for _, d in found]),
        "interval": [low, high],
        "alpha": alpha,
        "draws": draws,
        "resampler_seed": seed,
        "pairs": len(found),
        "per_seed": {str(s): v for s, v in per_seed.items()},
        "positive_seeds": sum(v > 0 for v in per_seed.values()),
        "seeds": len(per_seed),
    }


def ht1(a: Mapping[str, Any], b: Mapping[str, Any], draws: int = DRAWS) -> dict[str, Any]:
    found = contrast(a, b, draws=draws)
    needed = found["seeds"] - 1 if found["seeds"] == 5 else found["seeds"]
    passes = found["point"] >= HT1_GAIN and found["interval"][0] > 0 and found["positive_seeds"] >= needed
    return {**found, "needed_positive_seeds": needed, "passes": passes}


def ht2(records: Sequence[Mapping[str, Any]]) -> dict[str, Any]:
    ran = sorted(records, key=lambda r: ORDER.index(tier_of(r)))
    for later in ran[1:]:
        check_same(ran[0], later)
    means = {tier_of(r): arm_mean(r, LEARNED) for r in ran}
    drops = []
    for before, after in itertools.pairwise(ran):
        low, high = means[tier_of(before)], means[tier_of(after)]
        if low is None or high is None:
            raise Refused("a record has no scorable collection")
        if high < low - HT2_SLACK:
            drops.append([tier_of(before), tier_of(after), high - low])
    return {
        "mean_bacc": means,
        "drops": drops,
        "skipped": [t for t in ORDER if t not in means],
        "passes": len(ran) > 1 and not drops,
    }


def labels_to_target(runs: Sequence[Mapping[str, Any]], target: float) -> float:
    for point in HT3_CHECKPOINTS:
        if all(point in run["curve"] for run in runs):
            value = mean_of([v for run in runs for v in run["curve"][point]])
            if value is not None and value >= target:
                return float(round(stats.mean([run["labels"] for run in runs]))) if point == "all" else float(point)
    return math.inf


def target_of(runs: Sequence[Mapping[str, Any]]) -> float:
    value = mean_of([v for run in runs for v in run["target_parts"]])
    if value is None:
        raise Refused("no scorable collection for the label-efficiency target")
    return value + HT3_GAIN


def reached(record: Mapping[str, Any], sampler: str, picks: Sequence[int]) -> float:
    samplers = record["h3"]["samplers"]
    target = target_of([samplers["active+audit"][i] for i in picks])
    return labels_to_target([samplers[sampler][i] for i in picks], target)


def label_ratio(narrow: float, wide: float) -> float:
    if math.isinf(wide):
        return math.inf
    return 0.0 if math.isinf(narrow) else wide / narrow


def upper_percentile(values: Sequence[float], q: float) -> float:
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, math.ceil(q * (len(ordered) - 1)))]


def ht3(a: Mapping[str, Any], b: Mapping[str, Any], draws: int = DRAWS, seed: int = RESAMPLER_SEED) -> dict[str, Any]:
    check_same(a, b)
    every = list(range(len(a["seeds"])))
    narrow, wide = reached(a, "active+audit", every), reached(b, "active+audit", every)
    rng = random.Random(f"tiers:ht3:{seed}")
    ratios = []
    for _ in range(draws):
        picks = [rng.randrange(len(every)) for _ in every]
        ratios.append(label_ratio(reached(a, "active+audit", picks), reached(b, "active+audit", picks)))
    point = label_ratio(narrow, wide)
    upper = upper_percentile(ratios, 1 - ALPHA)
    samplers = {}
    for record in (a, b):
        active, unguided = reached(record, "active+audit", every), reached(record, "random", every)
        coverage = record["h3"]["audit_coverage"]
        samplers[tier_of(record)] = {
            "active": finite(active),
            "random": finite(unguided),
            "audit_coverage": coverage,
            "passes": math.isfinite(active) and active <= HT3_RATIO * unguided and coverage >= HT3_COVERAGE,
        }
    return {
        "labels_to_target": {tier_of(a): finite(narrow), tier_of(b): finite(wide)},
        "ratio": finite(point),
        "ratio_upper": finite(upper),
        "percentile": 100 * (1 - ALPHA),
        "draws": draws,
        "resampler_seed": seed,
        "samplers": samplers,
        "passes": point <= HT3_RATIO and upper <= HT3_RATIO,
    }


def finite(value: float) -> float | str:
    return "never" if math.isinf(value) else value


def sign_test(positive: int, total: int) -> float:
    return float(sum(math.comb(total, k) for k in range(positive, total + 1)) / 2**total)


def wilson(successes: int, total: int) -> list[float]:
    if total == 0:
        return [0.0, 1.0]
    rate = successes / total
    scale = 1 + Z95**2 / total
    centre = (rate + Z95**2 / (2 * total)) / scale
    half = Z95 * math.sqrt(rate * (1 - rate) / total + Z95**2 / (4 * total**2)) / scale
    return [max(0.0, centre - half), min(1.0, centre + half)]


def rate(record: Mapping[str, Any], key: str = "flips_by_claim", tokens: str = "tokens") -> dict[str, Any]:
    flips = sum(record[key].values())
    total = len(record[key]) * record[tokens]
    return {"flips": flips, "pairs": total, "rate": flips / total if total else 0.0, "wilson95": wilson(flips, total)}


def ht4(a: Mapping[str, Any], b: Mapping[str, Any]) -> dict[str, Any]:
    check_same(a, b)
    narrow, wide = a["flips_by_claim"], b["flips_by_claim"]
    if narrow.keys() != wide.keys() or a["tokens"] != b["tokens"]:
        raise Refused("the two probes hold different claims or token counts; the comparison is void")
    differences = [narrow[c] - wide[c] for c in narrow]
    positive, nonzero = sum(d > 0 for d in differences), sum(d != 0 for d in differences)
    p = sign_test(positive, nonzero)
    left, right = rate(a), rate(b)
    out = {
        "narrow": {"base": a["base"], "all": left, "first3": rate(a, "flips_first3_by_claim", "first_tokens")},
        "wide": {"base": b["base"], "all": right, "first3": rate(b, "flips_first3_by_claim", "first_tokens")},
        "positive": positive,
        "nonzero": nonzero,
        "p": p,
        "alpha": ALPHA,
        "passes": right["rate"] <= HT4_RATIO * left["rate"] and p < ALPHA,
    }
    return out


def probe_record(probe: Mapping[str, Any], base: str) -> dict[str, Any]:
    found = probe["bases"][base]
    return {
        "base": base,
        "seeds": [probe["seed"]],
        "tokens": len(probe["tokens"]),
        "first_tokens": min(3, len(probe["tokens"])),
        "split_sha256": digest(sorted(found["flips_by_claim"])),
        "data_sha256": probe.get("data_sha256"),
        "flips_by_claim": found["flips_by_claim"],
        "flips_first3_by_claim": found["flips_first3_by_claim"],
    }


def compare_tiers(a: Mapping[str, Any], b: Mapping[str, Any], hypothesis: str) -> dict[str, Any]:
    if hypothesis == "HT1":
        return ht1(a, b)
    if hypothesis == "HT2":
        return ht2([a, b])
    if hypothesis == "HT3":
        return ht3(a, b)
    if hypothesis == "HT4":
        return ht4(a, b)
    raise Refused(f"no tier comparison is registered as {hypothesis}")


def reproduces_h2(record: Mapping[str, Any], recorded: Path = ROOT / RECORDED_S7) -> dict[str, Any]:
    reference = common.read_json(recorded)["s7"]["h2"]["mean_bacc"]
    found = {arm: arm_mean(record, arm) for arm in REPRODUCED_ARMS}
    rows = {}
    for arm, value in found.items():
        same = value is not None and f"{value:.2f}" == f"{reference[arm]:.2f}"
        rows[arm] = {"found": value, "recorded": reference[arm], "same": same}
    return {"recorded": common.relative(recorded), "arms": rows, "passes": all(r["same"] for r in rows.values())}

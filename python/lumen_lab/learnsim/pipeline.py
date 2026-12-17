import random
from dataclasses import dataclass, field
from typing import Any

from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, Collection
from lumen_lab.learnsim.labellers import Labeller, answer, build_pool

SAMPLERS = ("random", "active", "active+audit")
MAX_VOTES = 3
BANDS = 3
BAND_EDGES = (0.215, 0.484)


def band_of(difficulty: float) -> int:
    return sum(difficulty >= edge for edge in BAND_EDGES)


@dataclass(frozen=True)
class Config:
    seed: int = 0
    budget: int | None = 10
    sampler: str = "active+audit"
    team: bool = True
    labellers: int = 20
    spammer_share: float = 0.1
    adversary: str | None = None
    adversary_share: float = 0.0
    control_rate: float = 0.15
    gap: float = 0.6
    control_gap: float = 0.0
    control_spread: float = 0.0
    banded: bool = False
    honest_mean: float = 16 / 18
    prior_sensitivity: float = 0.9
    prior_specificity: float = 0.9
    prior_strength: float = 10.0
    threshold: float = 0.95
    rereview: float = 0.2
    audit_p: float = 0.02
    day_claims: int = 200
    max_days: int = 60
    target: int = 0
    hard_rule: str | None = None


@dataclass
class Item:
    collection: int
    claim: Claim
    audit_p: float
    active_p: float
    audit_drawn: bool
    active_drawn: bool
    difficulty: float
    votes: list[tuple[int, bool]] = field(default_factory=list)
    status: str = "pending"
    trusted: bool | None = None
    pessimistic: float = 0.0
    released_day: int | None = None
    released: bool = False
    history: list[tuple[int, str, bool | None, float, int]] = field(default_factory=list)


@dataclass
class DayBatch:
    day: int
    arrivals: dict[int, list[Claim]]
    trusted: dict[int, list[tuple[Claim, bool]]]
    served: dict[int, list[tuple[Claim, bool]]]
    reviews: int
    controls: int
    audit: dict[int, set[int]] = field(default_factory=dict)


@dataclass
class Trace:
    config: Config
    collections: list[str]
    batches: list[DayBatch]
    items: list[Item]
    pool: list[Labeller]
    stream_units: list[tuple[int, Claim, float, float, bool, bool]]
    fit_calls: int
    controls: list[dict[str, int]] = field(default_factory=list)
    influence: dict[str, Any] = field(default_factory=dict)

    def summary(self) -> dict[str, Any]:
        drawn = len(self.items)
        trusted = [i for i in self.items if i.status == "trusted"]
        wrong = sum(1 for i in trusted if i.trusted != bool(i.claim.label))
        voted = [i for i in self.items if i.votes]
        return {
            "drawn": drawn,
            "voted": len(voted),
            "trusted": len(trusted),
            "trusted_wrong": wrong,
            "trusted_error": wrong / len(trusted) if trusted else None,
            "trusted_share": len(trusted) / drawn if drawn else None,
            "reviews": sum(b.reviews for b in self.batches),
            "controls": sum(b.controls for b in self.batches),
            "days": len(self.batches),
            "fit_calls": self.fit_calls,
            "released": sum(1 for i in self.items if i.released),
            "deferred": sum(1 for i in self.items if i.status == "trusted" and not i.released),
            "max_labeller_share": self.influence.get("max_share"),
            "labeller_limit": self.influence.get("limit"),
        }


def uncertainty(claim: Claim) -> float:
    return 1 - abs(2 * claim.score - 1)


def draw_probabilities(cfg: Config, collection: Collection) -> tuple[float, dict[int, float]]:
    audit = cfg.audit_p if cfg.sampler == "active+audit" else 0.0
    if cfg.budget is None:
        return audit, {c.index: 1.0 for c in collection.stream}
    target = max(cfg.budget - audit * cfg.day_claims, 0.0) / cfg.day_claims
    if cfg.sampler == "random":
        return audit, {c.index: min(1.0, target) for c in collection.stream}
    mean = sum(uncertainty(c) for c in collection.stream) / max(len(collection.stream), 1)
    mean = mean or 1.0
    return audit, {c.index: min(1.0, target * uncertainty(c) / mean) for c in collection.stream}


def fit_payload(
    cfg: Config,
    items: list[Item],
    votes_by_labeller: list[dict[str, int]],
    pool_size: int,
    band_tallies: list[list[dict[str, int]]] | None = None,
) -> tuple[dict[str, Any], list[int]]:
    voted = [n for n, item in enumerate(items) if item.votes]
    index = {n: k for k, n in enumerate(voted)}
    payload: dict[str, Any] = {
        "items": [
            {
                "group": items[n].collection,
                "audit": items[n].audit_drawn,
                "champion_supported": bool(items[n].claim.pred),
                "excluded": False,
            }
            for n in voted
        ],
        "votes": [
            {"item": index[n], "labeller": labeller, "supported": supported, "blind": True}
            for n in voted
            for labeller, supported in items[n].votes
        ],
        "controls": [dict(votes_by_labeller[k], natural=0) for k in range(pool_size)],
        "prior": {
            "sensitivity": cfg.prior_sensitivity,
            "specificity": cfg.prior_specificity,
            "strength": cfg.prior_strength,
        },
        "threshold": cfg.threshold,
        "rereview": cfg.rereview,
        "miss_delta": 0.05,
        "pessimism": 0.05,
        "max_iterations": 500,
    }
    if band_tallies is not None:
        entries = payload["items"]
        rows = payload["controls"]
        for position, n in enumerate(voted):
            entries[position]["band"] = band_of(items[n].difficulty)
        for k, control in enumerate(rows):
            control["bands"] = [dict(cell) for cell in band_tallies[k]]
    return payload, voted


def carriers(item: Item) -> list[int]:
    agreeing = {k for k, said in item.votes if said == item.trusted}
    return sorted(agreeing or {k for k, _ in item.votes})


def cap_row(seed: int, n: int, item: Item, fixed: bool) -> dict[str, Any]:
    return {
        "weight": 1.0,
        "labellers": carriers(item),
        "order": random.Random(f"{seed}:cap:{n}").random(),
        "fixed": fixed,
    }


def admit(cfg: Config, cli: LumenCli, items: list[Item], released: list[int], waiting: list[int]) -> list[int]:
    if not waiting:
        return []
    rows = [cap_row(cfg.seed, n, items[n], True) for n in released]
    rows += [cap_row(cfg.seed, n, items[n], False) for n in waiting]
    keep = cli.cap(rows)["keep"][len(released) :]
    return [n for n, kept in zip(waiting, keep, strict=True) if kept]


def simulate(collections: list[Collection], cfg: Config, cli: LumenCli) -> Trace:
    rng = random.Random(f"{cfg.seed}:pipeline")
    solo = not cfg.team
    pool = build_pool(
        1 if solo else cfg.labellers,
        random.Random(f"{cfg.seed}:pool"),
        cfg.honest_mean,
        0.0 if solo else cfg.spammer_share,
        None if solo else cfg.adversary,
        0.0 if solo else cfg.adversary_share,
        cfg.target,
    )
    audits: list[float] = []
    actives: list[dict[int, float]] = []
    for collection in collections:
        audit, active = draw_probabilities(cfg, collection)
        audits.append(audit)
        actives.append(active)
    controls = [{"tp": 0, "fn": 0, "tn": 0, "fp": 0} for _ in pool]
    band_tallies = [[{"tp": 0, "fn": 0, "tn": 0, "fp": 0} for _ in range(BANDS)] for _ in pool]
    items: list[Item] = []
    queues: list[list[int]] = [[] for _ in collections]
    followups: list[list[int]] = [[] for _ in collections]
    batches: list[DayBatch] = []
    units: list[tuple[int, Claim, float, float, bool, bool]] = []
    longest = max(len(c.stream) for c in collections)
    fit_calls = 0
    released: list[int] = []
    waiting: list[int] = []
    for day in range(cfg.max_days):
        arrivals: dict[int, list[Claim]] = {}
        for c, collection in enumerate(collections):
            fresh = collection.stream[day * cfg.day_claims : (day + 1) * cfg.day_claims]
            arrivals[c] = fresh
            drawn_now = []
            for claim in fresh:
                audit_drawn = rng.random() < audits[c]
                active_drawn = rng.random() < actives[c][claim.index]
                units.append((c, claim, audits[c], actives[c][claim.index], audit_drawn, active_drawn))
                if audit_drawn or active_drawn:
                    difficulty = abs(random.Random(f"{cfg.seed}:difficulty:{c}:{claim.index}").gauss(0, 0.5))
                    items.append(
                        Item(c, claim, audits[c], actives[c][claim.index], audit_drawn, active_drawn, difficulty)
                    )
                    drawn_now.append(len(items) - 1)
            drawn_now.sort(key=lambda n: not items[n].audit_drawn)
            queues[c].extend(drawn_now)
        audited = {
            c: {items[n].claim.index for n in queues[c] if items[n].audit_drawn} for c in range(len(collections))
        }
        reviews = 0
        planted = 0
        served: dict[int, list[tuple[Claim, bool]]] = {c: [] for c in range(len(collections))}
        for c in range(len(collections)):
            queue = followups[c] + queues[c]
            followups[c] = []
            queues[c] = []
            slots = cfg.budget
            while queue and (slots is None or slots > 0):
                plant = rng.random() < cfg.control_rate
                if plant:
                    k = rng.randrange(len(pool))
                    truth = rng.random() < 0.5
                    spread = abs(rng.gauss(0, cfg.control_spread)) if cfg.control_spread > 0 else 0.0
                    shift = cfg.control_gap + spread
                    said = answer(pool[k], truth, rng, False, c, cfg.gap, shift)
                    cell = ("tp" if said else "fn") if truth else ("fp" if said else "tn")
                    controls[k][cell] += 1
                    band_tallies[k][band_of(spread)][cell] += 1
                    planted += 1
                    if slots is not None:
                        slots -= 1
                    continue
                n = queue.pop(0)
                item = items[n]
                candidates = [k for k in range(len(pool)) if all(k != voter for voter, _ in item.votes)]
                if not candidates:
                    continue
                k = rng.choice(candidates)
                said = answer(pool[k], bool(item.claim.label), rng, True, c, cfg.gap, item.difficulty)
                item.votes.append((k, said))
                reviews += 1
                if len(item.votes) == 1:
                    served[c].append((item.claim, bool(item.claim.label)))
                if slots is not None:
                    slots -= 1
            queues[c] = queue
        trusted: dict[int, list[tuple[Claim, bool]]] = {c: [] for c in range(len(collections))}
        entered: list[int] = []
        if any(item.votes for item in items):
            payload, voted = fit_payload(cfg, items, controls, len(pool), band_tallies if cfg.banded else None)
            output = cli.fit(payload)
            fit_calls += 1
            for position, decision in enumerate(output["decisions"]):
                item = items[voted[position]]
                before = item.status
                item.status = decision["status"]
                if item.status == "trusted" and cfg.hard_rule and band_of(item.difficulty) == BANDS - 1:
                    given = {value for _, value in item.votes}
                    if len(item.votes) < 2:
                        item.status = "needs_second_label"
                    elif cfg.hard_rule == "unanimous" and len(given) > 1:
                        item.status = "adjudicate"
                if item.status == "trusted":
                    item.trusted = bool(decision["supported"])
                    item.pessimistic = output.get("pessimistic", [0.0] * len(voted))[position]
                    if item.released_day is None:
                        item.released_day = day
                    if before != "trusted":
                        entered.append(voted[position])
                elif (
                    not solo
                    and item.status in ("pending", "needs_second_label", "adjudicate")
                    and len(item.votes) < MAX_VOTES
                ):
                    followups[item.collection].append(voted[position])
                state = item.trusted if item.status == "trusted" else None
                item.history.append((day, item.status, state, item.pessimistic, len(item.votes)))
        queued = list(dict.fromkeys([*waiting, *entered]))
        queued = [n for n in queued if items[n].status == "trusted"]
        again = [n for n in queued if items[n].released]
        fresh_ids = [n for n in queued if not items[n].released]
        admitted = fresh_ids if solo else admit(cfg, cli, items, released, fresh_ids)
        taken = set(admitted)
        waiting = [n for n in fresh_ids if n not in taken]
        for n in sorted([*again, *admitted], key=queued.index):
            trusted[items[n].collection].append((items[n].claim, bool(items[n].trusted)))
            if not items[n].released:
                items[n].released = True
                released.append(n)
        batches.append(DayBatch(day, arrivals, trusted, served, reviews, planted, audited))
        arrived_all = (day + 1) * cfg.day_claims >= longest
        if arrived_all and not any(queues) and not any(followups):
            break
    influence: dict[str, Any] = {}
    if released and not solo:
        influence = cli.cap([cap_row(cfg.seed, n, items[n], True) for n in released])
    return Trace(cfg, [c.name for c in collections], batches, items, pool, units, fit_calls, controls, influence)

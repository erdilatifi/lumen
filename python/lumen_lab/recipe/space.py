import random
from dataclasses import asdict, dataclass, fields
from typing import Any

FORMAT = "lumen-recipe/1"
FIXED: dict[str, Any] = {
    "ltt_grid_step": 0.05,
    "active_weight": "uncertainty",
    "l3": {"option": "gates", "lora_rank": 8, "gamma": 1.0, "mu": 1.0, "nu": 0.01},
}
BOUNDS = {
    "prior_strength": (2.0, 50.0),
    "accept_threshold": (0.95, 0.99),
    "rereview": (0.05, 0.4),
    "eta": (0.001, 0.05),
    "audit_p": (0.02, 0.1),
}
FAMILIES = {
    "summarisation": ("AggreFact-CNN", "AggreFact-XSum", "TofuEval-MediaS", "TofuEval-MeetB"),
    "rag-qa": ("ExpertQA", "Lfqa", "RAGTruth"),
    "claim-check": ("ClaimVerify", "FactCheck-GPT", "Reveal", "Wice"),
}
STEPS = (0.5, 0.8, 1.25, 2.0)


@dataclass(frozen=True, order=True)
class Recipe:
    prior_strength: float = 10.0
    accept_threshold: float = 0.95
    rereview: float = 0.2
    eta: float = 0.005
    audit_p: float = 0.02

    def knobs(self) -> dict[str, float]:
        return asdict(self)


def clip(name: str, value: float) -> float:
    low, high = BOUNDS[name]
    return round(min(high, max(low, value)), 6)


def mutate(recipe: Recipe, rng: random.Random) -> Recipe:
    values = recipe.knobs()
    names = [f.name for f in fields(Recipe)]
    chosen = [n for n in names if rng.random() < 0.4] or [rng.choice(names)]
    for name in chosen:
        if name == "accept_threshold":
            values[name] = clip(name, values[name] + rng.choice((-0.01, 0.01, 0.02)))
        else:
            values[name] = clip(name, values[name] * rng.choice(STEPS))
    return Recipe(**values)


def family_of(subset: str) -> str | None:
    return next((name for name, members in FAMILIES.items() if subset in members), None)


def artefact(
    winner: Recipe,
    domains: dict[str, Recipe],
    evidence: dict[str, Any],
    generation: int = 2,
    parent: str | None = None,
) -> dict[str, Any]:
    return {
        "format": FORMAT,
        "generation": generation,
        "parent": parent,
        "knobs": winner.knobs(),
        "fixed": FIXED,
        "domains": {name: r.knobs() for name, r in sorted(domains.items())},
        "evidence": evidence,
    }

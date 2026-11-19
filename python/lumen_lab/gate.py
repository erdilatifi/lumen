import json
from dataclasses import dataclass
from pathlib import Path

from lumen_lab import stats

MAX_DROP = 0.03
ALPHA = 0.05
MAX_DRIFT = 0.1


@dataclass(frozen=True)
class Verdict:
    comparison: stats.Comparison
    baseline: float
    candidate: float
    shared: int
    missing: int
    reasons: tuple[str, ...]

    @property
    def passed(self) -> bool:
        return not self.reasons

    def markdown(self) -> str:
        d = self.comparison.delta
        status = "passed" if self.passed else "failed"
        lines = [
            f"### Retrieval quality gate: {status}",
            "",
            "| Recall@2k | Baseline | This change | Paired delta [95% CI] | P(not worse) | Permutation p | MDE |",
            "| --- | --- | --- | --- | --- | --- | --- |",
            f"| {self.shared} questions | {self.baseline:.3f} | {self.candidate:.3f} "
            f"| {d.mean:+.3f} [{d.low:+.3f}, {d.high:+.3f}] | {self.comparison.p_not_worse:.3f} "
            f"| {self.comparison.p_value:.3f} | {self.comparison.mde:.3f} |",
        ]
        if self.missing:
            lines.append(f"\n{self.missing} baseline questions were not in this run.")
        lines += [f"\n- {r}" for r in self.reasons]
        return "\n".join(lines)


def compare(candidate: dict[str, float], baseline: dict[str, float]) -> Verdict:
    shared = sorted(set(candidate) & set(baseline))
    if not shared:
        raise ValueError("no questions in common with the baseline")
    c = [candidate[q] for q in shared]
    b = [baseline[q] for q in shared]
    comparison = stats.paired(c, b)
    missing = len(baseline) - len(shared)
    reasons = []
    if comparison.p_not_worse < ALPHA:
        reasons.append(f"recall is significantly worse (one-sided p = {comparison.p_not_worse:.3f} < {ALPHA})")
    if comparison.delta.mean < -MAX_DROP:
        reasons.append(f"recall dropped {-comparison.delta.mean * 100:.1f} points, more than {MAX_DROP * 100:.0f}")
    if missing > len(baseline) * MAX_DRIFT:
        reasons.append(f"{missing} of {len(baseline)} baseline questions are missing; regenerate the baseline")
    return Verdict(comparison, sum(b) / len(b), sum(c) / len(c), len(shared), missing, tuple(reasons))


def load(path: Path) -> dict[str, float]:
    data: dict[str, float] = json.loads(path.read_text(encoding="utf-8"))["recall_at_budget"]
    return data


def save(path: Path, recall: dict[str, float], meta: dict[str, object]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    body = {**meta, "recall_at_budget": dict(sorted(recall.items()))}
    path.write_text(json.dumps(body, indent=1) + "\n", encoding="utf-8")

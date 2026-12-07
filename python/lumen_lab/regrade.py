from collections import Counter
from collections.abc import Iterable, Mapping, Sequence
from typing import Any

SUPPORTED = "supported"


def differs(row: Mapping[str, Any]) -> bool:
    verdicts = row.get("verdicts") or []
    return (
        not row.get("error")
        and not row.get("abstained")
        and "shown" not in row
        and any(v != SUPPORTED for v in verdicts)
        and any(v == SUPPORTED for v in verdicts)
    )


def shown_text(answer: str, checked: Sequence[Mapping[str, Any]]) -> str:
    chars = list(answer)

    def piece(a: int, b: int) -> str:
        a, b = min(a, len(chars)), min(b, len(chars))
        return "".join(chars[a : max(a, b)])

    kept = sorted((c for c in checked if c["verdict"] == SUPPORTED), key=lambda c: int(c["start"]))
    out: list[str] = []
    end: int | None = None
    for claim in kept:
        if end is not None:
            between = piece(end, int(claim["start"]))
            out.append("\n\n" if "\n\n" in between else "\n" if "\n" in between else " ")
        out.append(piece(int(claim["start"]), int(claim["end"])).strip())
        end = int(claim["end"])
    return "".join(out)


def changes(records: Iterable[Mapping[str, Any]]) -> Counter[tuple[str, str]]:
    return Counter((str(r["draft_verdict"]), str(r["shown_verdict"])) for r in records)


def report(
    runs: Sequence[str],
    records: Sequence[Mapping[str, Any]],
    blocked: Mapping[str, int],
    affected: Mapping[str, int],
    judge: str,
    header: Sequence[str],
) -> str:
    lines = [
        "# Answer quality: M23 answers regraded on the shown text",
        "",
        *header,
        f"- Judge: `{judge}`, the judge of the M23 runs, with the M23 prompt. Label type: model-judged.",
        "",
        "The M23 runs were graded on the full draft. With strict verification the reader saw only the supported "
        "sentences. Rows where every sentence was supported show the draft unchanged, and abstained or failed rows "
        "show no answer, so only shown rows with at least one sentence that is not `supported` can grade "
        "differently. Those rows are rebuilt from the stored trace with the rule of `verified_text` and graded again.",
        "",
        "| Run | Shown rows that differ from the draft | Regraded (dev tier) | Not regraded (test split outside dev) |",
        "| --- | --- | --- | --- |",
    ]
    for run in runs:
        done = sum(1 for r in records if r["run"] == run)
        lines.append(f"| {run} | {affected.get(run, 0)} | {done} | {blocked.get(run, 0)} |")
    lines += ["", "## Verdicts, draft against shown text", ""]
    if not records:
        lines.append("No dev-tier row differs from its draft.")
    else:
        lines += [
            "| Run | Case | Draft verdict | Shown verdict | Sentences dropped |",
            "| --- | --- | --- | --- | --- |",
        ]
        for r in records:
            lines.append(
                f"| {r['run']} | `{r['case_id'][:12]}` | {r['draft_verdict']} | {r['shown_verdict']} | {r['dropped']} |"
            )
        moved = sum(n for (a, b), n in changes(records).items() if a != b)
        lines += ["", f"Changed verdicts: {moved} of {len(records)}."]
    lines += [
        "",
        "Rows outside the dev tier are test-split rows of the confirm and sealed tiers. Regrading them sends held-out "
        "questions and reference answers to the judge, which the evaluation freeze forbids; lifting it is an owner "
        "decision. The same command with `--tiers dev confirm sealed --candidate ID --milestone ID` then "
        "regrades them in one step.",
        "",
    ]
    return "\n".join(lines)

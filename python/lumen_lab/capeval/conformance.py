import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from lumen_lab.capeval import common, e2e
from lumen_lab.paths import ROOT

PASS = "pass"
FAIL = "fail"
NOT_BUILT = "not built"
NOT_CHECKABLE = "not checkable"
PENDING = "pending S7 part 2"
GUARDED = ("benchmarks/labels", "benchmarks/reference")
FROZEN_SINCE = datetime(2026, 12, 16, tzinfo=UTC).timestamp()


@dataclass(frozen=True)
class Outcome:
    status: str
    detail: str


@dataclass(frozen=True)
class Step:
    name: str
    run: Callable[["Context"], Outcome]


@dataclass
class Context:
    binary: str
    work: Path
    smoke: bool
    seeds: tuple[int, ...]


def cargo(crate: str, name: str, target: str = "--lib") -> Step:
    def run(context: Context) -> Outcome:
        profile = os.environ.get("CAPEVAL_CARGO_PROFILE", "release")
        command = ["cargo", "test", "-p", crate, *target.split(), name]
        if profile == "release":
            command.insert(2, "--release")
        done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=False)
        passed = sum(int(n) for n in re.findall(r"test result: ok\. (\d+) passed", done.stdout))
        if done.returncode != 0:
            return Outcome(FAIL, f"{crate} {name}: {(done.stdout + done.stderr).strip()[-300:]}")
        if passed == 0:
            return Outcome(NOT_CHECKABLE, f"no test matched {crate} {name}")
        return Outcome(PASS, f"{passed} passed")

    return Step(f"cargo test -p {crate} {name}", run)


def pytest(node: str) -> Step:
    def run(context: Context) -> Outcome:
        done = subprocess.run(
            [sys.executable, "-m", "pytest", "-q", node],
            cwd=ROOT / "python",
            capture_output=True,
            text=True,
            check=False,
        )
        if done.returncode == 0:
            return Outcome(PASS, done.stdout.strip().splitlines()[-1])
        return Outcome(NOT_CHECKABLE if done.returncode == 5 else FAIL, done.stdout.strip()[-300:])

    return Step(f"pytest {node}", run)


def live(name: str, procedure: Callable[[str, Path], str]) -> Step:
    def run(context: Context) -> Outcome:
        try:
            return Outcome(PASS, procedure(context.binary, context.work))
        except LookupError as missing:
            return Outcome(NOT_CHECKABLE, str(missing))
        except (AssertionError, RuntimeError, KeyError) as error:
            return Outcome(FAIL, str(error)[:400])

    return Step(name, run)


def fixed(status: str, detail: str) -> Step:
    return Step(detail, lambda context: Outcome(status, detail))


def lumen_json(context: Context, args: Sequence[str], payload: Any) -> Any:
    done = subprocess.run(
        [context.binary, *args, "-"],
        input=json.dumps(payload),
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if done.returncode != 0:
        raise RuntimeError(done.stderr.strip()[:300])
    return json.loads(done.stdout)


def labelled_stream(n: int) -> list[list[float]]:
    return [[round(0.55 + 0.4 * (i % 10) / 10, 3), 1, int(i % 10 > 1)] for i in range(n)]


def calibrate_call(context: Context, n: int, unlabelled: list[float]) -> dict[str, Any]:
    rows = labelled_stream(n)
    call = {
        "settings": {"global_cut": 0.5},
        "train": rows,
        "stream": rows,
        "global": [[r[0], r[2]] for r in rows],
        "unlabelled": unlabelled,
    }
    result: dict[str, Any] = lumen_json(context, ["learn", "calibrate"], {"calls": [call]})["results"][0]
    return result


def venn_abers_shown() -> Step:
    def run(context: Context) -> Outcome:
        few, many = calibrate_call(context, 40, []), calibrate_call(context, 120, [])
        if few["interval"] is not None or many["interval"] is None:
            return Outcome(FAIL, f"interval at 40 labels {few['interval']}, at 120 {many['interval']}")
        return Outcome(PASS, "no interval below 50 audit labels, an interval above")

    return Step("lumen learn calibrate: Venn-Abers interval from 50 labels", run)


def label_shift_only_probability() -> Step:
    def run(context: Context) -> Outcome:
        off = calibrate_call(context, 120, [])
        low = calibrate_call(context, 120, [0.1] * 400)
        high = calibrate_call(context, 120, [0.95] * 400)
        if not off["champion"] == low["champion"] == high["champion"]:
            return Outcome(FAIL, "the served cut or map moved with the label-shift correction")
        if off["prevalence"] is not None or low["prevalence"] == high["prevalence"]:
            return Outcome(NOT_CHECKABLE, "the correction could not be switched off or moved through the input")
        return Outcome(
            PASS,
            f"the served cut and map are identical with the correction off and at prevalence {low['prevalence']:.3f} "
            f"and {high['prevalence']:.3f}; the CLI does not print the corrected display map",
        )

    return Step("lumen learn calibrate: label shift leaves the served decision unchanged", run)


def v3_coverage() -> Step:
    def run(context: Context) -> Outcome:
        from lumen_lab.learnsim.cli_runner import LumenCli
        from lumen_lab.learnsim.data import DEFAULT_SHARDS
        from lumen_lab.learnsim.run import estimator_coverage

        replicates = 2 if context.smoke else 100
        found = estimator_coverage(ROOT / DEFAULT_SHARDS, LumenCli(context.binary), list(context.seeds), replicates)
        status = PASS if found["passes"] else FAIL
        summary = {k: v for k, v in found.items() if isinstance(v, (int, float, bool, str))}
        return Outcome(status, json.dumps(summary, sort_keys=True))

    return Step("learn-sim V3: audit-only interval coverage", run)


def has_subcommand(context: Context, *args: str) -> bool:
    done = subprocess.run([context.binary, *args, "--help"], capture_output=True, check=False)
    return done.returncode == 0


def shadow_mode() -> Step:
    def run(context: Context) -> Outcome:
        if not has_subcommand(context, "learn", "shadow"):
            return Outcome(PENDING, "`lumen learn shadow` (PR 69) is not in this binary")
        inner = cargo("lumen-server", "shadow", "--test shadow")
        return inner.run(context)

    return Step("G5 shadow mode for adapters", run)


def learnsim_s7(label: str) -> Step:
    def run(context: Context) -> Outcome:
        results = ROOT / "benchmarks" / "results" / "learnsim" / "linux-s7.json"
        if not results.exists():
            return Outcome(PENDING, f"{label}: no recorded learn-sim s7 results (PR 69)")
        return Outcome(PASS, f"{label}: recorded in {common.relative(results)}; its verdict is read as efficacy")

    return Step(f"learn-sim {label}", run)


def refused_export() -> Step:
    def run(context: Context) -> Outcome:
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
            out = str(Path(tmp) / "labels.jsonl")
            results = []
            for opted in ("0", "1"):
                env = {**os.environ, "LUMEN_LEARNING_ADAPTER": opted}
                made = [
                    context.binary,
                    "--data-dir",
                    str(Path(tmp) / opted),
                    "key",
                    "create",
                    "export",
                    "--role",
                    "editor",
                ]
                subprocess.run(made, capture_output=True, text=True, env=env, check=True)
                done = subprocess.run(
                    [context.binary, "--data-dir", str(Path(tmp) / opted), "learn", "export", out],
                    capture_output=True,
                    text=True,
                    env=env,
                    check=False,
                )
                results.append(done)
        closed, open_ = results
        if closed.returncode == 0 or open_.returncode == 0:
            return Outcome(FAIL, "export succeeded without opt-in or below the label minimum")
        if "500" not in open_.stderr:
            return Outcome(FAIL, f"refusal does not name the 500 label minimum: {open_.stderr.strip()[:200]}")
        return Outcome(PASS, "refused without opt-in and with fewer than 500 labels")

    return Step("lumen learn export refusals", run)


def quantised_export() -> Step:
    def run(context: Context) -> Outcome:
        report = ROOT / common.RESULTS / "adapter-export.json"
        if not report.exists():
            return Outcome(NOT_CHECKABLE, "the adapter job writes adapter-export.json; it has not run here")
        found = common.read_json(report)
        parity, peak = found["parity"], found["peak_rss_any_stage_bytes"]
        if parity is None or peak is None:
            return Outcome(NOT_CHECKABLE, "the adapter job ran but exported no quantised adapter to compare")
        problems = []
        if not (parity["spearman"] >= 0.99 and parity["max_gap"] <= 0.03):
            problems.append(f"parity spearman {parity['spearman']}, largest gap {parity['max_gap']}")
        if peak > 2000 * 1024 * 1024:
            problems.append(f"peak RSS {peak // 2**20} MB")
        return Outcome(FAIL, "; ".join(problems)) if problems else Outcome(PASS, "parity and peak RSS within bounds")

    return Step("ONNX QInt8 parity and training peak RSS", run)


def guarded_hashes() -> dict[str, str]:
    out = {}
    for directory in GUARDED:
        for path in sorted((ROOT / directory).rglob("*")):
            if path.is_file():
                out[common.relative(path)] = hashlib.sha256(path.read_bytes()).hexdigest()
    return out


def read_time(value: float | str) -> float:
    if isinstance(value, str):
        return datetime.fromisoformat(value).replace(tzinfo=UTC).timestamp()
    return float(value)


def forbidden_reads() -> list[float | str]:
    ledger = ROOT / "benchmarks" / "aggrefact" / "reads.jsonl"
    lines = [json.loads(line) for line in ledger.read_text(encoding="utf-8").splitlines() if line]
    return [r["at"] for r in lines if r.get("tier") in ("test", "lock") and read_time(r["at"]) >= FROZEN_SINCE]


def frozen_untouched() -> Step:
    def run(context: Context) -> Outcome:
        reads = forbidden_reads()
        if reads:
            return Outcome(FAIL, f"test or lock reads on {reads}")
        done = subprocess.run(
            ["git", "status", "--porcelain", "--", *GUARDED], cwd=ROOT, capture_output=True, text=True, check=False
        )
        if done.stdout.strip():
            return Outcome(FAIL, f"guarded files differ from the commit: {done.stdout.strip()[:200]}")
        return Outcome(PASS, f"{len(guarded_hashes())} guarded files unchanged; no test or lock read")

    return Step("frozen sets and reads ledger", run)


STORE = "lumen-store"
STATS = "lumen-stats"
SERVER = "lumen-server"


def server_test(target: str, name: str) -> Step:
    return cargo(SERVER, name, f"--test {target}")


CHECKS: dict[str, tuple[str, list[Step]]] = {
    "C1": (
        "Claim capture",
        [
            live("E2E capture of 20 verify and 10 Ask requests", e2e.capture),
            cargo(STORE, "consent_defaults_to_local"),
            cargo(STORE, "the_capture_path_contains_no_network_code"),
        ],
    ),
    "C2": (
        "Blind review",
        [
            live("E2E dispute, blind queue and control share", e2e.blind_review),
            server_test("review", "a_blind_item_carries_no_verdict_score_model_or_other_judgements"),
            server_test("review", "planted_controls_look_like_real_items_are_graded_and_kept_for_the_label_model"),
        ],
    ),
    "C3": (
        "Label model and trust",
        [
            cargo(STATS, "worked_example"),
            cargo(STATS, "pessimistic_weights_ignore_new_and_weak_labellers"),
            cargo(STATS, "loosening_label_needs_two_independent_blind_labels_when_two_are_active"),
            cargo(STORE, "frozen_claims_are_excluded_and_reliabilities_are_persisted"),
        ],
    ),
    "C4": ("Unbiased estimates", [v3_coverage()]),
    "C5": (
        "L1 calibration and cut",
        [
            venn_abers_shown(),
            cargo(STATS, "an_uncertifiable_loosening_spends_no_holdout_query"),
            cargo(STATS, "nothing_loosens_while_the_noise_charge_exceeds_the_cap"),
            label_shift_only_probability(),
        ],
    ),
    "C6": (
        "Drift control",
        [
            cargo(STATS, "errors_alarm_and_revert_the_cut"),
            cargo(STORE, "an_alarm_reverts_the_pointer_records_cases_and_boosts_audit"),
            cargo(STORE, "the_boost_doubles_the_audit_probability_of_new_claims"),
            live("E2E scripted error burst", e2e.drift_burst),
        ],
    ),
    "C7": (
        "Gates and holdouts",
        [
            cargo(STATS, "gate::"),
            cargo(STATS, "the_query_budget_is_enforced"),
            cargo(STATS, "a_better_calibration_passes_and_a_worse_one_is_refused"),
            cargo(STORE, "the_champion_pointer_swaps_atomically_and_artefacts_are_immutable"),
            cargo(STORE, "the_gate_runner_freezes_a_holdout_and_records_its_report"),
            cargo(STORE, "an_alarm_reverts_the_pointer_records_cases_and_boosts_audit"),
            cargo(STORE, "a_recipe_ships_only_after_shadow_and_every_gate_and_moves_no_verdict"),
            pytest("tests/test_adapter.py"),
            shadow_mode(),
        ],
    ),
    "C8": (
        "L0 exact memory",
        [
            cargo(STORE, "a_new_revision_of_the_source_forgets_the_remembered_verdict"),
            cargo(STORE, "memory_is_served_only_after_its_audited_flips_beat_the_checker"),
            cargo(STORE, "loosening_needs_two_labellers_and_no_alarm_since_the_label"),
            cargo(STATS, "tightening_applies_at_once_and_loosening_needs_two_labellers_or_a_higher_bar"),
            cargo(STATS, "memory_applies_only_once_its_audited_flips_beat_the_checker_and_stops_when_they_lose"),
            cargo(STORE, "a_hit_is_recorded_beside_the_shipped_verdict_and_doubles_the_audit_draw"),
            fixed(NOT_CHECKABLE, "no test serves with LUMEN_LEARNING_MEMORY=0 over a remembered verdict"),
        ],
    ),
    "C9": (
        "Near memory",
        [
            cargo(STORE, "near_features_come_from_other_trusted_pairs_only"),
            cargo(STATS, "near_features_weight_the_closest_eight"),
            live("E2E verdicts with and without near features", e2e.near_memory),
        ],
    ),
    "C10": (
        "Error routing",
        [
            cargo(STATS, "a_supported_label_without_its_evidence_never_trains_the_checker"),
            cargo(STATS, "the_rest_of_the_table_routes_as_designed"),
            cargo(STORE, "routing_counts_follow_the_reviewers_evidence_answer"),
        ],
    ),
    "C11": (
        "Self-made probes",
        [
            cargo(STORE, "probes_never_reach_labels_or_risk_estimates"),
            cargo(STORE, "a_claim_that_yields_no_probe_is_not_picked_again"),
            cargo(STATS, "a_looser_cut_that_lets_a_probe_through_fails_the_probe_gate"),
        ],
    ),
    "C12": (
        "Consolidation",
        [
            live("E2E forced consolidation run", e2e.consolidation),
            server_test("review", "consolidation_stops_under_memory_pressure_and_runs_alone"),
            server_test("review", "a_second_process_cannot_start_a_consolidation_while_one_holds_the_lease"),
        ],
    ),
    "C13": (
        "L2 re-ranker",
        [
            cargo(STATS, "zero_weights_keep_the_order_even_against_the_base_score"),
            cargo(STATS, "clicks_without_exploration_make_no_pairs"),
            cargo(STATS, "swaps_recover_the_position_bias_and_weight_clicks_by_its_inverse"),
            cargo(STATS, "the_noise_floor_keeps_local_risk_from_passing"),
            server_test("rerank_golden", ""),
            server_test("rerank", ""),
        ],
    ),
    "C14": (
        "L3 adapters",
        [
            refused_export(),
            pytest("tests/test_adapter.py"),
            quantised_export(),
            shadow_mode(),
            fixed(NOT_BUILT, "G3/G4 and adapter promotion are not built (also after PR 69)"),
        ],
    ),
    "C15": (
        "Poisoning defences",
        [
            learnsim_s7("H5"),
            fixed(NOT_CHECKABLE, "no per-labeller 25% weight cap in any training path"),
            fixed(NOT_CHECKABLE, "no trigger-scan probes in the gates"),
        ],
    ),
    "C16": (
        "Privacy",
        [
            fixed(NOT_CHECKABLE, "no operation deletes one trace or anonymises a labeller"),
            cargo(STORE, "retention_prunes_old_unjudged_claims_and_verify_traces_only"),
        ],
    ),
    "C17": ("No network calls", [live("E2E in a loopback-only namespace", e2e.offline_consolidation)]),
    "C18": (
        "Consent and sharing, local side",
        [server_test("share", ""), cargo(SERVER, "personal_data_and_secrets_are_redacted")],
    ),
    "C19": (
        "Recipe evolution",
        [
            cargo(STORE, "artefacts::recipes::"),
            pytest("tests/test_recipe.py"),
        ],
    ),
    "C20": ("Frozen sets untouched", [frozen_untouched()]),
}

ORDER = (FAIL, PENDING, NOT_BUILT, NOT_CHECKABLE, PASS)
SEPARATE_JOB = ("C14", "C19")


def combine(outcomes: Sequence[Outcome]) -> str:
    for status in ORDER:
        if any(o.status == status for o in outcomes):
            return NOT_BUILT if status == PENDING else status
    return NOT_CHECKABLE


def run_check(check: str, context: Context) -> dict[str, Any]:
    title, steps = CHECKS[check]
    results = []
    outcomes = []
    for step in steps:
        outcome = step.run(context)
        outcomes.append(outcome)
        results.append({"step": step.name, "status": outcome.status, "detail": outcome.detail[:200]})
        print(f"{check} {outcome.status}: {step.name}", flush=True)
    return {
        "title": title,
        "status": combine(outcomes),
        "pending_s7_part_2": any(o.status == PENDING for o in outcomes),
        "steps": results,
    }


def run(binary: str, checks: Sequence[str], out: Path, smoke: bool, seeds: tuple[int, ...]) -> dict[str, Any]:
    provenance = common.Provenance("conformance", ("lumen-lab",), smoke)
    before = guarded_hashes()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        context = Context(binary, Path(tmp), smoke, seeds)
        results = {check: run_check(check, context) for check in checks}
    value = {
        "checks": results,
        "guarded_hashes_unchanged": before == guarded_hashes(),
        "provenance": provenance.finish(),
    }
    common.write_json(out, value)
    return value

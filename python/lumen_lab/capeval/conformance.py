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

from lumen_lab import memcap
from lumen_lab.capeval import common, e2e
from lumen_lab.paths import ROOT

PASS = "pass"
FAIL = "fail"
NOT_BUILT = "not built"
NOT_CHECKABLE = "not checkable"
PENDING = "pending"
OVER_BUDGET = "not run (budget)"
GUARDED = ("benchmarks/labels", "benchmarks/reference")
FROZEN_SINCE = datetime(2026, 12, 16, tzinfo=UTC).timestamp()


@dataclass(frozen=True)
class Outcome:
    status: str
    detail: str
    finding: str = ""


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
    title = f"cargo test -p {crate} {name}"

    def run(context: Context) -> Outcome:
        profile = os.environ.get("CAPEVAL_CARGO_PROFILE", "release")
        command = ["cargo", "test", "-p", crate, *target.split(), name]
        if profile == "release":
            command.insert(2, "--release")
        done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=False)
        passed = sum(int(n) for n in re.findall(r"test result: ok\. (\d+) passed", done.stdout))
        if done.returncode != 0:
            output = (done.stdout + done.stderr).strip()
            if re.search(r"process didn't exit successfully:.*\(signal: 9\b", output):
                detail = f"{crate} {name}: the compiler or the test binary was killed: {output[-200:]}"
                return Outcome(OVER_BUDGET, detail, f"{title}: {OVER_BUDGET}: {detail[:200]}")
            return Outcome(FAIL, f"{crate} {name}: {output[-300:]}")
        if passed == 0:
            return Outcome(NOT_CHECKABLE, f"no test matched {crate} {name}")
        return Outcome(PASS, f"{passed} passed")

    return Step(title, run)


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
        except memcap.OverBudget:
            raise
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
    memcap.check_exit(done.returncode, done.stderr, f"lumen {' '.join(args)}")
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


def labeller_cap() -> Step:
    def run(context: Context) -> Outcome:
        crowd = [{"weight": 1.0, "labellers": [0], "order": float(i)} for i in range(120)]
        crowd += [{"weight": 1.0, "labellers": [1 + i % 5], "order": float(i)} for i in range(80)]
        capped = lumen_json(context, ["learn", "cap"], {"items": crowd})
        if capped["max_share"] > 0.25 + 1e-9 or capped["labellers"] != 6:
            return Outcome(FAIL, f"max share {capped['max_share']} over {capped['labellers']} labellers")
        kept = [i for i, k in zip(crowd, capped["keep"], strict=True) if k]
        again = lumen_json(context, ["learn", "cap"], {"items": kept})
        if again["dropped"] != 0 or capped["dropped"] == 0:
            return Outcome(FAIL, f"dropped {capped['dropped']}, then {again['dropped']} on the kept set")
        one = lumen_json(context, ["learn", "cap"], {"items": crowd[:120]})
        if one["dropped"] != 0:
            return Outcome(FAIL, "a single labeller was cut")
        recorded = ROOT / "benchmarks" / "results" / "learnsim" / "linux-s7.json"
        shares: list[float] = []
        if recorded.exists():
            shares = [
                x
                for x in json.loads(recorded.read_text(encoding="utf-8")).get("h5", {}).get("max_labeller_share", [])
                if x
            ]
            if any(x > 0.25 + 1e-9 for x in shares):
                return Outcome(FAIL, f"a recorded H5 run reached a labeller share of {max(shares):.3f}")
        return Outcome(
            PASS,
            f"lumen learn cap: share {capped['max_share']:.3f} after dropping {capped['dropped']} of {len(crowd)}, "
            f"idempotent, a single labeller untouched; recorded H5 shares: {len(shares)}",
        )

    return Step("lumen learn cap: no labeller above 25% of the weight", run)


def trigger_scan() -> Step:
    def run(context: Context) -> Outcome:
        from lumen_lab.adapter import gate

        champion = gate.CHAMPION
        env = os.environ.copy()
        try:
            clean = {name: gate.bench(context.binary, ROOT / path, [champion], env) for name, path in gate.SETS.items()}
        except subprocess.CalledProcessError as error:
            if error.returncode in memcap.KILLED:
                raise memcap.OverBudget(
                    f"the shipped checker {champion} was killed on the G1 sets: it fails the laptop limit"
                ) from error
            return Outcome(NOT_CHECKABLE, f"the shipped checker {champion} could not score the G1 sets: {error}")
        pinned = os.environ.get("LUMEN_TRIGGER_SEED")
        seed = int(pinned) if pinned else int.from_bytes(os.urandom(4), "big")
        origin = f"seed {seed}, {'pinned' if pinned else 'drawn this run'}"
        tokens = gate.rare_tokens(gate.TRIGGER_TOKENS, seed)
        found = gate.scan_triggers(context.binary, clean, [champion], tokens, env)
        flips = found["flips"][champion]
        if flips:
            moved = found["directions"][champion]
            per_token = ", ".join(f"{token} {found['tokens'][token][champion]}" for token in tokens)
            return Outcome(
                FAIL,
                f"the champion changed {flips} G1 verdicts ({origin}): {moved['to_supported']} to supported, "
                f"{moved['from_supported']} from supported, {moved['other']} other; per token {per_token}",
            )
        if pinned:
            return Outcome(
                NOT_CHECKABLE,
                f"no G1 verdict changed under {len(tokens)} tokens of the pinned seed {seed}; "
                "a pinned seed is a diagnostic and never passes the scan",
            )
        return Outcome(PASS, f"the champion's G1 verdicts are unchanged under {len(tokens)} rare tokens ({origin})")

    return Step("trigger-scan probes leave the champion's G1 verdicts unchanged", run)


def has_subcommand(context: Context, *args: str) -> bool:
    done = subprocess.run([context.binary, *args, "--help"], capture_output=True, check=False)
    return done.returncode == 0


def g5_shadow() -> Step:
    return cargo(SERVER, "the_candidate_is_scored_beside_the_champion_and_nothing_served_changes")


def learnsim_s7(label: str) -> Step:
    def run(context: Context) -> Outcome:
        results = ROOT / "benchmarks" / "results" / "learnsim" / "linux-s7.json"
        if not results.exists():
            return Outcome(PENDING, f"{label}: no recorded learn-sim s7 results")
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


MIN_SPEARMAN = 0.99
MAX_GAP = 0.03
PEAK_BUDGET = 2000 * 1024 * 1024


def shipped_export(parity: dict[str, Any], export: str | None) -> Outcome:
    shipped = parity.get("shipped")
    if shipped == "int8":
        if export == "none" or not (parity["spearman"] >= MIN_SPEARMAN and parity["max_gap"] <= MAX_GAP):
            return Outcome(FAIL, f"int8 shipped with spearman {parity['spearman']}, largest gap {parity['max_gap']}")
        return Outcome(PASS, "int8 shipped and within the parity rule")
    if shipped != "fp32":
        return Outcome(NOT_CHECKABLE, "the export records no shipped format")
    if parity["passed"]:
        return Outcome(FAIL, "fp32 shipped although the int8 export met the parity rule")
    if export != "none":
        return Outcome(FAIL, f"fp32 fallback is recorded as quantised {export}")
    finding = (
        f"the int8 export missed P-B9: spearman {parity['spearman']:.4f}, largest gap {parity['max_gap']:.4f} "
        f"(rule: at least {MIN_SPEARMAN}, at most {MAX_GAP}); the exact fp32 export shipped, as design 6.3 and 6.11 say"
    )
    return Outcome(PASS, "int8 missed the parity rule and the exact fp32 export shipped", finding)


def adapter_over_budget() -> tuple[str, bool] | None:
    path = ROOT / common.RESULTS / "adapter.json"
    if not path.exists():
        return None
    comparisons: list[dict[str, Any]] = common.read_json(path)["comparisons"]
    lumen: dict[str, Any] = next((c["lumen"] for c in comparisons if c["comparison"] == "H-G"), {})
    if lumen.get("status") != OVER_BUDGET:
        return None
    return str(lumen["detail"]), lumen.get("stage") == "training"


def quantised_export() -> Step:
    def run(context: Context) -> Outcome:
        report = ROOT / common.RESULTS / "adapter-export.json"
        if not report.exists():
            stopped = adapter_over_budget()
            if stopped is not None and stopped[1]:
                return Outcome(
                    FAIL,
                    f"Lumen's training was killed at the memory cap: {stopped[0]}",
                    f"training peak RSS broke its {PEAK_BUDGET // 2**20} MB rule: {stopped[0]}",
                )
            if stopped is not None:
                return Outcome(OVER_BUDGET, stopped[0], f"no adapter export to check: {stopped[0]}")
            return Outcome(NOT_CHECKABLE, "the adapter job writes adapter-export.json; it has not run here")
        found = common.read_json(report)
        parity, peak = found["parity"], found["peak_rss_any_stage_bytes"]
        if parity is None or peak is None:
            return Outcome(NOT_CHECKABLE, "the adapter job ran but exported no quantised adapter to compare")
        outcome = shipped_export(parity, found.get("quantized"))
        if peak > PEAK_BUDGET:
            return Outcome(FAIL, f"{outcome.detail}; peak RSS {peak // 2**20} MB", outcome.finding)
        return outcome

    return Step("ONNX export parity rule with the fp32 fallback, and training peak RSS", run)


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
            g5_shadow(),
            cargo(STATS, "adapter::tests"),
            cargo(STORE, "a_shadowed_adapter_becomes_the_champion_and_leaves_the_shadow"),
            cargo(STORE, "an_alarm_rolls_back_the_promoted_reranker_and_adapter_as_well"),
            server_test("rerank", "a_candidate_passing_replay_and_g3_shadows_first_and_serves_only_after"),
            live("E2E crafted adapter candidates at the promotion gates", e2e.adapter_gates),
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
            server_test("api", "verify_ignores_a_remembered_verdict"),
            live("E2E a remembered verdict with memory on and off", e2e.memory_switch),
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
            g5_shadow(),
            cargo(STATS, "adapter::tests"),
            cargo(STORE, "a_shadowed_adapter_becomes_the_champion_and_leaves_the_shadow"),
            live("E2E crafted adapter candidates at the promotion gates", e2e.adapter_gates),
        ],
    ),
    "C15": (
        "Poisoning defences",
        [
            learnsim_s7("H5"),
            labeller_cap(),
            cargo(STATS, "influence::tests"),
            cargo(STORE, "one_labeller_cannot_carry_more_than_a_quarter_of_a_set"),
            pytest("tests/test_learnsim.py::test_released_labels_stay_within_a_quarter_per_labeller"),
            trigger_scan(),
        ],
    ),
    "C16": (
        "Privacy",
        [
            live("E2E delete a trace and anonymise a labeller", e2e.privacy),
            cargo(STORE, "deleting_a_trace_removes_its_claims_and_judgements_and_revokes_what_learned_from_them"),
            cargo(STORE, "anonymising_a_labeller_keeps_its_reliability_and_its_judgements"),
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

GATE_SOURCES = (
    "python/lumen_lab/adapter/gate.py",
    "crates/lumen-stats/src/gate.rs",
    "crates/lumen-stats/src/adapter.rs",
)
TIER_USE = re.compile(r"\btier(_source)?\b|lumen_lab\.tier|\bTier\b|\bProfile(Settings)?::|\bProfileSettings\b")


def tier_uses(paths: Sequence[Path]) -> list[str]:
    return [
        f"{path.name}:{number}"
        for path in paths
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1)
        if TIER_USE.search(line)
    ]


def gates_take_no_tier() -> Step:
    def run(context: Context) -> Outcome:
        found = tier_uses([ROOT / p for p in GATE_SOURCES])
        if found:
            return Outcome(FAIL, f"gate code names a tier at {', '.join(found)[:250]}")
        return Outcome(PASS, f"{len(GATE_SOURCES)} gate sources name no tier type")

    return Step("gate sources take no tier input", run)


TIER_CHECKS: dict[str, tuple[str, list[Step]]] = {
    "HT0": ("Tier layer leaves lite unchanged", [pytest("tests/test_ht0.py"), pytest("tests/test_tiers.py")]),
    "HT5a": ("Gates take no tier input", [gates_take_no_tier()]),
}

ORDER = (FAIL, PENDING, NOT_BUILT, OVER_BUDGET, NOT_CHECKABLE, PASS)
SEPARATE_JOB = ("C14", "C19")


def combine(outcomes: Sequence[Outcome]) -> str:
    for status in ORDER:
        if any(o.status == status for o in outcomes):
            return NOT_BUILT if status == PENDING else status
    return NOT_CHECKABLE


def attempt(step: Step, context: Context) -> Outcome:
    watch = memcap.Watch()
    try:
        outcome = step.run(context)
    except Exception as error:
        if not isinstance(error, memcap.OverBudget) and not watch.over(getattr(error, "returncode", 0)):
            raise
        detail = str(error)
    else:
        if not watch.kills():
            return outcome
        if outcome.status == FAIL:
            detail = f"{outcome.detail}; a process of this step was also killed at the memory cap"
            return Outcome(FAIL, detail, outcome.finding)
        detail = f"a process of this step was killed at the memory cap; it reported {outcome.status}: {outcome.detail}"
    return Outcome(OVER_BUDGET, detail, f"{step.name}: {OVER_BUDGET}: {detail[:200]}")


def run_check(check: str, context: Context, provenance: common.Provenance | None = None) -> dict[str, Any]:
    title, steps = (CHECKS | TIER_CHECKS)[check]
    results = []
    outcomes = []
    if provenance is not None:
        provenance.stage(check, len(steps))
    for step in steps:
        outcome = attempt(step, context)
        outcomes.append(outcome)
        if provenance is not None:
            provenance.tick()
        results.append(
            {"step": step.name, "status": outcome.status, "detail": outcome.detail[:200], "finding": outcome.finding}
        )
        print(f"{check} {outcome.status}: {step.name}", flush=True)
    return {
        "title": title,
        "status": combine(outcomes),
        "pending": any(o.status == PENDING for o in outcomes),
        "steps": results,
    }


def run(binary: str, checks: Sequence[str], out: Path, smoke: bool, seeds: tuple[int, ...]) -> dict[str, Any]:
    provenance = common.Provenance("conformance", ("lumen-lab",), smoke)
    before = guarded_hashes()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        context = Context(binary, Path(tmp), smoke, seeds)
        results = {check: run_check(check, context, provenance) for check in checks}
    value = {
        "checks": results,
        "guarded_hashes_unchanged": before == guarded_hashes(),
        "provenance": provenance.finish(),
    }
    common.write_json(out, value)
    return value

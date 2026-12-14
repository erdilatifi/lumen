import json
import math
import subprocess
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest

from lumen_lab import reference, stats
from lumen_lab.public_sets import Source, fetch
from lumen_lab.reference import CALIBRATION, FIT, LOCK, LOCK_MILESTONE, DataError, ReadRefused


def rec(
    i: int,
    source: int | None = None,
    question: str | None = None,
    passage: str | list[str] | None = None,
    spans: list[dict[str, Any]] | None = None,
) -> dict[str, Any]:
    s = i // 6 if source is None else source
    return {
        "id": str(i),
        "source_id": str(s),
        "question": question or f"What is item {s}?",
        "passages": passage if isinstance(passage, list) else [passage or f"Item {s} is a thing."],
        "answer": f"Item {s} is a thing. It is blue.",
        "model": "m",
        "quality": "good",
        "spans": spans or [],
    }


def dataset(questions: int) -> list[dict[str, Any]]:
    return [rec(i) for i in range(questions * 6)]


def raw_pair(tmp_path: Path) -> tuple[Path, Path]:
    responses = tmp_path / "response.jsonl"
    sources = tmp_path / "source_info.jsonl"
    answer = "Paris is in France. It has 3 rivers."
    rows = [
        {
            "id": "1",
            "source_id": "10",
            "model": "m",
            "temperature": 0.7,
            "split": "train",
            "quality": "good",
            "response": answer,
            "labels": [
                {
                    "start": 20,
                    "end": 36,
                    "text": answer[20:36],
                    "label_type": "Evident Baseless Info",
                    "implicit_true": False,
                    "due_to_null": False,
                    "meta": "",
                }
            ],
        },
        {
            "id": "2",
            "source_id": "11",
            "model": "m",
            "temperature": 0.7,
            "split": "train",
            "quality": "good",
            "response": "x",
            "labels": [],
        },
    ]
    infos = [
        {
            "source_id": "10",
            "task_type": "QA",
            "source": "MARCO",
            "prompt": "",
            "source_info": {
                "question": "Where is Paris?",
                "passages": "passage 1: Paris is in France.\n\npassage 2: It is big.",
            },
        },
        {"source_id": "11", "task_type": "Summary", "source": "CNN", "prompt": "", "source_info": "text"},
    ]
    responses.write_text("\n".join(json.dumps(r) for r in rows), encoding="utf-8")
    sources.write_text("\n".join(json.dumps(s) for s in infos), encoding="utf-8")
    return responses, sources


def git(repo: Path, *args: str) -> None:
    subprocess.run(
        ["git", "-C", str(repo), "-c", "user.name=t", "-c", "user.email=t@t", *args], check=True, capture_output=True
    )


def repo_with(tmp_path: Path, text: str) -> Path:
    git(tmp_path, "init", "-q")
    prereg = tmp_path / "prereg.md"
    prereg.write_text(text, encoding="utf-8", newline="\n")
    git(tmp_path, "add", "prereg.md")
    git(tmp_path, "commit", "-q", "-m", "prereg")
    return prereg


def test_load_keeps_qa_splits_passages_and_checks_spans(tmp_path: Path) -> None:
    responses, sources = raw_pair(tmp_path)
    records = reference.load(responses, sources)
    assert [r["id"] for r in records] == ["1"]
    assert records[0]["passages"] == ["Paris is in France.", "It is big."]
    assert records[0]["spans"] == [
        {"start": 20, "end": 36, "label_type": "Evident Baseless Info", "implicit_true": False}
    ]
    bad = responses.read_text(encoding="utf-8").replace('"end": 36', '"end": 35')
    responses.write_text(bad, encoding="utf-8")
    with pytest.raises(DataError, match="span"):
        reference.load(responses, sources)


def test_fetch_refuses_a_file_with_the_wrong_hash(tmp_path: Path) -> None:
    (tmp_path / "f.jsonl").write_text("tampered", encoding="utf-8")
    with pytest.raises(ValueError, match="does not match"):
        fetch(Source("http://127.0.0.1:9/never", "f.jsonl", "0" * 64, "", ""), tmp_path)


@pytest.mark.parametrize(
    ("alpha", "delta", "row"),
    [
        (0.05, 0.05, [72, 76, 81, 110, 115, 122, 142, 150, 158]),
        (0.01, 0.01, [528, 556, 587, 740, 779, 823, 924, 973, 1027]),
    ],
)
def test_needed_matches_the_roadmap_table(alpha: float, delta: float, row: list[int]) -> None:
    got = [reference.needed(alpha, delta, e, m_u) for e in (0, 1, 2) for m_u in (0.0, 0.05, 0.10)]
    assert got == row


def test_plan_counts_groups_and_needs_a_fit_floor() -> None:
    p = reference.plan(989, 5934)
    assert (p.level, p.n_floor, p.planned_groups, p.fit_min_groups) == ("certified", 72, 360, 100)
    assert reference.plan(820, 4920).level == "certified"
    with pytest.raises(DataError):
        reference.plan(819, 4914)
    first = reference.reach(360)[0]
    assert first == {"level": "high", "errors": 0, "m_u": 0.0, "needed": 528, "c_star": round(528 / 360, 3)}


def test_question_or_any_shared_passage_links_sources_into_one_group() -> None:
    records = [
        rec(0, 1, "Why is the sky blue?"),
        rec(1, 2, " why is the  SKY blue "),
        rec(2, 3, "Where is Rome?", ["Shared passage.", "Only here."]),
        rec(3, 4, "Who built Rome?", ["Elsewhere.", "shared  passage"]),
        rec(4, 5, "Other?"),
    ]
    grouped, merges = reference.components(records)
    assert sorted(len(g) for g in grouped.values()) == [1, 2, 2]
    assert merges == {"question": 1, "passage": 1, "largest_sources": 2}
    assert reference.components(list(reversed(records)))[0].keys() == grouped.keys()
    splits = reference.assign(records, 1, "s")
    where = {i: s for s, ids in splits.items() for i in ids}
    assert where["0"] == where["1"] and where["2"] == where["3"]


def test_assign_is_deterministic_disjoint_and_sized() -> None:
    records = dataset(100)
    a = reference.assign(records, 20, "salt")
    assert a == reference.assign(records, 20, "salt")
    assert a != reference.assign(records, 20, "other")
    ids = [i for s in a.values() for i in s]
    assert sorted(ids) == sorted(r["id"] for r in records)
    assert len(ids) == len(set(ids))
    assert len(a[LOCK]) == len(a[CALIBRATION]) == 120
    assert len(a[FIT]) == 360


def test_primary_takes_one_response_per_group() -> None:
    records = dataset(10)
    chosen = reference.primary(records, "salt")
    assert len(chosen) == 10
    assert chosen == reference.primary(records, "salt")
    assert {int(i) // 6 for i in chosen} == set(range(10))


def test_fingerprint_ignores_order_and_sees_any_change() -> None:
    records = dataset(3)
    base = reference.fingerprint(records)
    assert reference.fingerprint(list(reversed(records))) == base
    for field, value in [
        ("answer", "changed"),
        ("quality", "truncated"),
        ("model", "x"),
        ("spans", [{"start": 0, "end": 4, "label_type": "Subtle Conflict", "implicit_true": False}]),
    ]:
        changed = [dict(r) for r in records]
        changed[0][field] = value
        assert reference.fingerprint(changed) != base


SECRET = "fixed"
ROUND = 20_000_000
SIGNATURE = "ab" * 48
DRAWN = {
    "chain": reference.DRAND_CHAIN,
    "round": ROUND,
    "randomness": reference.digest(bytes.fromhex(SIGNATURE)),
    "signature": SIGNATURE,
}
SIGNED_ROUND = 6_665_451
SIGNED_SIGNATURE = (
    "a846a791bbbbc73e21bc655a93f11dffe0e9b2db3b5c85545cf4fcf5af2e451e0357bc689b4aa6700e11fb49bb05dcd1"
    "0299eda84fad5f5bd296aea28bd23b68a6594a9aeaf0cd95ec14f3acc42b69180d3c537e3e62d509b7d6e1f72b0335a5"
)
PREVIOUS = (
    "b950d0a0e28227837fa4c37703e95177811c196222d21c2eaf29a84db8cb73c954b0898551f20ccd04c227a57ce594d2"
    "08484ccff6770d54f14d99041488e736400143754ed7c55371cb3db00e2e3333b4ab7f32efc380c6b8a9d094d9ebe5d1"
)
SIGNED = {
    "chain": reference.DRAND_CHAIN,
    "round": SIGNED_ROUND,
    "randomness": reference.digest(bytes.fromhex(SIGNED_SIGNATURE)),
    "signature": SIGNED_SIGNATURE,
    "previous_signature": PREVIOUS,
}
UNREGISTERED = reference.Commitment(
    reference.digest(SECRET), ROUND, reference.code_hash(), "prereg.md", "f" * 64, "0" * 40, 0
)
CONFIG = "c" * 64
OTHER = "d" * 64


def commit_all(repo: Path, message: str) -> None:
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", message)


def commitments_text(salt: str = reference.digest(SECRET), n: int = ROUND, code: str | None = None) -> str:
    return f"- salt_sha256: `{salt}`\n- beacon_round: `{n}`\n- code_sha256: `{code or reference.code_hash()}`\n"


def registration(repo: Path) -> reference.Commitment:
    if not (repo / ".git").exists():
        git(repo, "init", "-q")
    path = repo / "prereg.md"
    path.write_text(commitments_text(), encoding="utf-8", newline="\n")
    commit_all(repo, "prereg")
    return reference.commitments(path, repo)


def frozen(tmp_path: Path, questions: int = 820) -> tuple[list[dict[str, Any]], Path]:
    commit = registration(tmp_path)
    root = tmp_path / "ref"
    records = dataset(questions)
    reference.freeze(records, SECRET, commit, DRAWN, root=root, name="t")
    commit_all(tmp_path, "freeze")
    return records, root


def prereg(repo: Path, name: str, **fields: str) -> Path:
    path = repo / name
    path.write_text("".join(f"- {k}: `{v}`\n" for k, v in fields.items()), encoding="utf-8", newline="\n")
    commit_all(repo, name)
    return path


def read(
    records: list[dict[str, Any]],
    root: Path,
    split: str,
    out: Path,
    milestone: str | None = None,
    plan: Path | None = None,
) -> dict[str, Any]:
    repo = root.parent
    done = reference.export(records, split, "test", out, milestone, plan, root=root, name="t", repo=repo)
    commit_all(repo, out.name)
    return done


def test_freeze_derives_the_salt_from_the_secret_and_a_later_beacon(tmp_path: Path) -> None:
    commit = registration(tmp_path)
    records = dataset(820)
    root = tmp_path / "ref"
    for wrong, drawn, message in [
        (replace(commit, secret_sha256=reference.digest("other")), DRAWN, "secret"),
        (replace(commit, beacon_round=ROUND + 1), DRAWN, "round"),
        (replace(commit, registered_at=reference.round_time(ROUND)), DRAWN, "after"),
        (replace(commit, code_sha256="0" * 64), DRAWN, "code_sha256"),
        (commit, dict(DRAWN, randomness="0" * 64), "beacon"),
        (commit, dict(DRAWN, chain="x"), "beacon"),
    ]:
        with pytest.raises(DataError, match=message):
            reference.freeze(records, SECRET, wrong, drawn, root=root, name="t")
    assert not root.exists() or not list(root.iterdir())
    reference.freeze(records, SECRET, commit, DRAWN, root=root, name="t", without_responses=["9"])
    manifest = reference.load_manifest(root, "t")
    assert manifest["salt"] == reference.digest(f"{SECRET}:{DRAWN['randomness']}")
    assert manifest["beacon"]["round_time"] == reference.round_time(ROUND)
    assert manifest["code_sha256"] == reference.code_hash()
    assert manifest["prereg"] == {
        "path": "prereg.md",
        "sha256": commit.prereg_sha256,
        "commit": commit.prereg_commit,
        "registered_at": commit.registered_at,
    }
    assert manifest["sources_without_responses"] == ["9"]
    assert manifest["label_type"] == "external human-labelled"
    assert manifest["loader"] == reference.LOADER
    assert manifest["plan"]["level"] == "certified"
    assert manifest["counts"][LOCK] == {"groups": 360, "answers": 2160}
    assert manifest["counts"][FIT]["groups"] == 100
    assert manifest["counts"][FIT]["quality"] == {"good": 600}
    assert len(manifest["primary"][FIT]) == 100
    assert manifest["primary"][FIT] == reference.primary(
        [r for r in records if r["id"] in set(manifest["splits"][FIT])], manifest["salt"]
    )
    entries = reference.reads(root, "t")
    assert [e["kind"] for e in entries] == ["freeze"]
    assert entries[0]["prev"] == reference.GENESIS
    assert entries[0]["manifest_sha256"] == manifest["manifest_sha256"]
    assert entries[0]["beacon_round"] == ROUND
    with pytest.raises(DataError, match="never rewritten"):
        reference.freeze(records, SECRET, commit, DRAWN, root=root, name="t")
    commit_all(tmp_path, "freeze")
    assert reference.audit(root, "t", repo=tmp_path) == []


def test_freeze_refuses_a_folder_where_a_held_out_split_was_read(tmp_path: Path) -> None:
    (tmp_path / "old.reads.jsonl").write_text(
        json.dumps({"kind": "read", "split": LOCK, "status": "started"}) + "\n", encoding="utf-8"
    )
    with pytest.raises(DataError, match="already read"):
        reference.freeze(dataset(820), SECRET, UNREGISTERED, DRAWN, root=tmp_path, name="t")


def test_round_time_matches_the_drand_default_chain() -> None:
    assert reference.round_time(1) == reference.DRAND_GENESIS
    assert reference.round_time(6665324) - reference.round_time(6665323) == 30


def test_commitments_anchor_to_the_first_commit_that_names_them(tmp_path: Path) -> None:
    path = repo_with(tmp_path, "draft\n")
    path.write_text(commitments_text(), encoding="utf-8", newline="\n")
    commit_all(tmp_path, "commit")
    anchor = subprocess.run(
        ["git", "-C", str(tmp_path), "rev-parse", "HEAD"], capture_output=True, text=True, check=True
    ).stdout.strip()
    path.write_text(commitments_text() + "- deviation: `none`\n", encoding="utf-8", newline="\n")
    commit_all(tmp_path, "amend")
    commit = reference.commitments(path, tmp_path)
    assert (commit.secret_sha256, commit.beacon_round, commit.code_sha256) == (
        reference.digest(SECRET),
        ROUND,
        reference.code_hash(),
    )
    assert (commit.prereg, commit.prereg_commit) == ("prereg.md", anchor)
    assert commit.prereg_sha256 == reference.text_hash(commitments_text().encode())
    assert commit.registered_at > 1_700_000_000
    with pytest.raises(DataError, match="exactly once"):
        reference.field(commitments_text() * 2, "salt_sha256")
    path.write_text(commitments_text(n=ROUND + 5), encoding="utf-8", newline="\n")
    commit_all(tmp_path, "reroll")
    with pytest.raises(DataError, match="2 values of beacon_round"):
        reference.commitments(path, tmp_path)


def test_commitments_need_every_field(tmp_path: Path) -> None:
    path = repo_with(tmp_path, f"- salt_sha256: `{reference.digest(SECRET)}`\n- beacon_round: `{ROUND}`\n")
    with pytest.raises(DataError, match="code_sha256"):
        reference.commitments(path, tmp_path)


def test_check_passes_then_names_the_changed_split(tmp_path: Path) -> None:
    records, root = frozen(tmp_path)
    assert reference.check(records, root, "t") == []
    manifest = reference.load_manifest(root, "t")
    victim = manifest["splits"][CALIBRATION][0]
    changed = [dict(r, answer="edited") if r["id"] == victim else r for r in records]
    assert reference.check(changed, root, "t") == [CALIBRATION]
    manifest["plan"]["c_plan"] = 0.5
    reference.manifest_path(root, "t").write_text(json.dumps(manifest), encoding="utf-8")
    assert reference.check(records, root, "t") == ["manifest", "assignment"]
    assert [e["kind"] for e in reference.reads(root, "t")] == ["freeze", "check", "check", "check"]


def test_only_the_three_splits_are_read(tmp_path: Path) -> None:
    records, root = frozen(tmp_path)
    with pytest.raises(DataError, match="unknown split"):
        read(records, root, "all", tmp_path / "out" / "all.jsonl")


def test_a_read_needs_the_frozen_manifest_and_log_committed(tmp_path: Path) -> None:
    records, root = frozen(tmp_path)
    reference.check(records, root, "t")
    with pytest.raises(ReadRefused, match="uncommitted"):
        read(records, root, FIT, tmp_path / "out" / "fit.jsonl")
    commit_all(tmp_path, "check")
    (root / "t.lock").write_text("", encoding="utf-8")
    with pytest.raises(ReadRefused, match="another reference command"):
        read(records, root, FIT, tmp_path / "out" / "fit.jsonl")
    (root / "t.lock").unlink()
    done = read(records, root, FIT, tmp_path / "out" / "fit.jsonl")
    assert done["answers"] == 600
    assert done["output_sha256"] == reference.digest((tmp_path / "out" / "fit.jsonl").read_bytes())
    assert done["requests_sha256"] == reference.digest((tmp_path / "out" / "fit.requests.jsonl").read_bytes())
    assert not (root / "t.lock").exists()


def test_calibration_needs_a_committed_prereg_with_a_config_and_a_grid(tmp_path: Path) -> None:
    records, root = frozen(tmp_path)
    out = tmp_path / "out" / "cal.jsonl"
    with pytest.raises(ReadRefused, match="preregistration"):
        read(records, root, CALIBRATION, out)
    loose = prereg(tmp_path, "loose.md", plan="anything")
    with pytest.raises(ReadRefused, match="config_sha256"):
        read(records, root, CALIBRATION, out, plan=loose)
    plan = prereg(tmp_path, "cal.md", config_sha256=CONFIG, grid="0.05 to 1.00 by 0.05")
    plan.write_text(plan.read_text(encoding="utf-8") + "edited\n", encoding="utf-8")
    with pytest.raises(ReadRefused, match="uncommitted"):
        read(records, root, CALIBRATION, out, plan=plan)
    git(tmp_path, "checkout", "--", "cal.md")
    assert read(records, root, CALIBRATION, out, plan=plan)["answers"] == 2160
    started = [e for e in reference.reads(root, "t") if e.get("status") == "started"][-1]
    assert (started["prereg"], started["config_sha256"]) == ("cal.md", CONFIG)
    assert started["prereg_sha256"] == reference.text_hash(plan.read_bytes())
    with pytest.raises(ReadRefused, match="once"):
        read(records, root, CALIBRATION, out, plan=plan)
    other = prereg(tmp_path, "cal2.md", config_sha256=OTHER, grid="0.5")
    with pytest.raises(ReadRefused, match="once"):
        read(records, root, CALIBRATION, tmp_path / "out" / "cal2.jsonl", plan=other)
    assert reference.audit(root, "t", repo=tmp_path) == []
    assert any("held-out split was read" in p for p in reference.audit(root, "t", repo=tmp_path, heldout=False))


def test_lock_needs_its_milestone_a_calibration_read_and_is_read_once(tmp_path: Path) -> None:
    records, root = frozen(tmp_path)
    cal = prereg(tmp_path, "cal.md", config_sha256=CONFIG, grid="0.5")
    calibrated = read(records, root, CALIBRATION, tmp_path / "out" / "cal.jsonl", plan=cal)["output_sha256"]
    bare = prereg(tmp_path, "bare.md", milestone=LOCK_MILESTONE)
    wrong = prereg(
        tmp_path, "wrong.md", config_sha256=CONFIG, threshold="0.9", calibration_read="e" * 64, milestone=LOCK_MILESTONE
    )
    plan = prereg(
        tmp_path,
        "lock.md",
        config_sha256=CONFIG,
        threshold="0.9",
        calibration_read=calibrated,
        milestone=LOCK_MILESTONE,
    )
    out = tmp_path / "out" / "lock.jsonl"
    for milestone, path, message in [
        (LOCK_MILESTONE, bare, "config_sha256"),
        (LOCK_MILESTONE, wrong, "calibration_read"),
        ("phase-5", plan, "milestone"),
    ]:
        with pytest.raises(ReadRefused, match=message):
            read(records, root, LOCK, out, milestone, path)
    assert not [e for e in reference.reads(root, "t") if e["split"] == LOCK]
    blocker = tmp_path / "blocker"
    blocker.write_text("", encoding="utf-8")
    with pytest.raises(OSError):
        read(records, root, LOCK, blocker / "lock.jsonl", LOCK_MILESTONE, plan)
    commit_all(tmp_path, "failed, not exposed")
    out.mkdir(parents=True)
    with pytest.raises(OSError):
        read(records, root, LOCK, out, LOCK_MILESTONE, plan)
    commit_all(tmp_path, "failed, exposed")
    assert not list(out.parent.glob("*.tmp"))
    with pytest.raises(ReadRefused, match="once"):
        read(records, root, LOCK, tmp_path / "out" / "lock2.jsonl", LOCK_MILESTONE, plan)
    failed = [e for e in reference.reads(root, "t") if e["split"] == LOCK and e["status"] == "failed"]
    assert [e["exposed"] for e in failed] == [False, True]
    assert reference.audit(root, "t", repo=tmp_path) == []


def test_audit_finds_a_broken_chain_a_rewritten_history_and_a_missing_base(tmp_path: Path) -> None:
    git(tmp_path, "init", "-q")
    git(tmp_path, "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "base")
    git(tmp_path, "tag", "base")
    root = tmp_path / "ref"
    records = dataset(820)
    reference.freeze(records, SECRET, registration(tmp_path), DRAWN, root=root, name="t")
    commit_all(tmp_path, "freeze")
    assert any("does not exist at base" in p for p in reference.audit(root, "t", "base", tmp_path))
    read(records, root, FIT, tmp_path / "out" / "fit.jsonl")
    assert reference.audit(root, "t", "HEAD", tmp_path) == []
    reference.append(root, "t", {"split": CALIBRATION, "kind": "read", "status": "peeked"})
    assert any("unknown read status" in p for p in reference.audit(root, "t", repo=tmp_path))
    path = reference.log_path(root, "t")
    lines = path.read_text(encoding="utf-8").splitlines()[:-1]
    second = json.loads(lines[1])
    second["purpose"] = "something else"
    lines[1] = json.dumps(second)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    problems = reference.audit(root, "t", "HEAD", tmp_path)
    assert any("hash chain" in p for p in problems)
    assert any("append-only" in p for p in problems)


def test_baseline_input_must_be_a_completed_fit_read(tmp_path: Path) -> None:
    records, root = frozen(tmp_path)
    out = tmp_path / "out" / "fit.jsonl"
    done = read(records, root, FIT, out)
    assert reference.baseline_input(out, root, "t") == done["output_sha256"]
    requests = reference.requests_path(out)
    requests.write_text(requests.read_text(encoding="utf-8") + "\n", encoding="utf-8")
    with pytest.raises(ReadRefused, match="request file"):
        reference.baseline_input(out, root, "t")
    out.write_text(out.read_text(encoding="utf-8") + "\n", encoding="utf-8")
    with pytest.raises(ReadRefused, match="completed fit read"):
        reference.baseline_input(out, root, "t")


def test_primary_read_keeps_the_preregistered_ids_of_a_logged_read(tmp_path: Path) -> None:
    records, root = frozen(tmp_path)
    out = tmp_path / "out" / "fit.jsonl"
    read(records, root, FIT, out)
    ids = set(reference.load_manifest(root, "t")["primary"][FIT])
    kept, requests = reference.primary_read(out, FIT, root, "t")
    assert {r["id"] for r in kept} == ids == {q["id"] for q in requests}
    assert len(reference.read_jsonl(out)) > len(ids)
    with pytest.raises(ReadRefused, match="completed lock read"):
        reference.primary_read(out, LOCK, root, "t")


def test_beacon_matches_needs_the_stored_round_and_a_valid_bls_signature() -> None:
    manifest = {"beacon": {k: v for k, v in SIGNED.items() if k != "previous_signature"}}
    assert reference.beacon_matches(manifest, lambda n: SIGNED) == []
    assert not reference.signed(dict(SIGNED, round=SIGNED_ROUND + 1))
    forged = dict(SIGNED, previous_signature=SIGNED_SIGNATURE)
    assert reference.beacon_matches(manifest, lambda n: forged) == [
        "the drand round signature does not verify against the default-chain public key"
    ]


def test_audit_checks_provenance_and_the_manifest_history(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(reference, "signed", lambda drawn: True)
    _, root = frozen(tmp_path)
    assert reference.audit(root, "t", repo=tmp_path, drand=lambda n: DRAWN) == []
    forged = reference.audit(root, "t", repo=tmp_path, drand=lambda n: dict(DRAWN, randomness="1" * 64))
    assert forged == ["the manifest beacon differs from the drand round"]
    path = reference.manifest_path(root, "t")
    manifest = reference.load_manifest(root, "t")
    path.write_text(json.dumps(dict(manifest, salt="0" * 64), indent=2), encoding="utf-8")
    assert any("sha256(secret:randomness)" in p for p in reference.audit(root, "t", repo=tmp_path))
    path.write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8")
    commit_all(tmp_path, "recommit")
    assert any("committed 2 times" in p for p in reference.audit(root, "t", repo=tmp_path))
    assert reference.audit(tmp_path / "none", "t", repo=tmp_path) == [
        "the access log or the manifest is missing or empty"
    ]


def test_audit_finds_a_rerolled_preregistration(tmp_path: Path) -> None:
    _, root = frozen(tmp_path)
    (tmp_path / "prereg.md").write_text(commitments_text(salt="e" * 64), encoding="utf-8", newline="\n")
    commit_all(tmp_path, "reroll")
    assert any("2 values of salt_sha256" in p for p in reference.audit(root, "t", repo=tmp_path))


def test_export_refuses_when_the_audit_fails(tmp_path: Path) -> None:
    records, root = frozen(tmp_path)
    reference.append(root, "t", {"split": FIT, "kind": "read", "status": "peeked"})
    commit_all(tmp_path, "bad entry")
    with pytest.raises(ReadRefused, match="audit fails"):
        read(records, root, FIT, tmp_path / "out" / "fit.jsonl")


def test_mismatched_rederives_the_assignment(tmp_path: Path) -> None:
    records, root = frozen(tmp_path)
    manifest = reference.load_manifest(root, "t")
    moved = manifest["splits"][LOCK].pop()
    manifest["splits"][FIT].append(moved)
    manifest["fingerprints"] = {s: reference.fingerprint(rs) for s, rs in reference.by_split(records, manifest).items()}
    manifest["manifest_sha256"] = reference.manifest_hash(manifest)
    assert reference.mismatched(records, manifest) == ["assignment"]


def test_unanswered_lists_qa_sources_without_a_response(tmp_path: Path) -> None:
    responses, sources = raw_pair(tmp_path)
    extra = {"source_id": "12", "task_type": "QA", "source": "MARCO", "prompt": "", "source_info": {}}
    sources.write_text(sources.read_text(encoding="utf-8") + "\n" + json.dumps(extra), encoding="utf-8")
    assert reference.unanswered(responses, sources) == ["12"]


def test_request_is_lumen_verify_format() -> None:
    r = reference.request(rec(0))
    assert r["format"] == "lumen-verify/0.1"
    assert r["passages"] == [{"id": "p1", "text": "Item 0 is a thing."}]
    assert set(r) == {"format", "id", "question", "answer", "passages"}


def sentence(
    index: int, start: int, end: int, text: str, verdict: str, score: Any, reasons: list[str] | None = None
) -> dict[str, Any]:
    return {
        "index": index,
        "start": start,
        "end": end,
        "text": text,
        "verdict": verdict,
        "score": score,
        "reasons": reasons or [],
    }


@pytest.mark.parametrize(
    ("verdict", "score", "reasons", "expected"),
    [
        ("supported", 0.97, [], 0.97),
        ("supported", 1.0, [], 1.0),
        ("uncertain", 0.7, ["low_margin"], 0.7),
        ("uncertain", 0.0, ["not_checkable"], None),
        ("uncertain", 0.0, ["unsupported_language"], None),
        ("partial", 0.9, ["number_mismatch"], -0.1),
        ("contradicted", 0.8, ["entity_mismatch"], -0.2),
        ("unsupported", 0.1, ["no_entailing_passage"], -0.9),
    ],
)
def test_support_ranks_gated_verdicts_below_zero(
    verdict: str, score: float, reasons: list[str], expected: float | None
) -> None:
    value = reference.support(sentence(0, 0, 1, "x", verdict, score, reasons))
    assert value == (None if expected is None else pytest.approx(expected))


def test_support_refuses_a_missing_score() -> None:
    with pytest.raises(DataError, match="not a number"):
        reference.support(sentence(0, 0, 1, "x", "supported", None))


def labelled() -> dict[str, Any]:
    answer = "Paris is in France. It has 3 rivers, maybe. Thanks!"
    return dict(
        rec(0),
        answer=answer,
        spans=[{"start": 27, "end": 50, "label_type": "Evident Baseless Info", "implicit_true": True}],
    )


def test_sentence_labels_use_content_overlap() -> None:
    r = labelled()
    report = {
        "id": "0",
        "sentences": [
            sentence(0, 0, 19, "Paris is in France.", "supported", 0.9),
            sentence(1, 20, 43, "It has 3 rivers, maybe.", "partial", 0.4, ["number_mismatch"]),
            sentence(2, 44, 51, "Thanks!", "uncertain", 0.0, ["not_checkable"]),
        ],
    }
    rows = reference.sentences(r, report)
    assert [s["unsupported"] for s in rows] == [False, True, True]
    assert [s["checkable"] for s in rows] == [True, True, False]
    punct = dict(r, spans=[{"start": 42, "end": 44, "label_type": "x", "implicit_true": False}])
    assert [s["unsupported"] for s in reference.sentences(punct, report)] == [False, False, False]
    with pytest.raises(DataError, match="does not match"):
        reference.sentences(r, {"id": "0", "sentences": [sentence(0, 0, 5, "Nope.", "supported", 0.9)]})


def test_an_answer_with_no_checkable_sentence_ranks_lowest() -> None:
    r = dict(rec(0), answer="Thanks!")
    report = {"id": "0", "sentences": [sentence(0, 0, 7, "Thanks!", "uncertain", 0.0, ["not_checkable"])]}
    item = reference.answers([r], [report])[0]
    assert item["score"] == reference.NO_CHECKABLE
    assert reference.outcome(item, 0.05) == (False, False)


def report_for(
    r: dict[str, Any], scores: list[tuple[str, float, list[str]]], backend: str = "lexical"
) -> dict[str, Any]:
    parts = r["answer"].split(". ")
    out, pos = [], 0
    for i, (text, (verdict, score, reasons)) in enumerate(zip(parts, scores, strict=True)):
        text = text if text.endswith(".") or i == len(parts) - 1 else text + "."
        out.append(sentence(i, pos, pos + len(text), text, verdict, score, reasons))
        pos += len(text) + 1
    return {"id": r["id"], "verifier": {"name": "lumen-verify", "backend": backend}, "sentences": out}


def test_risk_coverage_by_hand() -> None:
    clean = dict(rec(0), answer="A is a. B is b.")
    bad = dict(
        rec(6), answer="C is c. D is d.", spans=[{"start": 8, "end": 15, "label_type": "x", "implicit_true": False}]
    )
    reports = [
        report_for(clean, [("supported", 0.96, []), ("uncertain", 0.6, ["low_margin"])]),
        report_for(bad, [("supported", 0.99, []), ("supported", 0.93, [])]),
    ]
    items = reference.answers([clean, bad], reports)
    assert [a["score"] for a in items] == [0.6, 0.93]
    assert reference.coverage(items, 0.5) == 1.0 and reference.risk(items, 0.5) == 0.5
    assert reference.coverage(items, 0.98) == 0.5 and reference.risk(items, 0.98) == 0.0
    assert reference.coverage(items, None) == 1.0 and reference.risk(items, None) == 0.5
    assert reference.answer_auroc(items) == 0.0
    assert reference.at_risk(reference.clusters_of(items), 0.01, resamples=0)["threshold"] == 0.95
    primaries = reference.primary([clean, bad], "s")
    result = reference.baseline([clean, bad], reports, primaries, resamples=50)
    assert result["curve"][-1]["released"] == 0
    assert result["at_risk"]["0.01"]["threshold"] == 0.95
    assert result["verdict_point"]["primary"]["released"] == 2
    assert result["verdict_point"]["primary"]["errors"] == 1
    assert result["verifier"]["backend"] == "lexical"
    assert result["controls"]["by_model"]["m"]["answers"] == 2
    assert result["controls"]["shorter_answer_auroc_by_chars"]["value"] == 0.5
    assert 0 < result["answer_auroc"]["dropped_share"] < 1
    assert [p["released"] for p in result["supported_curve"]][-1] == 0
    with pytest.raises(DataError, match="verifier configurations"):
        reference.baseline(
            [clean, bad], [reports[0], dict(reports[1], verifier={"backend": "nli"})], primaries, resamples=5
        )
    with pytest.raises(DataError, match="primary"):
        reference.baseline([clean, bad], reports, primaries[:1], resamples=5)
    unnamed = [dict(rep, verifier={"name": "lumen-verify"}) for rep in reports]
    with pytest.raises(DataError, match="name their verifier"):
        reference.baseline([clean, bad], unnamed, primaries, resamples=5)


def first_safe_coverage(level: float) -> Callable[[list[Any]], float]:
    def statistic(items: list[dict[str, Any]]) -> float:
        safe = [t for t in reference.GRID if reference.risk(items, t) <= level]
        return reference.coverage(items, safe[0]) if safe else math.nan

    return statistic


def test_vectorised_at_risk_matches_the_per_resample_selection() -> None:
    items = []
    for g in range(12):
        for k in range(3):
            top = 0.05 * ((g * 3 + k) % 20 + 1)
            items.append({"group": str(g), "top": top, "top_bad": top if (g + k) % 4 == 0 else -1.0})
    clusters = reference.clusters_of(items)
    for level in (0.05, 0.3):
        got = reference.at_risk(clusters, level, resamples=200)
        want = stats.cluster_bootstrap(clusters, first_safe_coverage(level), resamples=200, seed=reference.SEED)
        assert got["coverage"]["value"] == pytest.approx(want.mean)
        assert (got["coverage"]["low"], got["coverage"]["high"]) == pytest.approx((want.low, want.high))
        assert got["coverage"]["dropped_share"] == want.dropped / 200


def test_stratified_auroc_weights_strata_by_their_pairs() -> None:
    def item(model: str, score: float, bad: bool) -> dict[str, Any]:
        return {"model": model, "score": score, "hallucinated": bad, "sentence_count": 1}

    items = [item("a", 1, False), item("a", 1, False), item("a", 0, True), item("b", 0, False), item("b", 1, True)]
    items.append(item("c", 0.5, False))
    assert reference.stratified_auroc(lambda a: a["model"])(items) == pytest.approx(2 / 3)
    assert reference.length_bin({"sentence_count": 4}) == "3-4"


def test_jsonable_turns_non_finite_numbers_into_null() -> None:
    value = {"a": [float("nan"), 1.0], "b": float("inf"), "c": (2, "x")}
    assert reference.jsonable(value) == {"a": [None, 1.0], "b": None, "c": [2, "x"]}


def test_supported_only_outcome_ignores_uncertain_support() -> None:
    item = {"verdict_shown": False, "verdict_error": False, "top": 0.9, "top_bad": 0.9}
    item |= {"top_supported": -float("inf"), "top_supported_bad": -float("inf")}
    assert reference.outcome(item, 0.5) == (True, True)
    assert reference.outcome(item, 0.5, supported_only=True) == (False, False)
    assert reference.outcome(item, None) == (False, False)


def test_read_state_refuses_an_unknown_status() -> None:
    with pytest.raises(DataError, match="unknown read status"):
        reference.read_state([{"kind": "read", "split": LOCK, "status": "peeked"}], LOCK)


def test_answers_need_one_report_per_record() -> None:
    r = rec(0)
    with pytest.raises(DataError, match="no report"):
        reference.answers([r], [])
    with pytest.raises(DataError, match="not in the split"):
        reference.answers([], [{"id": "9", "sentences": []}])
    with pytest.raises(DataError, match="no sentences"):
        reference.answers([r], [{"id": "0", "status": 400, "title": "bad request"}])

import hashlib
import json
import math
import os
import re
import subprocess
from collections import defaultdict
from collections.abc import Callable, Iterable, Iterator, Sequence
from contextlib import contextmanager, suppress
from dataclasses import asdict, dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

import httpx
import numpy as np
from eth_typing import BLSPubkey, BLSSignature
from py_ecc.bls.ciphersuites import G2Basic

from lumen_lab import stats
from lumen_lab.paths import ROOT
from lumen_lab.public_sets import DOWNLOADS, Source, fetch

NAME = "ragtruth-qa"
LABEL_TYPE = "external human-labelled"
LOADER = "ragtruth-qa/2"
REFERENCE = ROOT / "benchmarks" / "reference"
REPO = "https://github.com/ParticleMedia/RAGTruth"
COMMIT = "c103204b9ce28d6bbad859304bf30de72b8ed8fe"
RAW = f"https://raw.githubusercontent.com/ParticleMedia/RAGTruth/{COMMIT}/dataset/"
LICENSE = (
    "RAGTruth repository: MIT (Copyright (c) 2023 Particle Media). QA questions and passages: MS MARCO training set, "
    "whose terms restrict use to non-commercial research. Used for local evaluation only; no raw text is redistributed."
)
CITATION = (
    "Niu et al., RAGTruth: A Hallucination Corpus for Developing Trustworthy Retrieval-Augmented Language Models, "
    "ACL 2024, arXiv:2401.00396"
)
RESPONSES = Source(
    url=RAW + "response.jsonl",
    file="ragtruth-c103204-response.jsonl",
    sha256="e4c2e4ac24fff676d8984cc61c35d791612fadc58015335d97dd632375e18073",
    license=LICENSE,
    citation=CITATION,
)
SOURCE_INFO = Source(
    url=RAW + "source_info.jsonl",
    file="ragtruth-c103204-source_info.jsonl",
    sha256="0dffc26ea9f3c1c3d7c7e8336b56ef1646e3cec876edffcca3c9c624d12d578b",
    license=LICENSE,
    citation=CITATION,
)
SIZES = {RESPONSES.file: 21_458_735, SOURCE_INFO.file: 15_117_971}
IAA = {
    "response_agreement": 0.918,
    "span_agreement": 0.788,
    "kind": "percent agreement between two annotators; no kappa and no item count published",
    "source": "arXiv:2401.00396v2, section 3.3",
    "measured": "before the third-annotator review of disagreements; the m_u values in the reach table are assumed",
}
QA_TASK = "QA"

DRAND = "https://api.drand.sh"
DRAND_CHAIN = "8990e7a9aaed2ffed73dbd7092123d6f289930540d7651336225dc172e51b2ce"
DRAND_GENESIS = 1_595_431_050
DRAND_PERIOD = 30
DRAND_KEY = "868f005eb8e6e4ca0a47c8a77ceaa5309a47978a7c71bc5cce96366b5d7a569937c529eeda66c7293784a9402801af31"

LOCK = "lock"
CALIBRATION = "calibration"
FIT = "fit"
SPLITS = (LOCK, CALIBRATION, FIT)
STATUSES = ("started", "completed", "failed")
LOCK_MILESTONE = "phase-8-reference-run"

C_PLAN = 0.2
HIGH = ("high", 0.01, 0.01)
CERTIFIED = ("certified", 0.05, 0.05)
FIT_MIN_GROUPS = 100
ERRORS = (0, 1, 2)
M_U = (0.0, 0.05, 0.10)
GRID = tuple(round(0.05 * i, 2) for i in range(1, 21))
RISKS = (0.05, 0.01)
NOT_CHECKABLE = frozenset({"not_checkable", "unsupported_language"})
GATED = frozenset({"partial", "unsupported", "contradicted"})
NO_CHECKABLE = -2.0
PASSAGE_MARK = re.compile(r"passage \d+:")
HEX64 = re.compile(r"[0-9a-f]{64}")
COMMITTED = ("salt_sha256", "beacon_round", "code_sha256")
GENESIS = "0" * 64
RESAMPLES = 2_000
SEED = 7
CODE = Path(__file__)


class DataError(ValueError):
    pass


class ReadRefused(Exception):
    pass


@dataclass(frozen=True)
class Plan:
    level: str
    c_plan: float
    n_floor: int
    planned_groups: int
    fit_min_groups: int
    total_groups: int
    total_answers: int


@dataclass(frozen=True)
class Commitment:
    secret_sha256: str
    beacon_round: int
    code_sha256: str
    prereg: str
    prereg_sha256: str
    prereg_commit: str
    registered_at: int


def digest(text: str | bytes) -> str:
    return hashlib.sha256(text.encode() if isinstance(text, str) else text).hexdigest()


def text_hash(data: str | bytes) -> str:
    raw = data.encode() if isinstance(data, str) else data
    return digest(raw.replace(b"\r\n", b"\n"))


def code_hash() -> str:
    return text_hash(CODE.read_bytes())


def needed(alpha: float, delta: float, errors: int = 0, m_u: float = 0.0) -> int:
    target = alpha * (1 - m_u)
    n = errors + 1
    while stats.binomial_cdf(errors, n, target) > delta / 2:
        n += 1
    return n


def floor(alpha: float, delta: float) -> int:
    return needed(alpha, delta)


def plan(total_groups: int, total_answers: int, c_plan: float = C_PLAN) -> Plan:
    for level, alpha, delta in (HIGH, CERTIFIED):
        n = floor(alpha, delta)
        planned = math.ceil(n / c_plan)
        if total_groups - 2 * planned >= FIT_MIN_GROUPS:
            return Plan(level, c_plan, n, planned, FIT_MIN_GROUPS, total_groups, total_answers)
    raise DataError(f"{total_groups} questions cannot hold two held-out splits even at the certified floor")


def reach(planned_groups: int) -> list[dict[str, Any]]:
    return [
        {
            "level": level,
            "errors": e,
            "m_u": m_u,
            "needed": (n := needed(alpha, delta, e, m_u)),
            "c_star": round(n / planned_groups, 3),
        }
        for level, alpha, delta in (HIGH, CERTIFIED)
        for e in ERRORS
        for m_u in M_U
    ]


def files(root: Path = DOWNLOADS) -> tuple[Path, Path]:
    paths = fetch(RESPONSES, root), fetch(SOURCE_INFO, root)
    for path in paths:
        if path.stat().st_size != SIZES[path.name]:
            raise DataError(f"{path.name}: {path.stat().st_size} bytes, pinned {SIZES[path.name]}")
    return paths


def split_passages(text: str) -> list[str]:
    return [p.strip() for p in PASSAGE_MARK.split(text) if p.strip()]


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    with path.open(encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def jsonl(rows: Iterable[dict[str, Any]]) -> bytes:
    return "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows).encode("utf-8")


def record(response: dict[str, Any], source: dict[str, Any]) -> dict[str, Any]:
    info = source["source_info"]
    question = str(info.get("question") or "").strip()
    passages = split_passages(str(info.get("passages") or ""))
    if not question or not passages:
        raise DataError(f"source {source['source_id']}: missing question or passages")
    answer = response["response"]
    spans = []
    for label in response["labels"]:
        start, end = label["start"], label["end"]
        if not 0 <= start < end <= len(answer) or answer[start:end] != label["text"]:
            raise DataError(f"response {response['id']}: span {start}..{end} does not match its text")
        spans.append(
            {
                "start": start,
                "end": end,
                "label_type": label["label_type"],
                "implicit_true": bool(label["implicit_true"]),
            }
        )
    return {
        "id": str(response["id"]),
        "source_id": str(response["source_id"]),
        "question": question,
        "passages": passages,
        "answer": answer,
        "model": response["model"],
        "quality": response["quality"],
        "spans": sorted(spans, key=lambda s: (s["start"], s["end"], s["label_type"])),
    }


def load(responses: Path, source_info: Path) -> list[dict[str, Any]]:
    sources = {str(s["source_id"]): s for s in read_jsonl(source_info) if s["task_type"] == QA_TASK}
    out = [record(r, sources[str(r["source_id"])]) for r in read_jsonl(responses) if str(r["source_id"]) in sources]
    ids = [r["id"] for r in out]
    if len(ids) != len(set(ids)):
        raise DataError("duplicate response ids")
    return out


def unanswered(responses: Path, source_info: Path) -> list[str]:
    answered = {str(r["source_id"]) for r in read_jsonl(responses)}
    qa = (str(s["source_id"]) for s in read_jsonl(source_info) if s["task_type"] == QA_TASK)
    return sorted(s for s in qa if s not in answered)


def normalise(text: str) -> str:
    return " ".join(text.lower().split()).rstrip("?.!")


def links(r: dict[str, Any], kind: str) -> list[str]:
    if kind == "question":
        return [f"question:{normalise(r['question'])}"]
    return [f"passage:{digest(normalise(p))}" for p in r["passages"]]


def components(records: Sequence[dict[str, Any]]) -> tuple[dict[str, list[dict[str, Any]]], dict[str, int]]:
    parent: dict[str, str] = {}

    def find(x: str) -> str:
        parent.setdefault(x, x)
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    def count() -> int:
        return len({find(f"source:{r['source_id']}") for r in records})

    merges = {}
    for kind in ("question", "passage"):
        before = count()
        for r in records:
            for key in links(r, kind):
                a, b = find(f"source:{r['source_id']}"), find(key)
                if a != b:
                    parent[max(a, b)] = min(a, b)
        merges[kind] = before - count()
    members: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for r in records:
        members[find(f"source:{r['source_id']}")].append(r)
    grouped = {min(x["source_id"] for x in group): group for group in members.values()}
    merges["largest_sources"] = max((len({x["source_id"] for x in g}) for g in grouped.values()), default=0)
    return grouped, merges


def groups(records: Sequence[dict[str, Any]]) -> dict[str, list[dict[str, Any]]]:
    return components(records)[0]


def group_of(records: Sequence[dict[str, Any]]) -> dict[str, str]:
    return {r["id"]: key for key, members in groups(records).items() for r in members}


def assign(records: Sequence[dict[str, Any]], planned: int, salt: str) -> dict[str, list[str]]:
    grouped = groups(records)
    order = sorted(grouped, key=lambda key: digest(f"{salt}:{key}"))
    out: dict[str, list[str]] = {s: [] for s in SPLITS}
    taken = dict.fromkeys(SPLITS, 0)
    for key in order:
        split = next((s for s in (LOCK, CALIBRATION) if taken[s] < planned), FIT)
        taken[split] += 1
        out[split] += [r["id"] for r in grouped[key]]
    return {s: sorted(ids) for s, ids in out.items()}


def primary(records: Sequence[dict[str, Any]], salt: str) -> list[str]:
    return sorted(
        min((r["id"] for r in members), key=lambda i: digest(f"{salt}:primary:{i}"))
        for members in groups(records).values()
    )


def derive(records: Sequence[dict[str, Any]], salt: str) -> dict[str, Any]:
    grouped, merges = components(records)
    p = plan(len(grouped), len(records))
    splits = assign(records, p.planned_groups, salt)
    index = {r["id"]: r for r in records}
    return {
        "plan": asdict(p),
        "merges": merges,
        "splits": splits,
        "primary": {s: primary([index[i] for i in ids], salt) for s, ids in splits.items()},
    }


def fingerprint(records: Iterable[dict[str, Any]]) -> str:
    canonical = sorted(json.dumps(r, sort_keys=True, ensure_ascii=False) for r in records)
    return digest("\n".join(canonical))


def has_content(text: str) -> bool:
    return any(ch.isalnum() for ch in text)


def hallucinated(r: dict[str, Any]) -> bool:
    return any(has_content(r["answer"][s["start"] : s["end"]]) for s in r["spans"])


def manifest_path(root: Path = REFERENCE, name: str = NAME) -> Path:
    return root / f"{name}.json"


def log_path(root: Path = REFERENCE, name: str = NAME) -> Path:
    return root / f"{name}.reads.jsonl"


def now() -> str:
    return datetime.now(UTC).isoformat(timespec="seconds")


def manifest_hash(manifest: dict[str, Any]) -> str:
    body = {k: v for k, v in manifest.items() if k != "manifest_sha256"}
    return digest(json.dumps(body, sort_keys=True, ensure_ascii=False))


def log_lines(root: Path, name: str) -> list[str]:
    path = log_path(root, name)
    return path.read_text(encoding="utf-8").splitlines() if path.exists() else []


@contextmanager
def exclusive(root: Path, name: str) -> Iterator[None]:
    root.mkdir(parents=True, exist_ok=True)
    lock = root / f"{name}.lock"
    try:
        fd = os.open(lock, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
    except FileExistsError as e:
        raise ReadRefused(f"{lock} exists; another reference command is running or one crashed") from e
    os.close(fd)
    try:
        yield
    finally:
        lock.unlink()


def append(root: Path, name: str, entry: dict[str, Any]) -> dict[str, Any]:
    lines = log_lines(root, name)
    full = {"at": now(), **entry, "prev": digest(lines[-1]) if lines else GENESIS}
    with log_path(root, name).open("a", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(full, ensure_ascii=False) + "\n")
        f.flush()
        os.fsync(f.fileno())
    return full


def reads(root: Path = REFERENCE, name: str = NAME) -> list[dict[str, Any]]:
    return [json.loads(line) for line in log_lines(root, name)]


def by_split(records: Sequence[dict[str, Any]], manifest: dict[str, Any]) -> dict[str, list[dict[str, Any]]]:
    index = {r["id"]: r for r in records}
    missing = [i for ids in manifest["splits"].values() for i in ids if i not in index]
    if missing:
        raise DataError(f"{len(missing)} manifest ids are not in the data, first {missing[0]}")
    return {s: [index[i] for i in ids] for s, ids in manifest["splits"].items()}


def quality_counts(records: Sequence[dict[str, Any]]) -> dict[str, int]:
    counts: dict[str, int] = defaultdict(int)
    for r in records:
        counts[r["quality"]] += 1
    return dict(sorted(counts.items()))


def values(text: str, key: str) -> list[str]:
    return [str(v) for v in re.findall(rf"^[-*\s]*{re.escape(key)}:\s*`?([^`\n]+?)`?\s*$", text, re.MULTILINE)]


def field(text: str, key: str) -> str:
    found = values(text, key)
    if len(found) != 1:
        raise DataError(f"the preregistration must state {key} exactly once, found {len(found)}")
    return found[0]


def hex_field(text: str, key: str) -> str:
    value = field(text, key)
    if not HEX64.fullmatch(value):
        raise DataError(f"{key} is not a sha256: {value}")
    return value


def round_time(n: int) -> int:
    return DRAND_GENESIS + (n - 1) * DRAND_PERIOD


def beacon(n: int) -> dict[str, Any]:
    response = httpx.get(f"{DRAND}/{DRAND_CHAIN}/public/{n}", timeout=30)
    response.raise_for_status()
    body = response.json()
    return {
        "chain": DRAND_CHAIN,
        "round": body["round"],
        "randomness": body["randomness"],
        "signature": body["signature"],
        "previous_signature": body["previous_signature"],
    }


def signed(drawn: dict[str, Any]) -> bool:
    message = hashlib.sha256(bytes.fromhex(drawn["previous_signature"]) + drawn["round"].to_bytes(8, "big")).digest()
    key, signature = BLSPubkey(bytes.fromhex(DRAND_KEY)), BLSSignature(bytes.fromhex(drawn["signature"]))
    return bool(G2Basic.Verify(key, message, signature))


def beacon_salt(secret: str, drawn: dict[str, Any]) -> str:
    if drawn.get("chain") != DRAND_CHAIN or digest(bytes.fromhex(drawn["signature"])) != drawn["randomness"]:
        raise DataError("the beacon is not a drand default-chain round whose randomness is sha256(signature)")
    return digest(f"{secret}:{drawn['randomness']}")


def source_rows(sources: Sequence[Source]) -> list[dict[str, Any]]:
    return [
        {"url": s.url, "file": s.file, "bytes": SIZES.get(s.file), "sha256": s.sha256, "license": s.license}
        for s in sources
    ]


def scored_reads(root: Path) -> list[str]:
    return sorted(
        path.name
        for path in root.glob("*.reads.jsonl")
        for line in path.read_text(encoding="utf-8").splitlines()
        if (e := json.loads(line)).get("kind") == "read" and e.get("split") != FIT
    )


def split_counts(split: str, records: Sequence[dict[str, Any]]) -> dict[str, Any]:
    counts: dict[str, Any] = {"groups": len(groups(records)), "answers": len(records)}
    return counts | {"quality": quality_counts(records)} if split == FIT else counts


def freeze(
    records: Sequence[dict[str, Any]],
    secret: str,
    commit: Commitment,
    drawn: dict[str, Any],
    root: Path = REFERENCE,
    name: str = NAME,
    sources: Sequence[Source] = (RESPONSES, SOURCE_INFO),
    without_responses: Sequence[str] = (),
) -> dict[str, Any]:
    path = manifest_path(root, name)
    if path.exists():
        raise DataError(f"{path} exists; a frozen manifest is never rewritten")
    if root.exists() and scored_reads(root):
        raise DataError("a calibration or lock split was already read in this folder; no new split generation")
    if digest(secret) != commit.secret_sha256:
        raise DataError("the secret does not match the registered salt_sha256")
    if drawn.get("round") != commit.beacon_round:
        raise DataError(f"the beacon round is {drawn.get('round')}, the preregistration names {commit.beacon_round}")
    if round_time(commit.beacon_round) <= commit.registered_at:
        raise DataError("the beacon round must be published after the preregistration commit")
    if code_hash() != commit.code_sha256:
        raise DataError("the reference code differs from the code_sha256 the preregistration names")
    salt = beacon_salt(secret, drawn)
    derived = derive(records, salt)
    manifest: dict[str, Any] = {
        "name": name,
        "label_type": LABEL_TYPE,
        "loader": LOADER,
        "code_sha256": commit.code_sha256,
        "created_at": now(),
        "secret": secret,
        "salt_sha256": commit.secret_sha256,
        "prereg": {
            "path": commit.prereg,
            "sha256": commit.prereg_sha256,
            "commit": commit.prereg_commit,
            "registered_at": commit.registered_at,
        },
        "beacon": {**drawn, "round_time": round_time(commit.beacon_round)},
        "salt": salt,
        "repo": REPO,
        "commit": COMMIT,
        "citation": CITATION,
        "sources": source_rows(sources),
        "sources_without_responses": list(without_responses),
        "iaa": IAA,
        "task": QA_TASK,
        "plan": derived["plan"],
        "grouping": {"keys": ["source_id", "question", "each passage"], "merges": derived["merges"]},
        "splits": derived["splits"],
        "primary": derived["primary"],
    }
    parts = by_split(records, manifest)
    manifest["counts"] = {s: split_counts(s, rs) for s, rs in parts.items()}
    manifest["fingerprints"] = {s: fingerprint(rs) for s, rs in parts.items()}
    manifest["manifest_sha256"] = manifest_hash(manifest)
    with exclusive(root, name):
        path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
        append(
            root,
            name,
            {
                "split": "all",
                "kind": "freeze",
                "purpose": "freeze splits before any score",
                "fingerprint": fingerprint(records),
                "manifest_sha256": manifest["manifest_sha256"],
                "salt_sha256": commit.secret_sha256,
                "beacon_round": commit.beacon_round,
            },
        )
    return manifest


def load_manifest(root: Path = REFERENCE, name: str = NAME) -> dict[str, Any]:
    return dict(json.loads(manifest_path(root, name).read_text(encoding="utf-8")))


def mismatched(records: Sequence[dict[str, Any]], manifest: dict[str, Any]) -> list[str]:
    bad = [] if manifest_hash(manifest) == manifest.get("manifest_sha256") else ["manifest"]
    derived = derive(records, manifest["salt"])
    frozen = {k: manifest[k] for k in ("plan", "splits", "primary")} | {"merges": manifest["grouping"]["merges"]}
    if derived != frozen:
        bad.append("assignment")
    parts = by_split(records, manifest)
    return bad + [s for s in SPLITS if fingerprint(parts[s]) != manifest["fingerprints"][s]]


def check(records: Sequence[dict[str, Any]], root: Path = REFERENCE, name: str = NAME) -> list[str]:
    bad = mismatched(records, load_manifest(root, name))
    result = "ok" if not bad else f"mismatch: {', '.join(bad)}"
    with exclusive(root, name):
        append(root, name, {"split": "all", "kind": "check", "purpose": "frozen-hash check", "result": result})
    return bad


def git(repo: Path, *args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(repo), *args], capture_output=True, text=True, encoding="utf-8", check=True
    ).stdout


def relative(path: Path, repo: Path) -> str:
    return path.resolve().relative_to(repo.resolve()).as_posix()


def committed(path: Path, repo: Path) -> str:
    try:
        rel = relative(path, repo)
        git(repo, "ls-files", "--error-unmatch", rel)
        dirty = git(repo, "status", "--porcelain", "--", rel)
    except (ValueError, subprocess.CalledProcessError) as e:
        raise ReadRefused(f"{path} is not a committed file of {repo}") from e
    if dirty.strip():
        raise ReadRefused(f"{path} has uncommitted changes")
    return rel


def registered(prereg: Path, repo: Path) -> dict[str, Any]:
    rel = committed(prereg, repo)
    head = git(repo, "rev-parse", "HEAD").strip()
    return {"prereg": rel, "prereg_sha256": text_hash(prereg.read_bytes()), "commit": head}


def history(rel: str, repo: Path) -> list[dict[str, Any]]:
    out = []
    for line in git(repo, "log", "--reverse", "--format=%H %ct", "--", rel).splitlines():
        commit, at = line.split()
        try:
            text = git(repo, "show", f"{commit}:{rel}")
        except subprocess.CalledProcessError:
            continue
        found = {k: v[0] for k in COMMITTED if len(v := values(text, k)) == 1}
        out.append({"commit": commit, "at": int(at), "sha256": text_hash(text), "fields": found})
    return out


def rerolls(versions: Sequence[dict[str, Any]]) -> list[str]:
    return [
        f"the preregistration history names {n} values of {key}"
        for key in COMMITTED
        if (n := len({v["fields"][key] for v in versions if key in v["fields"]})) > 1
    ]


def anchor(versions: Sequence[dict[str, Any]]) -> dict[str, Any] | None:
    return next((v for v in versions if set(COMMITTED) <= v["fields"].keys()), None)


def commitments(prereg: Path, repo: Path) -> Commitment:
    rel = committed(prereg, repo)
    text = prereg.read_text(encoding="utf-8")
    salt, code = hex_field(text, "salt_sha256"), hex_field(text, "code_sha256")
    try:
        n = int(field(text, "beacon_round"))
    except ValueError as e:
        raise DataError("beacon_round is not a whole number") from e
    versions = history(rel, repo)
    problems = rerolls(versions)
    if problems:
        raise DataError(problems[0])
    first = anchor(versions)
    if first is None:
        raise DataError("no committed version of the preregistration names salt_sha256, beacon_round and code_sha256")
    return Commitment(salt, n, code, rel, first["sha256"], first["commit"], first["at"])


def provenance(manifest: dict[str, Any], repo: Path) -> list[str]:
    problems = []
    drawn, reg = manifest["beacon"], manifest["prereg"]
    if digest(manifest["secret"]) != manifest["salt_sha256"]:
        problems.append("the published secret does not match salt_sha256")
    try:
        if beacon_salt(manifest["secret"], drawn) != manifest["salt"]:
            problems.append("the salt is not sha256(secret:randomness)")
    except (DataError, ValueError) as e:
        problems.append(str(e))
    if drawn["round_time"] != round_time(drawn["round"]) or drawn["round_time"] <= reg["registered_at"]:
        problems.append("the beacon round is not published after the preregistration commit")
    try:
        versions = history(reg["path"], repo)
    except subprocess.CalledProcessError:
        return [*problems, f"the preregistration {reg['path']} has no git history"]
    problems += rerolls(versions)
    first = anchor(versions)
    stated = {
        "salt_sha256": manifest["salt_sha256"],
        "beacon_round": str(drawn["round"]),
        "code_sha256": manifest["code_sha256"],
    }
    expected = {"commit": reg["commit"], "at": reg["registered_at"], "sha256": reg["sha256"], "fields": stated}
    if first != expected:
        problems.append("the manifest does not match the first preregistration commit that names its commitments")
    return problems


def read_state(entries: Sequence[dict[str, Any]], split: str) -> str:
    state = "free"
    for e in entries:
        if e["kind"] != "read" or e["split"] != split:
            continue
        status = e["status"]
        if status not in STATUSES:
            raise DataError(f"unknown read status {status!r}")
        if status == "failed":
            state = "done" if e.get("exposed", True) else "free"
        else:
            state = "busy" if status == "started" else "done"
    return state


def lock_state(entries: Sequence[dict[str, Any]]) -> str:
    return read_state(entries, LOCK)


def calibration_outputs(entries: Sequence[dict[str, Any]]) -> dict[str, str | None]:
    active = None
    out = {}
    for e in entries:
        if e["kind"] != "read" or e["split"] != CALIBRATION:
            continue
        if e["status"] == "started":
            active = e.get("config_sha256")
        elif e["status"] == "completed":
            out[e["output_sha256"]] = active
    return out


def guard(split: str, milestone: str | None, prereg: Path | None, root: Path, name: str, repo: Path) -> dict[str, Any]:
    if split not in SPLITS:
        raise DataError(f"unknown split {split}; one of {', '.join(SPLITS)}")
    for path in (manifest_path(root, name), log_path(root, name)):
        committed(path, repo)
    if split == FIT:
        return {"prereg": None, "prereg_sha256": None, "commit": git(repo, "rev-parse", "HEAD").strip()}
    if prereg is None:
        raise ReadRefused(f"the {split} split is read only under a committed preregistration")
    info = registered(prereg, repo)
    text = prereg.read_text(encoding="utf-8")
    try:
        config = hex_field(text, "config_sha256")
        if split == CALIBRATION:
            field(text, "grid")
        else:
            field(text, "threshold")
            calibration = hex_field(text, "calibration_read")
            stated = field(text, "milestone")
    except DataError as e:
        raise ReadRefused(str(e)) from e
    entries = reads(root, name)
    if read_state(entries, split) != "free":
        raise ReadRefused(f"the {split} split was already read once")
    if split == CALIBRATION:
        return {**info, "config_sha256": config}
    if milestone != LOCK_MILESTONE or stated != LOCK_MILESTONE:
        raise ReadRefused(f"the lock split is read only at milestone {LOCK_MILESTONE}, stated in the prereg")
    if calibration_outputs(entries).get(calibration, "") != config:
        raise ReadRefused("calibration_read is not a completed calibration read under the same config_sha256")
    return {**info, "config_sha256": config, "calibration_read": calibration}


def export(
    records: Sequence[dict[str, Any]],
    split: str,
    purpose: str,
    out: Path,
    milestone: str | None = None,
    prereg: Path | None = None,
    root: Path = REFERENCE,
    name: str = NAME,
    repo: Path = ROOT,
) -> dict[str, Any]:
    with exclusive(root, name):
        info = guard(split, milestone, prereg, root, name, repo)
        problems = audit(root, name, repo=repo)
        if problems:
            raise ReadRefused(f"the audit fails: {problems[0]}")
        manifest = load_manifest(root, name)
        bad = mismatched(records, manifest)
        if {"manifest", "assignment", split} & set(bad):
            raise DataError(f"split {split}, its assignment or its manifest does not match the frozen manifest")
        part = by_split(records, manifest)[split]
        requests = requests_path(out)
        base = {"split": split, "kind": "read"}
        append(
            root,
            name,
            {
                **base,
                "status": "started",
                "purpose": purpose,
                "milestone": milestone,
                **info,
                "fingerprint": fingerprint(part),
            },
        )
        written = 0
        temps = [out.with_name(out.name + ".tmp"), requests.with_name(requests.name + ".tmp")]
        try:
            out.parent.mkdir(parents=True, exist_ok=True)
            bodies = [jsonl(part), jsonl(map(request, part))]
            for temp, body in zip(temps, bodies, strict=True):
                with temp.open("wb") as f:
                    f.write(body)
                    written += len(body)
            for temp, final in zip(temps, (out, requests), strict=True):
                temp.replace(final)
        except BaseException:
            for temp in temps:
                with suppress(OSError):
                    temp.unlink()
            append(root, name, {**base, "status": "failed", "exposed": written > 0, "bytes_written": written})
            raise
        return append(
            root,
            name,
            {
                **base,
                "status": "completed",
                "answers": len(part),
                "output_sha256": digest(bodies[0]),
                "requests_sha256": digest(bodies[1]),
            },
        )


def requests_path(out: Path) -> Path:
    return out.with_suffix(".requests.jsonl")


def baseline_input(path: Path, root: Path = REFERENCE, name: str = NAME, split: str = FIT) -> str:
    sha = digest(path.read_bytes())
    done = [
        e
        for e in reads(root, name)
        if e["kind"] == "read" and e["split"] == split and e.get("status") == "completed" and e["output_sha256"] == sha
    ]
    if not done:
        raise ReadRefused(f"{path} is not the output of a completed {split} read in the access log")
    requests = requests_path(path)
    if not requests.exists() or digest(requests.read_bytes()) != done[-1]["requests_sha256"]:
        raise ReadRefused(f"{requests} is not the request file logged with that read")
    return sha


def primary_read(
    path: Path, split: str, root: Path = REFERENCE, name: str = NAME
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    baseline_input(path, root, name, split)
    ids = set(load_manifest(root, name)["primary"][split])
    records = [r for r in read_jsonl(path) if r["id"] in ids]
    requests = [q for q in read_jsonl(requests_path(path)) if q["id"] in ids]
    if len(records) != len(ids) or len(requests) != len(ids):
        raise ReadRefused(f"{len(ids)} primary ids, {len(records)} records, {len(requests)} requests")
    return records, requests


def chain(lines: Sequence[str]) -> list[str]:
    problems = []
    prev = GENESIS
    for i, line in enumerate(lines, 1):
        if json.loads(line).get("prev") != prev:
            problems.append(f"line {i}: the hash chain is broken")
        prev = digest(line)
    return problems


def started_rules(i: int, e: dict[str, Any], state: str, calibrated: dict[str, str | None]) -> list[str]:
    split = e["split"]
    problems = []
    if not e.get("prereg") or not e.get("config_sha256"):
        problems.append(f"line {i}: a {split} read without a preregistration and config_sha256")
    if state != "free":
        problems.append(f"line {i}: a second {split} read")
    if split == LOCK:
        if e.get("milestone") != LOCK_MILESTONE:
            problems.append(f"line {i}: a lock read outside its milestone")
        if calibrated.get(e.get("calibration_read") or "", "") != e.get("config_sha256"):
            problems.append(f"line {i}: a lock read without a completed calibration read under its config")
    return problems


def read_rules(entries: Sequence[dict[str, Any]]) -> list[str]:
    problems = []
    states = dict.fromkeys(SPLITS, "free")
    configs: dict[str, str | None] = {}
    calibrated: dict[str, str | None] = {}
    for i, e in enumerate(entries, 1):
        if e["kind"] != "read":
            continue
        split, status = e["split"], e.get("status")
        if split not in SPLITS or status not in STATUSES:
            problems.append(f"line {i}: unknown read status {status!r} or split {split!r}")
            continue
        if status == "started":
            configs[split] = e.get("config_sha256")
            if split != FIT:
                problems += started_rules(i, e, states[split], calibrated)
        if status == "completed" and split == CALIBRATION:
            calibrated[e["output_sha256"]] = configs.get(CALIBRATION)
        states[split] = read_state([e], split)
    return problems


def prereg_reads(entries: Sequence[dict[str, Any]], repo: Path) -> list[str]:
    problems = []
    for i, e in enumerate(entries, 1):
        if e["kind"] != "read" or e["split"] == FIT or e.get("status") != "started" or not e.get("prereg"):
            continue
        try:
            same = text_hash(git(repo, "show", f"{e['commit']}:{e['prereg']}")) == e.get("prereg_sha256")
        except subprocess.CalledProcessError:
            same = False
        if not same:
            problems.append(f"line {i}: prereg_sha256 is not the preregistration at commit {e['commit'][:12]}")
    return problems


def beacon_matches(manifest: dict[str, Any], drand: Callable[[int], dict[str, Any]]) -> list[str]:
    stored = manifest["beacon"]
    fetched = drand(stored["round"])
    keys = ("chain", "round", "randomness", "signature")
    same = all(fetched[k] == stored[k] for k in keys)
    problems = [] if same else ["the manifest beacon differs from the drand round"]
    if not signed(fetched):
        problems.append("the drand round signature does not verify against the default-chain public key")
    return problems


def audit(
    root: Path = REFERENCE,
    name: str = NAME,
    against: str | None = None,
    repo: Path = ROOT,
    heldout: bool = True,
    drand: Callable[[int], dict[str, Any]] | None = None,
) -> list[str]:
    lines = log_lines(root, name)
    if not lines or not manifest_path(root, name).exists():
        return ["the access log or the manifest is missing or empty"]
    problems = chain(lines)
    entries = [json.loads(line) for line in lines]
    freezes = [e for e in entries if e["kind"] == "freeze"]
    if len(freezes) != 1 or entries[0]["kind"] != "freeze":
        problems.append("the log must start with its only freeze entry")
    manifest = load_manifest(root, name)
    if manifest_hash(manifest) != manifest.get("manifest_sha256"):
        problems.append("the manifest does not match its own manifest_sha256")
    if freezes and freezes[0].get("manifest_sha256") != manifest.get("manifest_sha256"):
        problems.append("the manifest is not the one the freeze entry recorded")
    problems += provenance(manifest, repo)
    try:
        commits = git(repo, "log", "--format=%H", "--", relative(manifest_path(root, name), repo)).split()
    except (ValueError, subprocess.CalledProcessError):
        commits = []
    if len(commits) > 1:
        problems.append(f"the manifest was committed {len(commits)} times; it is committed once")
    problems += read_rules(entries)
    problems += prereg_reads(entries, repo)
    if not heldout:
        held = [i for i, e in enumerate(entries, 1) if e["kind"] == "read" and e["split"] != FIT]
        problems += [f"line {i}: a held-out split was read" for i in held]
    if drand:
        problems += beacon_matches(manifest, drand)
    if against:
        try:
            old = git(repo, "show", f"{against}:{relative(log_path(root, name), repo)}")
        except (ValueError, subprocess.CalledProcessError):
            return [*problems, f"the log does not exist at {against}"]
        current = "".join(line + "\n" for line in lines)
        if not current.startswith(old):
            problems.append(f"the log is not an append-only extension of {against}")
    return problems


def request(r: dict[str, Any]) -> dict[str, Any]:
    return {
        "format": "lumen-verify/0.1",
        "id": r["id"],
        "question": r["question"],
        "answer": r["answer"],
        "passages": [{"id": f"p{i}", "text": t} for i, t in enumerate(r["passages"], 1)],
    }


def support(sentence: dict[str, Any]) -> float | None:
    if NOT_CHECKABLE & set(sentence.get("reasons") or []):
        return None
    score = sentence.get("score")
    if isinstance(score, bool) or not isinstance(score, int | float):
        raise DataError(f"sentence {sentence.get('index')}: score is not a number")
    return float(score) - (1.0 if sentence["verdict"] in GATED else 0.0)


def sentences(r: dict[str, Any], report: dict[str, Any]) -> list[dict[str, Any]]:
    answer = r["answer"]
    if "sentences" not in report:
        raise DataError(f"report {r['id']}: no sentences ({report.get('title') or report.get('status')})")
    out = []
    for s in report["sentences"]:
        start, end = s["start"], s["end"]
        if not 0 <= start <= end <= len(answer) or answer[start:end] != s["text"]:
            raise DataError(f"report {r['id']}: sentence {s['index']} does not match the answer")
        value = support(s)
        out.append(
            {
                "support": value,
                "checkable": value is not None,
                "supported_verdict": s["verdict"] == "supported",
                "unsupported": any(
                    has_content(answer[max(start, sp["start"]) : min(end, sp["end"])]) for sp in r["spans"]
                ),
            }
        )
    return out


def top(rows: Iterable[dict[str, Any]]) -> float:
    return max((s["support"] for s in rows), default=-math.inf)


def answers(records: Sequence[dict[str, Any]], reports: Sequence[dict[str, Any]]) -> list[dict[str, Any]]:
    index = {str(rep.get("id")): rep for rep in reports}
    ids = {r["id"] for r in records}
    extra = sorted(set(index) - ids)
    if extra:
        raise DataError(f"{len(extra)} reports are not in the split, first {extra[0]}")
    missing = [r["id"] for r in records if r["id"] not in index]
    if missing:
        raise DataError(f"{len(missing)} split records have no report, first {missing[0]}")
    group = group_of(records)
    out = []
    for r in records:
        rows = sentences(r, index[r["id"]])
        checked = [s for s in rows if s["checkable"]]
        shown = [s for s in checked if s["supported_verdict"]]
        out.append(
            {
                "id": r["id"],
                "group": group[r["id"]],
                "model": r["model"],
                "chars": len(r["answer"]),
                "sentence_count": len(rows),
                "hallucinated": hallucinated(r),
                "score": min(s["support"] for s in checked) if checked else NO_CHECKABLE,
                "top": top(checked),
                "top_bad": top(s for s in checked if s["unsupported"]),
                "top_supported": top(shown),
                "top_supported_bad": top(s for s in shown if s["unsupported"]),
                "verdict_shown": bool(shown),
                "verdict_error": any(s["unsupported"] for s in shown),
                "label_unchecked_only": hallucinated(r) and not any(s["unsupported"] for s in checked),
                "sentences": rows,
            }
        )
    return out


def outcome(answer: dict[str, Any], threshold: float | None, supported_only: bool = False) -> tuple[bool, bool]:
    if threshold is None:
        return answer["verdict_shown"], answer["verdict_error"]
    if supported_only:
        return answer["top_supported"] >= threshold, answer["top_supported_bad"] >= threshold
    return answer["top"] >= threshold, answer["top_bad"] >= threshold


def coverage(items: list[dict[str, Any]], threshold: float | None) -> float:
    return sum(outcome(a, threshold)[0] for a in items) / len(items) if items else math.nan


def risk(items: list[dict[str, Any]], threshold: float | None) -> float:
    released = [error for shown, error in (outcome(a, threshold) for a in items) if shown]
    return sum(released) / len(released) if released else math.nan


def clean_labels(items: list[dict[str, Any]]) -> list[bool]:
    return [not a["hallucinated"] for a in items]


def answer_auroc(items: list[dict[str, Any]]) -> float:
    return stats.auroc([a["score"] for a in items], clean_labels(items))


def length_auroc(key: str) -> Callable[[list[Any]], float]:
    def statistic(items: list[dict[str, Any]]) -> float:
        return stats.auroc([-float(a[key]) for a in items], clean_labels(items))

    return statistic


def length_bin(answer: dict[str, Any]) -> str:
    n = answer["sentence_count"]
    return "0-2" if n <= 2 else "3-4" if n <= 4 else "5+"


def stratified_auroc(stratum: Callable[[dict[str, Any]], str]) -> Callable[[list[Any]], float]:
    def statistic(items: list[dict[str, Any]]) -> float:
        parts: dict[str, list[dict[str, Any]]] = defaultdict(list)
        for a in items:
            parts[stratum(a)].append(a)
        weighted = []
        for part in parts.values():
            clean = sum(clean_labels(part))
            pairs = clean * (len(part) - clean)
            if pairs:
                weighted.append((pairs, answer_auroc(part)))
        total = sum(w for w, _ in weighted)
        return sum(w * v for w, v in weighted) / total if total else math.nan

    return statistic


def sentence_auroc(items: list[dict[str, Any]]) -> float:
    rows = [s for a in items for s in a["sentences"] if s["checkable"]]
    return stats.auroc([s["support"] for s in rows], [not s["unsupported"] for s in rows])


def share(items: list[dict[str, Any]], key: str) -> float:
    return sum(bool(a[key]) for a in items) / len(items) if items else math.nan


def sentence_share(items: list[dict[str, Any]]) -> float:
    rows = [s for a in items for s in a["sentences"]]
    return sum(s["unsupported"] for s in rows) / len(rows) if rows else math.nan


def estimate(
    clusters: list[list[dict[str, Any]]], statistic: Callable[[list[Any]], float], resamples: int
) -> dict[str, Any]:
    e = stats.cluster_bootstrap(clusters, statistic, resamples=resamples, seed=SEED)
    return {
        "value": None if math.isnan(e.mean) else e.mean,
        "low": e.low,
        "high": e.high,
        "clusters": e.n,
        "dropped_share": e.dropped / resamples if resamples else 0.0,
    }


def curve_point(items: list[dict[str, Any]], threshold: float | None, supported_only: bool = False) -> dict[str, Any]:
    results = [outcome(a, threshold, supported_only) for a in items]
    released = sum(shown for shown, _ in results)
    errors = sum(error for shown, error in results if shown)
    return {
        "threshold": "verdict" if threshold is None else threshold,
        "released": released,
        "errors": errors,
        "coverage": released / len(items) if items else None,
        "risk": errors / released if released else None,
    }


def risk_counts(clusters: list[list[dict[str, Any]]]) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    shown = np.array([[sum(a["top"] >= t for a in c) for t in GRID] for c in clusters], dtype=float)
    bad = np.array([[sum(a["top_bad"] >= t for a in c) for t in GRID] for c in clusters], dtype=float)
    return (
        shown.reshape(len(clusters), len(GRID)),
        bad.reshape(len(clusters), len(GRID)),
        np.array([len(c) for c in clusters], dtype=float),
    )


def risk_pick(
    weights: np.ndarray, counts: tuple[np.ndarray, np.ndarray, np.ndarray], level: float
) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    shown, bad, sizes = counts
    released, errors, total = weights @ shown, weights @ bad, weights @ sizes
    with np.errstate(divide="ignore", invalid="ignore"):
        rate = np.where(released > 0, errors / released, np.nan)
    ok = (released > 0) & (rate <= level)
    first = ok.argmax(axis=-1)
    found = ok.any(axis=-1)
    chosen = first[..., None]
    with np.errstate(divide="ignore", invalid="ignore"):
        cover = np.take_along_axis(released, chosen, -1)[..., 0] / total
    return (
        found,
        first,
        np.where(found, cover, np.nan),
        np.where(found, np.take_along_axis(rate, chosen, -1)[..., 0], np.nan),
    )


def interval(point: float, draws: np.ndarray, n: int, resamples: int) -> dict[str, Any]:
    kept = draws[~np.isnan(draws)]
    low, high = np.percentile(kept, [2.5, 97.5]) if kept.size else (math.nan, math.nan)
    return {
        "value": None if math.isnan(point) else float(point),
        "low": float(low),
        "high": float(high),
        "clusters": n,
        "dropped_share": (resamples - kept.size) / resamples if resamples else 0.0,
    }


def at_risk(clusters: list[list[dict[str, Any]]], level: float, resamples: int = RESAMPLES) -> dict[str, Any]:
    counts = risk_counts(clusters)
    found, first, cover, rate = risk_pick(np.ones(len(clusters)), counts, level)
    rng = np.random.default_rng(SEED)
    picks = rng.integers(0, len(clusters), size=(resamples, len(clusters))) if clusters else np.zeros((0, 0), int)
    weights = np.array([np.bincount(p, minlength=len(clusters)) for p in picks], dtype=float)
    _, _, covers, rates = risk_pick(weights.reshape(len(picks), len(clusters)), counts, level)
    return {
        "threshold": GRID[int(first)] if found else None,
        "coverage": interval(float(cover), covers, len(clusters), resamples),
        "risk": interval(float(rate), rates, len(clusters), resamples),
    }


def jsonable(value: Any) -> Any:
    if isinstance(value, float) and not math.isfinite(value):
        return None
    if isinstance(value, dict):
        return {k: jsonable(v) for k, v in value.items()}
    if isinstance(value, list | tuple):
        return [jsonable(v) for v in value]
    return value


def gated(items: list[dict[str, Any]], clean: bool) -> dict[str, Any]:
    part = [a for a in items if a["hallucinated"] != clean]
    return {
        "answers": len(part),
        "below_zero": sum(a["score"] < 0 for a in part),
        "no_checkable": sum(a["score"] == NO_CHECKABLE for a in part),
    }


def verifier(reports: Sequence[dict[str, Any]]) -> dict[str, Any]:
    keys = ("name", "version", "backend", "backend_sha256", "uncertain_margin")
    seen = {tuple((rep.get("verifier") or {}).get(k) for k in keys) for rep in reports}
    if len(seen) != 1:
        raise DataError(f"the reports come from {len(seen)} verifier configurations")
    found = dict(zip(keys, seen.pop(), strict=True))
    if not found["name"] or not found["backend"]:
        raise DataError("the reports do not name their verifier and backend")
    return found


def by_model(items: list[dict[str, Any]], resamples: int) -> dict[str, Any]:
    out = {}
    for model in sorted({a["model"] for a in items}):
        part = [a for a in items if a["model"] == model]
        out[model] = {
            "answers": len(part),
            "hallucinated": sum(a["hallucinated"] for a in part),
            "answer_auroc": estimate(clusters_of(part), answer_auroc, resamples),
        }
    return out


def clusters_of(items: list[dict[str, Any]]) -> list[list[dict[str, Any]]]:
    clustered: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for a in items:
        clustered[a["group"]].append(a)
    return list(clustered.values())


def baseline(
    records: Sequence[dict[str, Any]],
    reports: Sequence[dict[str, Any]],
    primaries: Iterable[str],
    resamples: int = RESAMPLES,
) -> dict[str, Any]:
    items = answers(records, reports)
    clusters = clusters_of(items)
    firsts = set(primaries)
    primary_items = [a for a in items if a["id"] in firsts]
    if not len(primary_items) == len({a["group"] for a in primary_items}) == len(clusters):
        raise DataError(f"{len(primary_items)} primary responses for {len(clusters)} groups; one per group")
    primary_point = curve_point(primary_items, None)
    released, errors = primary_point["released"], primary_point["errors"]
    unchecked = [s for a in items for s in a["sentences"] if not s["checkable"]]
    return {
        "label_type": LABEL_TYPE,
        "verifier": verifier(reports),
        "answers": len(items),
        "groups": len(clusters),
        "sentences": sum(len(a["sentences"]) for a in items),
        "checkable_sentences": sum(s["checkable"] for a in items for s in a["sentences"]),
        "unchecked_sentences": {"count": len(unchecked), "unsupported": sum(s["unsupported"] for s in unchecked)},
        "label_unchecked_only": sum(a["label_unchecked_only"] for a in items),
        "hallucinated_share": estimate(clusters, lambda xs: share(xs, "hallucinated"), resamples),
        "unsupported_sentence_share": estimate(clusters, sentence_share, resamples),
        "answer_auroc": estimate(clusters, answer_auroc, resamples),
        "sentence_auroc": estimate(clusters, sentence_auroc, resamples),
        "controls": {
            "shorter_answer_auroc_by_sentences": estimate(clusters, length_auroc("sentence_count"), resamples),
            "shorter_answer_auroc_by_chars": estimate(clusters, length_auroc("chars"), resamples),
            "answer_auroc_within_length_bins": estimate(clusters, stratified_auroc(length_bin), resamples),
            "answer_auroc_within_model": estimate(clusters, stratified_auroc(lambda a: a["model"]), resamples),
            "by_model": by_model(items, resamples),
        },
        "score_mass": {"clean": gated(items, True), "hallucinated": gated(items, False)},
        "verdict_point": {
            **curve_point(items, None),
            "coverage_ci": estimate(clusters, lambda xs: coverage(xs, None), resamples),
            "risk_ci": estimate(clusters, lambda xs: risk(xs, None), resamples),
            "primary": {
                **primary_point,
                "risk_upper_95_one_sided": stats.clopper_pearson_upper(errors, released, 0.05) if released else None,
            },
        },
        "curve": [curve_point(items, t) for t in GRID],
        "supported_curve": [curve_point(items, t, supported_only=True) for t in GRID],
        "at_risk": {str(level): at_risk(clusters, level, resamples) for level in RISKS},
    }

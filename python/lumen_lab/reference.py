import hashlib
import json
import math
import re
import subprocess
from collections import defaultdict
from collections.abc import Callable, Iterable, Sequence
from dataclasses import asdict, dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from lumen_lab import stats
from lumen_lab.paths import ROOT
from lumen_lab.public_sets import DOWNLOADS, Source, fetch

NAME = "ragtruth-qa"
LABEL_TYPE = "external human-labelled"
LOADER = "ragtruth-qa/1"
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
}
QA_TASK = "QA"

LOCK = "lock"
CALIBRATION = "calibration"
FIT = "fit"
SPLITS = (LOCK, CALIBRATION, FIT)
LOCK_MILESTONE = "phase-8-reference-run"
BASELINE_SPLITS = (FIT,)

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
SALT_LINE = re.compile(r"salt_sha256:\s*`?([0-9a-f]{64})`?")
GENESIS = "0" * 64
RESAMPLES = 2_000
SEED = 7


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


def digest(text: str | bytes) -> str:
    return hashlib.sha256(text.encode() if isinstance(text, str) else text).hexdigest()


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
    return fetch(RESPONSES, root), fetch(SOURCE_INFO, root)


def split_passages(text: str) -> list[str]:
    return [p.strip() for p in PASSAGE_MARK.split(text) if p.strip()]


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    with path.open(encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def write_jsonl(path: Path, rows: Iterable[dict[str, Any]]) -> str:
    path.parent.mkdir(parents=True, exist_ok=True)
    text = "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows)
    path.write_text(text, encoding="utf-8", newline="\n")
    return digest(path.read_bytes())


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


def normalise(text: str) -> str:
    return " ".join(text.lower().split()).rstrip("?.!")


def link(r: dict[str, Any], kind: str) -> str:
    if kind == "question":
        return f"question:{normalise(r['question'])}"
    return "passages:" + digest("\n".join(normalise(p) for p in r["passages"]))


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
    for kind in ("question", "passages"):
        before = count()
        for r in records:
            a, b = find(f"source:{r['source_id']}"), find(link(r, kind))
            if a != b:
                parent[max(a, b)] = min(a, b)
        merges[kind] = before - count()
    members: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for r in records:
        members[find(f"source:{r['source_id']}")].append(r)
    return {min(x["source_id"] for x in group): group for group in members.values()}, merges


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


def primary(records: Sequence[dict[str, Any]], salt: str) -> set[str]:
    return {
        min((r["id"] for r in members), key=lambda i: digest(f"{salt}:primary:{i}"))
        for members in groups(records).values()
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


def append(root: Path, name: str, entry: dict[str, Any]) -> dict[str, Any]:
    lines = log_lines(root, name)
    full = {"at": now(), **entry, "prev": digest(lines[-1]) if lines else GENESIS}
    with log_path(root, name).open("a", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(full, ensure_ascii=False) + "\n")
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


def commitment(prereg: Path) -> str:
    found = SALT_LINE.search(prereg.read_text(encoding="utf-8"))
    if not found:
        raise DataError(f"{prereg} records no salt_sha256")
    return found.group(1)


def source_rows(sources: Sequence[Source]) -> list[dict[str, Any]]:
    return [
        {"url": s.url, "file": s.file, "bytes": SIZES.get(s.file), "sha256": s.sha256, "license": s.license}
        for s in sources
    ]


def freeze(
    records: Sequence[dict[str, Any]],
    salt: str,
    salt_sha256: str,
    root: Path = REFERENCE,
    name: str = NAME,
    sources: Sequence[Source] = (RESPONSES, SOURCE_INFO),
) -> dict[str, Any]:
    path = manifest_path(root, name)
    if path.exists():
        raise DataError(f"{path} exists; a frozen manifest is never rewritten")
    if digest(salt) != salt_sha256:
        raise DataError("the salt does not match its registered sha256")
    grouped, merges = components(records)
    p = plan(len(grouped), len(records))
    splits = assign(records, p.planned_groups, salt)
    manifest: dict[str, Any] = {
        "name": name,
        "label_type": LABEL_TYPE,
        "loader": LOADER,
        "created_at": now(),
        "salt": salt,
        "salt_sha256": salt_sha256,
        "repo": REPO,
        "commit": COMMIT,
        "citation": CITATION,
        "sources": source_rows(sources),
        "iaa": IAA,
        "task": QA_TASK,
        "plan": asdict(p),
        "grouping": {"keys": ["source_id", "question", "passages"], "merges": merges},
        "splits": splits,
    }
    parts = by_split(records, manifest)
    manifest["counts"] = {
        s: {"groups": len(groups(rs)), "answers": len(rs), "quality": quality_counts(rs)} for s, rs in parts.items()
    }
    manifest["fingerprints"] = {s: fingerprint(rs) for s, rs in parts.items()}
    manifest["manifest_sha256"] = manifest_hash(manifest)
    root.mkdir(parents=True, exist_ok=True)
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
            "salt_sha256": salt_sha256,
        },
    )
    return manifest


def load_manifest(root: Path = REFERENCE, name: str = NAME) -> dict[str, Any]:
    return dict(json.loads(manifest_path(root, name).read_text(encoding="utf-8")))


def mismatched(records: Sequence[dict[str, Any]], manifest: dict[str, Any]) -> list[str]:
    bad = [] if manifest_hash(manifest) == manifest.get("manifest_sha256") else ["manifest"]
    parts = by_split(records, manifest)
    return bad + [s for s in SPLITS if fingerprint(parts[s]) != manifest["fingerprints"][s]]


def check(records: Sequence[dict[str, Any]], root: Path = REFERENCE, name: str = NAME) -> list[str]:
    bad = mismatched(records, load_manifest(root, name))
    result = "ok" if not bad else f"mismatch: {', '.join(bad)}"
    append(root, name, {"split": "all", "kind": "check", "purpose": "frozen-hash check", "result": result})
    return bad


def git(repo: Path, *args: str) -> str:
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True, check=True).stdout


def registered(prereg: Path, repo: Path) -> dict[str, str]:
    try:
        rel = prereg.resolve().relative_to(repo.resolve()).as_posix()
        git(repo, "ls-files", "--error-unmatch", rel)
        dirty = git(repo, "status", "--porcelain", "--", rel)
        head = git(repo, "rev-parse", "HEAD").strip()
    except (ValueError, subprocess.CalledProcessError) as e:
        raise ReadRefused(f"{prereg} is not a committed file of {repo}") from e
    if dirty.strip():
        raise ReadRefused(f"{prereg} has uncommitted changes")
    return {"prereg": rel, "prereg_sha256": digest(prereg.read_bytes()), "commit": head}


def lock_state(entries: Sequence[dict[str, Any]]) -> str:
    state = "free"
    for e in entries:
        if e["split"] == LOCK and e["kind"] == "read":
            state = {"started": "busy", "failed": "free", "completed": "done"}[e["status"]]
    return state


def guard(split: str, milestone: str | None, prereg: Path | None, root: Path, name: str, repo: Path) -> dict[str, Any]:
    if split not in SPLITS:
        raise DataError(f"unknown split {split}; one of {', '.join(SPLITS)}")
    if split == FIT:
        return {"prereg": None, "prereg_sha256": None, "commit": None}
    if prereg is None:
        raise ReadRefused(f"the {split} split is read only under a committed preregistration")
    info = registered(prereg, repo)
    if split == LOCK:
        if milestone != LOCK_MILESTONE or LOCK_MILESTONE not in prereg.read_text(encoding="utf-8"):
            raise ReadRefused(
                f"the lock split is read only at milestone {LOCK_MILESTONE}, named in the preregistration"
            )
        if lock_state(reads(root, name)) != "free":
            raise ReadRefused("the lock split was already read once")
    return info


def export(
    records: Sequence[dict[str, Any]],
    split: str,
    purpose: str,
    milestone: str | None = None,
    prereg: Path | None = None,
    root: Path = REFERENCE,
    name: str = NAME,
    repo: Path = ROOT,
) -> list[dict[str, Any]]:
    info = guard(split, milestone, prereg, root, name, repo)
    manifest = load_manifest(root, name)
    bad = mismatched(records, manifest)
    if "manifest" in bad or split in bad:
        raise DataError(f"split {split} or its manifest does not match the frozen fingerprint")
    part = by_split(records, manifest)[split]
    append(
        root,
        name,
        {
            "split": split,
            "kind": "read",
            "status": "started",
            "purpose": purpose,
            "milestone": milestone,
            **info,
            "fingerprint": fingerprint(part),
        },
    )
    return part


def finish(split: str, output_sha256: str | None, root: Path = REFERENCE, name: str = NAME) -> None:
    status = "completed" if output_sha256 else "failed"
    append(root, name, {"split": split, "kind": "read", "status": status, "output_sha256": output_sha256})


def completed_outputs(split: str, root: Path = REFERENCE, name: str = NAME) -> set[str]:
    return {
        e["output_sha256"]
        for e in reads(root, name)
        if e["split"] == split and e["kind"] == "read" and e.get("status") == "completed"
    }


def baseline_input(path: Path, root: Path = REFERENCE, name: str = NAME) -> str:
    sha = digest(path.read_bytes())
    if sha not in completed_outputs(FIT, root, name):
        raise ReadRefused(f"{path} is not the output of a completed fit read in the access log")
    return sha


def audit(root: Path = REFERENCE, name: str = NAME, against: str | None = None, repo: Path = ROOT) -> list[str]:
    lines = log_lines(root, name)
    problems = []
    prev = GENESIS
    entries = []
    for i, line in enumerate(lines, 1):
        entry = json.loads(line)
        if entry.get("prev") != prev:
            problems.append(f"line {i}: the hash chain is broken")
        prev = digest(line)
        entries.append(entry)
    freezes = [e for e in entries if e["kind"] == "freeze"]
    if len(freezes) != 1 or entries[0]["kind"] != "freeze":
        problems.append("the log must start with its only freeze entry")
    manifest = load_manifest(root, name)
    if manifest_hash(manifest) != manifest.get("manifest_sha256"):
        problems.append("the manifest does not match its own manifest_sha256")
    if freezes and freezes[0].get("manifest_sha256") != manifest.get("manifest_sha256"):
        problems.append("the manifest is not the one the freeze entry recorded")
    state = "free"
    for i, e in enumerate(entries, 1):
        if e["kind"] != "read":
            continue
        if e["status"] == "started" and e["split"] != FIT and not e.get("prereg"):
            problems.append(f"line {i}: a {e['split']} read without a preregistration")
        if e["split"] != LOCK:
            continue
        if e["status"] == "started" and (state != "free" or e.get("milestone") != LOCK_MILESTONE):
            problems.append(f"line {i}: a lock read outside its single milestone read")
        state = {"started": "busy", "failed": "free", "completed": "done"}[e["status"]]
    if against:
        rel = log_path(root, name).resolve().relative_to(repo.resolve()).as_posix()
        try:
            old = git(repo, "show", f"{against}:{rel}")
        except subprocess.CalledProcessError:
            old = ""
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
        bad = [s for s in checked if s["unsupported"]]
        out.append(
            {
                "id": r["id"],
                "group": group[r["id"]],
                "hallucinated": hallucinated(r),
                "score": min(s["support"] for s in checked) if checked else NO_CHECKABLE,
                "top": max((s["support"] for s in checked), default=-math.inf),
                "top_bad": max((s["support"] for s in bad), default=-math.inf),
                "verdict_shown": any(s["supported_verdict"] for s in rows),
                "verdict_error": any(s["supported_verdict"] and s["unsupported"] for s in rows),
                "label_unchecked_only": hallucinated(r) and not bad,
                "sentences": rows,
            }
        )
    return out


def outcome(answer: dict[str, Any], threshold: float | None) -> tuple[bool, bool]:
    if threshold is None:
        return answer["verdict_shown"], answer["verdict_error"]
    return answer["top"] >= threshold, answer["top_bad"] >= threshold


def coverage(items: list[dict[str, Any]], threshold: float | None) -> float:
    return sum(outcome(a, threshold)[0] for a in items) / len(items) if items else math.nan


def risk(items: list[dict[str, Any]], threshold: float | None) -> float:
    released = [error for shown, error in (outcome(a, threshold) for a in items) if shown]
    return sum(released) / len(released) if released else math.nan


def select(items: list[dict[str, Any]], level: float) -> float | None:
    ok = [(coverage(items, t), -t) for t in GRID if risk(items, t) <= level]
    return -max(ok)[1] if ok else None


def selected(
    metric: Callable[[list[dict[str, Any]], float | None], float], level: float
) -> Callable[[list[Any]], float]:
    def statistic(items: list[dict[str, Any]]) -> float:
        t = select(items, level)
        return math.nan if t is None else metric(items, t)

    return statistic


def answer_auroc(items: list[dict[str, Any]]) -> float:
    return stats.auroc([a["score"] for a in items], [not a["hallucinated"] for a in items])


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
    return {"value": None if math.isnan(e.mean) else e.mean, "low": e.low, "high": e.high, "clusters": e.n}


def curve_point(items: list[dict[str, Any]], threshold: float | None) -> dict[str, Any]:
    results = [outcome(a, threshold) for a in items]
    released = sum(shown for shown, _ in results)
    errors = sum(error for shown, error in results if shown)
    return {
        "threshold": "verdict" if threshold is None else threshold,
        "released": released,
        "errors": errors,
        "coverage": released / len(items) if items else None,
        "risk": errors / released if released else None,
    }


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
    return dict(zip(keys, seen.pop(), strict=True))


def baseline(
    records: Sequence[dict[str, Any]], reports: Sequence[dict[str, Any]], salt: str, resamples: int = RESAMPLES
) -> dict[str, Any]:
    items = answers(records, reports)
    clustered: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for a in items:
        clustered[a["group"]].append(a)
    clusters = list(clustered.values())
    firsts = primary(records, salt)
    primary_point = curve_point([a for a in items if a["id"] in firsts], None)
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
        "score_mass": {"clean": gated(items, True), "hallucinated": gated(items, False)},
        "verdict_point": {
            **curve_point(items, None),
            "coverage_ci": estimate(clusters, lambda xs: coverage(xs, None), resamples),
            "risk_ci": estimate(clusters, lambda xs: risk(xs, None), resamples),
            "primary": {
                **primary_point,
                "risk_upper_95": stats.clopper_pearson_upper(errors, released, 0.05) if released else None,
            },
        },
        "curve": [curve_point(items, t) for t in GRID],
        "at_risk": {
            str(level): {
                "threshold": select(items, level),
                "coverage": estimate(clusters, selected(coverage, level), resamples),
                "risk": estimate(clusters, selected(risk, level), resamples),
            }
            for level in RISKS
        },
    }

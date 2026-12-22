import re
import subprocess
from dataclasses import dataclass
from pathlib import Path

from lumen_lab import readme_claims

VERDICTS = ("holds", "fixed", "reworded", "unproven-blocked")
BACKTICK = re.compile(r"`([^`]+)`")
PATH_LIKE = re.compile(r"^[\w.*/-]+\.(?:md|json|jsonl|rs|py|sh|ps1|toml|yaml|yml|ts|tsx|mjs|csv|tsv)$")
TEST_REF = re.compile(r"^([\w./-]+\.\w+)::(\w+)$")
LOCATION = re.compile(r"^([\w./-]+\.\w+):(\d+)$")
OPEN_ITEM = re.compile(r"\bO\d+\b|open item \d+")
LEDGER_ROW = re.compile(r'^\| <a id="claim-(\d+)"></a>\d+ \|')
NOT_COMMITTED = "(not committed)"
ADR_URL = "https://github.com/erdilatifi/lumen/blob/main/docs/adr/"


@dataclass(frozen=True)
class Repo:
    root: Path
    files: frozenset[str]

    @classmethod
    def at(cls, root: Path) -> "Repo":
        listed = subprocess.run(
            ["git", "ls-files", "--cached", "--others", "--exclude-standard"],
            cwd=root,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        return cls(root, frozenset(line.strip() for line in listed.splitlines() if line.strip()))

    def resolve(self, token: str) -> list[str]:
        token = token.strip().removeprefix("./")
        if "*" in token:
            return sorted(f for f in self.files if Path(f).match(token))
        if token in self.files:
            return [token]
        return sorted(f for f in self.files if f.endswith("/" + token))

    def text(self, relative: str) -> str:
        return (self.root / relative).read_text(encoding="utf-8", errors="replace")


def cells(line: str) -> list[str]:
    return [c.strip() for c in line.strip().strip("|").split(" | ")]


def path_tokens(cell: str) -> list[str]:
    out = []
    for match in BACKTICK.finditer(cell):
        token = match.group(1)
        if " " in token or not PATH_LIKE.match(token):
            continue
        if cell[match.end() :].lstrip().startswith(NOT_COMMITTED):
            continue
        out.append(token)
    return out


def ledger_evidence(ledger: str, repo: Repo) -> list[str]:
    found = []
    for line in ledger.splitlines():
        row = LEDGER_ROW.match(line)
        if not row:
            continue
        parts = cells(line)
        source = parts[2] if len(parts) > 2 else ""
        tokens = path_tokens(source)
        if not tokens and NOT_COMMITTED not in source:
            found.append(f"claim {row.group(1)}: names no committed evidence file")
        found += [f"claim {row.group(1)}: evidence {t} is not in the repository" for t in tokens if not repo.resolve(t)]
    return found


def rounds_to(stated: str, value: str) -> bool:
    if stated == value:
        return True
    decimals = len(stated.split(".")[1]) if "." in stated else 0
    value_decimals = len(value.split(".")[1]) if "." in value else 0
    if value_decimals <= decimals or value.count(".") > 1:
        return False
    return f"{float(value):.{decimals}f}" == stated


def page_numbers(markdown: str, ledger: str, repo: Repo) -> list[str]:
    known = {readme_claims.normalise(n) for n in readme_claims.ANY_NUMBER.findall(ledger)}
    found = []
    for block in readme_claims.blocks(markdown):
        named = [f for t in BACKTICK.findall(block.text) for f in repo.resolve(t) if PATH_LIKE.match(Path(t).name)]
        sources = known | {
            readme_claims.normalise(n) for f in named for n in readme_claims.ANY_NUMBER.findall(repo.text(f))
        }
        for number in readme_claims.numbers(block.text):
            if not any(rounds_to(number, s) for s in sources):
                found.append(f"{block.line}: {number} is in no ledger row and no file the paragraph names")
    return found


def audit_rows(audit: str, repo: Repo) -> list[str]:
    found = []
    rows = 0
    for number, line in enumerate(audit.splitlines(), 1):
        if not re.match(r"^\| [A-Z]+\d+ \|", line):
            continue
        rows += 1
        parts = cells(line)
        if len(parts) != 6:
            found.append(f"{number}: expected 6 cells, got {len(parts)}")
            continue
        _, _, location, evidence, checked, verdict = parts
        verdict = verdict.strip("*")
        if verdict not in VERDICTS:
            found.append(f"{number}: verdict {verdict!r} is not one of {', '.join(VERDICTS)}")
        if verdict == "unproven-blocked" and not OPEN_ITEM.search(checked + evidence):
            found.append(f"{number}: an unproven claim must name its open item")
        if not checked:
            found.append(f"{number}: says nothing about how it was checked")
        for token in BACKTICK.findall(location):
            found += located(number, token, repo)
        refs = BACKTICK.findall(evidence)
        if not refs:
            found.append(f"{number}: names no evidence")
        uncommitted = set(re.findall(rf"`([^`]+)` {re.escape(NOT_COMMITTED)}", evidence))
        refs = [token for token in refs if token not in uncommitted]
        for token in refs:
            found += evidenced(number, token, repo)
    if rows == 0:
        found.append("no audit rows")
    return found


def located(number: int, token: str, repo: Repo) -> list[str]:
    match = LOCATION.match(token)
    if not match:
        return [f"{number}: location {token} is not path:line"]
    paths = repo.resolve(match.group(1))
    if not paths:
        return [f"{number}: location {token} is not in the repository"]
    lines = repo.text(paths[0]).count("\n") + 1
    return [] if int(match.group(2)) <= lines else [f"{number}: location {token} is past the end of the file"]


def evidenced(number: int, token: str, repo: Repo) -> list[str]:
    test = TEST_REF.match(token)
    if test:
        paths = repo.resolve(test.group(1))
        if not paths:
            return [f"{number}: evidence file {test.group(1)} is not in the repository"]
        name = test.group(2)
        if not any(re.search(rf"\b{name}\b", repo.text(p)) for p in paths):
            return [f"{number}: {name} is not defined in {test.group(1)}"]
        return []
    if " " not in token and PATH_LIKE.match(token) and not repo.resolve(token):
        return [f"{number}: evidence {token} is not in the repository"]
    return []


def unindexed_decisions(root: Path) -> list[str]:
    index = (root / "docs" / "book" / "src" / "decisions.md").read_text(encoding="utf-8").splitlines()
    found = []
    for path in sorted((root / "docs" / "adr").glob("*.md")):
        number, title = path.read_text(encoding="utf-8").splitlines()[0].removeprefix("# ").split(" ", 1)
        row = f"| {number.rstrip('.:')} | [{title}]({ADR_URL}{path.name})"
        if not any(line.startswith(row) for line in index):
            found.append(f"{path.name}: the index has no row starting {row}")
    return found


def check(root: Path) -> list[str]:
    repo = Repo.at(root)
    ledger = (root / "docs" / "claims-ledger.md").read_text(encoding="utf-8")
    found = [f"docs/claims-ledger.md: {f}" for f in ledger_evidence(ledger, repo)]
    for draft in sorted((root / "docs" / "launch").glob("*.md")):
        findings = readme_claims.check(draft.read_text(encoding="utf-8"), ledger, root, draft.parent)
        found += [f"{draft.relative_to(root).as_posix()}:{f}" for f in findings]
    limits = root / "docs" / "book" / "src" / "limits.md"
    found += [f"docs/book/src/limits.md:{f}" for f in page_numbers(limits.read_text(encoding="utf-8"), ledger, repo)]
    audit = (root / "docs" / "claims-audit.md").read_text(encoding="utf-8")
    found += [f"docs/claims-audit.md:{f}" for f in audit_rows(audit, repo)]
    found += [f"docs/book/src/decisions.md: {f}" for f in unindexed_decisions(root)]
    return found

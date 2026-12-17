import json
import os
import re
import sys
import time
from pathlib import Path
from typing import Any

from lumen_lab.capeval import reviewer
from lumen_lab.capeval.server import Server, lumen_server

VERIFY_FORMAT = "lumen-verify/0.1"
CONTROL_SHARE = (0.15 - 0.06, 0.15 + 0.06)
SLOTS = 200
BLIND_FORBIDDEN = ("verdict", "score", "probability", "model", "backend", "stance", "reason", "judgement", "status")
FACTS = [
    f"The {part} of module {i} accepts at most {limit} entries."
    for i in range(1, 71)
    for part, limit in (("cache", 100 + i), ("queue", 200 + i), ("table", 300 + i), ("buffer", 400 + i))
]
QUESTIONS = [
    "How many entries does the query cache hold?",
    "When does a cache entry expire?",
    "When is the cache cleared?",
    "Which entry does eviction remove?",
    "Which port does the server listen on?",
    "How many connections does the server accept?",
    "When does a request time out?",
    "What does the server write per request?",
    "What can an editor key do?",
    "What happens to a revoked key?",
]

DESIGN_ORDER = ("labels", "calibration", "replay", "rerank", "contradictions", "probes", "gates")


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def verify(server: Server, sentence: str) -> dict[str, Any]:
    body = {"format": VERIFY_FORMAT, "answer": sentence, "passages": [{"id": "p1", "text": sentence}]}
    report: dict[str, Any] = server.request("POST", "/v1/verify", body)
    return report


def socket_audit(log: Path) -> list[str]:
    outside = []
    for line in log.read_text(errors="replace").splitlines():
        if "connect(" not in line or "AF_INET" not in line:
            continue
        address = re.search(r'inet_addr\("([^"]+)"\)|inet_pton\(AF_INET6, "([^"]+)"', line)
        host = next((g for g in address.groups() if g), "") if address else ""
        if not (host.startswith("127.") or host in ("::1", "::ffff:127.0.0.1", "0.0.0.0", "::")):
            outside.append(line.strip()[:200])
    return outside


def strace_wrapper(log: Path) -> tuple[str, ...]:
    return ("strace", "-f", "-qq", "-e", "trace=connect", "-A", "-o", str(log))


def capture(binary: str, work: Path) -> str:
    log = work / "connect.strace"
    audit = sys.platform == "linux" and os.environ.get("CAPEVAL_SOCKET_AUDIT") == "1"
    wrapper = strace_wrapper(log) if audit else ()
    with lumen_server(binary, wrapper=wrapper) as server:
        checked = 0
        for i in range(20):
            checked += len(verify(server, FACTS[i])["sentences"])
        for question in QUESTIONS:
            events = server.request("POST", "/v1/query", {"collection": "docs", "query": question, "stream": False})
            checked += sum(1 for e in events if e["type"] == "claim_check")
        deadline = time.monotonic() + 30
        rows = server.rows("SELECT audit_p, active_p FROM claims")
        while len(rows) < checked and time.monotonic() < deadline:
            time.sleep(0.2)
            rows = server.rows("SELECT audit_p, active_p FROM claims")
        require(len(rows) == checked, f"{checked} checked sentences but {len(rows)} claim rows")
        require(all(a > 0 and b is not None for a, b in rows), "a claim row lacks audit_p or active_p")
        require(not server.rows("SELECT 1 FROM share_consents"), "a consent other than local exists")
    if not audit:
        return f"{checked} claims captured with probabilities; socket audit not run here"
    outside = socket_audit(log)
    require(not outside, f"non-loopback connects: {outside[:3]}")
    return f"{checked} claims captured; no non-loopback connect in the strace log"


def walk_keys(value: Any) -> list[str]:
    if isinstance(value, dict):
        return [*value, *(k for v in value.values() for k in walk_keys(v))]
    if isinstance(value, list):
        return [k for v in value for k in walk_keys(v)]
    return []


def blind_review(binary: str, work: Path) -> str:
    env = {"LUMEN_AUDIT_P": "1", "LUMEN_REVIEW_DAILY_BUDGET": "1000"}
    with lumen_server(binary, env, ingest=False) as server:
        asker = reviewer.client_for(server, reviewer.create_key(server, "asker", "editor"))
        blind = reviewer.client_for(server, reviewer.create_key(server, "blind", "editor"))
        for sentence in FACTS[: SLOTS + 60]:
            verify(asker, sentence)
        disputed = server.rows("SELECT id FROM claims LIMIT 1")[0][0]
        answer = asker.request("POST", f"/v1/claims/{disputed}/judgements", {"stance": "dispute", "reason": "misread"})
        require(answer["queued"] is True, "the dispute was not queued")
        first = reviewer.next_item(blind)
        require(first is not None, "the blind queue is empty")
        assert first is not None
        leaked = sorted(set(walk_keys(first)) & set(BLIND_FORBIDDEN))
        require(not leaked, f"blind item carries {leaked}")
        served = reviewer.review(server, blind, SLOTS, lambda _: "supported")
        require(len(served) == SLOTS, f"only {len(served)} of {SLOTS} slots served")
        controls = server.rows("SELECT count(*) FROM review_items WHERE control_kind IS NOT NULL")[0][0]
        share = controls / SLOTS
        require(CONTROL_SHARE[0] <= share <= CONTROL_SHARE[1], f"control share {share:.3f}")
        modes = {m for (m,) in server.rows("SELECT review_mode FROM judgements WHERE item_id IS NOT NULL")}
        require(modes == {"blind"}, f"review modes {sorted(modes)}")
    return f"control share {share:.3f} over {SLOTS} served slots; blind item keys clean"


def drift_burst(binary: str, work: Path) -> str:
    env = {"LUMEN_AUDIT_P": "1", "LUMEN_REVIEW_DAILY_BUDGET": "1000"}
    with lumen_server(binary, env, ingest=False) as server:
        asker = reviewer.client_for(server, reviewer.create_key(server, "asker", "editor"))
        blind = reviewer.client_for(server, reviewer.create_key(server, "blind", "editor"))
        for sentence in FACTS[:260]:
            verify(asker, sentence)
        reviewer.review(server, blind, 250, lambda _: "unsupported")
        server.cli("learn", "update")
        status = json.loads(server.cli("learn", "status"))
        artefacts = json.loads(server.cli("learn", "artefacts"))
        scope = status["scopes"][0]
        require(scope["cut"] >= scope["certified_cut"], f"cut {scope['cut']} below certified {scope['certified_cut']}")
        require(bool(scope["alarms"]) or bool(artefacts["events"]), "no alarm and no learning event after the burst")
        require(bool(scope["boosted"]), "audit rate not raised after the alarm")
    return f"burst raised an alarm; cut {scope['cut']}, audit boost on"


def consolidation(binary: str, work: Path) -> str:
    with lumen_server(binary, ingest=False) as server:
        verify(server, FACTS[0])
        report = json.loads(server.cli("learn", "consolidate"))
    steps = [s["name"] for s in report.get("steps", [])]
    require(bool(report), "consolidation wrote no report")
    ran = [s for s in steps if s in DESIGN_ORDER]
    missing = sorted(set(DESIGN_ORDER) - set(ran))
    require(not missing, f"the report lists no {missing} step")
    expected = [s for s in DESIGN_ORDER if s in ran]
    require(ran == expected, f"steps ran as {ran}; design 6.7 orders them {expected}")
    return f"steps ran in the 6.7 order: {ran}"


def near_memory(binary: str, work: Path) -> str:
    with lumen_server(binary, ingest=False) as server:
        before = verify(server, FACTS[0])["sentences"]
        columns = server.rows("SELECT name, type, \"notnull\" FROM pragma_table_info('near_vectors')")
        require(bool(columns), "no near_vectors table")
        first = server.rows("SELECT claim_hash, evidence_hash FROM claims LIMIT 1")[0]
        known = {"claim_hash": first[0], "evidence_hash": first[1]}
        values = [known.get(n, b"\x00" * 16 if "BLOB" in t.upper() else 1) for n, t, _ in columns]
        connection_query = f"INSERT INTO near_vectors VALUES ({', '.join('?' * len(columns))})"
        import sqlite3

        with sqlite3.connect(server.data / "lumen.db", timeout=30) as connection:
            connection.execute(connection_query, values)
        after = verify(server, FACTS[0])["sentences"]
    require(before == after, "verdicts changed when near features were present")
    return "verdicts identical with and without stored near features"


def offline_consolidation(binary: str, work: Path) -> str:
    interfaces = sorted(p.name for p in Path("/sys/class/net").iterdir()) if Path("/sys/class/net").is_dir() else []
    if interfaces != ["lo"]:
        raise LookupError("not inside a loopback-only network namespace (run under `unshare -n`)")
    log = work / "offline.strace"
    with lumen_server(binary, wrapper=strace_wrapper(log)) as server:
        for sentence in FACTS[:5]:
            verify(server, sentence)
        server.request("POST", "/v1/query", {"collection": "docs", "query": QUESTIONS[0], "stream": False})
        server.cli("learn", "consolidate")
        server.cli("learn", "update")
    outside = socket_audit(log)
    require(not outside, f"non-loopback connects: {outside[:3]}")
    return "capture, consolidation and update completed with only loopback"

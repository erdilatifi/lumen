import contextlib
import importlib.util
import json
import os
import re
import socket
import sqlite3
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

from lumen_lab.capeval import reviewer
from lumen_lab.capeval.h2h_adapter import cli_train
from lumen_lab.capeval.server import Server, lumen_server
from lumen_lab.paths import ROOT

VERIFY_FORMAT = "lumen-verify/0.1"
CONTROL_SHARE = (0.15 - 0.06, 0.15 + 0.06)
SLOTS = 200
LABELLED = 40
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


def verify(server: Server, sentence: str, passage: str | None = None) -> dict[str, Any]:
    body = {"format": VERIFY_FORMAT, "answer": sentence, "passages": [{"id": "p1", "text": passage or sentence}]}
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
        with sqlite3.connect(server.data / "lumen.db", timeout=30) as connection:
            connection.execute(connection_query, values)
        after = verify(server, FACTS[0])["sentences"]
    require(before == after, "verdicts changed when near features were present")
    return "verdicts identical with and without stored near features"


def offline_consolidation(binary: str, work: Path) -> str:
    interfaces = sorted(name for _, name in socket.if_nameindex())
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


def cli_result(server: Server, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [server.binary, "--data-dir", str(server.data), *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        env=server.env,
        cwd=ROOT,
        check=False,
    )


def execute(server: Server, statement: str, values: tuple[Any, ...]) -> None:
    with contextlib.closing(sqlite3.connect(server.data / "lumen.db", timeout=30)) as connection, connection:
        connection.execute(statement, values)


def claim_checks(server: Server) -> list[dict[str, Any]]:
    events = server.request("POST", "/v1/query", {"collection": "docs", "query": QUESTIONS[0], "stream": False})
    return [e for e in events if e["type"] == "claim_check"]


def written_claims(server: Server, count: int) -> list[tuple[Any, ...]]:
    query = "SELECT id, verdict, collection_id FROM claims ORDER BY sentence_index"
    deadline = time.monotonic() + 30
    rows = server.rows(query)
    while len(rows) < count and time.monotonic() < deadline:
        time.sleep(0.2)
        rows = server.rows(query)
    require(len(rows) >= count, f"{count} checked sentences but {len(rows)} claim rows")
    return rows


def remembered_answer(binary: str, serve: str) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    with lumen_server(binary, {"LUMEN_LEARNING_MEMORY": serve, "LUMEN_AUDIT_P": "1"}) as server:
        before = claim_checks(server)
        require(bool(before), "the answer had no checked sentence")
        claims = written_claims(server, len(before))
        for claim_id, verdict, _ in claims:
            execute(
                server,
                "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes, blind_votes,"
                " champion_supported, run_id, updated_at) VALUES (?, 'trusted', ?, 0.0, 0.999, 2, 2, NULL, 'r', 1)",
                (claim_id, int(verdict != "supported")),
            )
        for scope in {"deployment", *(f"collection:{c[2]}" for c in claims if c[2])}:
            execute(
                server,
                "INSERT INTO memory_gates (scope, applies, wins, losses, e_value, switches, updated_at)"
                " VALUES (?, 1, 8, 0, 100.0, 1, 1)",
                (scope,),
            )
        after = claim_checks(server)
    return before, after


def verdicts(checks: list[dict[str, Any]]) -> list[str]:
    return [json.dumps({k: c.get(k) for k in ("sentence", "verdict", "status")}, sort_keys=True) for c in checks]


def memory_switch(binary: str, work: Path) -> str:
    before, after = remembered_answer(binary, "1")
    if verdicts(before) == verdicts(after):
        raise LookupError("the trusted labels changed no verdict with memory on, so switching it off proves nothing")
    before, after = remembered_answer(binary, "0")
    require(verdicts(before) == verdicts(after), "LUMEN_LEARNING_MEMORY=0 still served a remembered verdict")
    return "the remembered verdict is served with memory on and not with LUMEN_LEARNING_MEMORY=0"


def privacy(binary: str, work: Path) -> str:
    env = {"LUMEN_AUDIT_P": "1", "LUMEN_REVIEW_DAILY_BUDGET": "1000"}
    with lumen_server(binary, env, ingest=False) as server:
        asker = reviewer.client_for(server, reviewer.create_key(server, "asker", "editor"))
        blind = reviewer.client_for(server, reviewer.create_key(server, "blind", "editor"))
        for sentence in FACTS[:60]:
            verify(asker, sentence)
        written_claims(server, 60)
        reviewer.review(server, blind, 40, lambda _: "supported")
        server.cli("learn", "update")
        found = server.rows("SELECT c.trace_id FROM judgements j JOIN claims c ON c.id = j.claim_id LIMIT 1")
        require(bool(found), "no judgement was recorded")
        trace = found[0][0]
        claims = [r[0] for r in server.rows("SELECT id FROM claims WHERE trace_id = ?", (trace,))]
        marks = ", ".join("?" * len(claims))
        server.cli("learn", "forget", trace)
        for table, column in (("claims", "id"), ("judgements", "claim_id"), ("review_items", "claim_id")):
            left = server.rows(f"SELECT count(*) FROM {table} WHERE {column} IN ({marks})", tuple(claims))[0][0]
            require(left == 0, f"{left} rows of the deleted trace remain in {table}")
        require(not server.rows("SELECT 1 FROM signals WHERE trace_id = ?", (trace,)), "signals of the trace remain")
        require(not server.rows("SELECT 1 FROM traces WHERE id = ?", (trace,)), "the trace remains")
        labeller = server.rows(
            "SELECT l.id FROM labellers l JOIN judgements j ON j.labeller_id = l.id"
            " WHERE l.principal IS NOT NULL LIMIT 1"
        )
        require(bool(labeller), "no labeller with a principal and judgements")
        who = labeller[0][0]
        kept = "SELECT claim_id, label FROM judgements WHERE labeller_id = ? ORDER BY claim_id"
        judged = server.rows(kept, (who,))
        before = json.loads(server.cli("learn", "labels"))
        server.cli("learn", "anonymise", who)
        after = json.loads(server.cli("learn", "labels"))
        require(server.rows("SELECT principal FROM labellers WHERE id = ?", (who,)) == [(None,)], "principal kept")
        require(server.rows(kept, (who,)) == judged, "anonymising changed the labeller's judgements")
        require(reliabilities(before) == reliabilities(after), "anonymising changed a reliability")
    return "the deleted trace left no claim, judgement or signal; the anonymised labeller kept its reliability"


def reliabilities(report: dict[str, Any]) -> dict[str, dict[str, Any]]:
    return {r["labeller_id"]: {k: v for k, v in r.items() if k != "principal"} for r in report["labellers"]}


def export_labels(server: Server, out: Path) -> None:
    for i, fact in enumerate(FACTS[:LABELLED]):
        verify(server, fact, FACTS[i + LABELLED] if i % 2 else fact)
    with contextlib.closing(sqlite3.connect(server.data / "lumen.db", timeout=30)) as connection, connection:
        connection.execute(
            "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes, blind_votes,"
            " champion_supported, run_id, updated_at)"
            " SELECT id, 'trusted', verdict = 'supported', iif(verdict = 'supported', 0.99, 0.01), 0.95, 1, 1,"
            " verdict = 'supported', 'gate', 1 FROM claims"
        )
    counts = json.loads(server.cli("learn", "export", str(out), "--allow-ineligible"))["counts"]
    require(min(counts["supported"], counts["not_supported"]) > 0, f"the export lacks a class: {counts}")


def adapter_gates(binary: str, work: Path) -> str:
    if importlib.util.find_spec("torch") is None:
        raise LookupError("the learn extra (torch) is not installed, so no candidate backend can be built")
    base, labels = work / "gate-base", work / "gate-labels.jsonl"
    candidate, trained = work / "gate-candidate", work / "gate-train.json"
    name = f"onnx:{candidate}"
    champion = "SELECT artefact_id FROM champions WHERE kind = 'verifier'"
    with lumen_server(binary, {"LUMEN_LEARNING_ADAPTER": "1"}, ingest=False) as server:
        export_labels(server, labels)
        for args in (
            ["fetch-base", "--base", str(base)],
            [
                *("train", "--base", str(base), "--data", str(labels), "--mode", "head", "--epochs", "0"),
                *("--allow-ineligible", "--out", str(candidate), "--report", str(trained)),
            ],
        ):
            done = cli_train(args)
            if done.returncode != 0:
                raise RuntimeError(f"lumen-lab learn {args[0]}: {done.stderr.strip()[-300:]}")
        weights = json.loads((candidate / "backend.json").read_text(encoding="utf-8"))["onnx_sha256"]

        def promote(report: dict[str, Any]) -> dict[str, Any]:
            path = work / "gate-floors.json"
            path.write_text(json.dumps(report), encoding="utf-8")
            found: dict[str, Any] = json.loads(server.cli("learn", "promote-adapter", str(path)))
            require(found["passed"] is False, "promotion passed without a live shadow")
            require(not server.rows(champion), "a refused candidate moved the champion pointer")
            return found

        def failed(found: dict[str, Any]) -> list[str]:
            return [g["name"] for g in found["gates"] if not g["passed"]]

        path = work / "gate-floors.json"
        path.write_text("{}", encoding="utf-8")
        unshadowed = cli_result(server, "learn", "promote-adapter", str(path))
        require(unshadowed.returncode != 0, "promotion ran with no adapter in shadow")
        require("no adapter is in shadow" in unshadowed.stderr, f"unexpected refusal: {unshadowed.stderr[:200]}")
        server.cli("learn", "shadow", "set", name)
        good = {"passed": True, "candidate_name": name, "onnx_sha256": weights}
        for wrong in ({"passed": False}, {"candidate_name": "other"}, {"onnx_sha256": "0" * 64}):
            refused = failed(promote({**good, **wrong}))
            require(refused[:1] == ["G1_G2_floors"], f"a floor report with {wrong} was refused by {refused}")
        refused = failed(promote(good))
        require(refused == ["G5_shadow"], f"an unobserved candidate was refused by {refused}, not by G5 alone")
    return "promotion needs a shadow, a passing pinned floor report and live results; refusals left no champion"

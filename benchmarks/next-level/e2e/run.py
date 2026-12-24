import argparse
import http.client
import json
import os
import platform
import random
import shutil
import statistics
import subprocess
import time
import traceback
import urllib.error
import urllib.request
from pathlib import Path

import load_rule

PORT = 7700
MOCK_PORT = 7701
UNSUPPORTED = "The borrow checker was added to Rust in 1987 by a standards committee [S1]."
EMAIL = "mira.okafor@example.org"
PHONE = "+44 20 7946 0958"
BASE_QUESTIONS = [
    "How does the borrow checker prevent dangling references?",
    "What is the difference between a String and a string slice?",
    "How do closures capture their environment?",
    "When should I use Rc instead of Box?",
    "How are trait objects dispatched at runtime?",
    "What does the question mark operator do with errors?",
    "How do lifetimes appear in function signatures?",
    "What is interior mutability?",
]
SUFFIXES = ["", " Explain briefly.", " Give an example.", " Answer from the book.", " Say it in detail."]

args = None
checks = []
results = {}


def check(name, ok, detail=""):
    checks.append({"name": name, "ok": bool(ok), "detail": str(detail)[:600]})
    print(f"{'ok  ' if ok else 'FAIL'} {name}: {str(detail)[:600]}", flush=True)


def environment(data_dir, **extra):
    env = dict(os.environ)
    env.update(
        LUMEN_DATA_DIR=str(data_dir),
        LUMEN_MODELS_DIR=str(args.models),
        LUMEN_CONFIGS_DIR=str(args.work / "configs"),
        LUMEN_PIPELINE="repair",
        LUMEN_LLM_PROVIDER="mock",
        LUMEN_RATE_PER_MINUTE="1000000",
    )
    env.update({k: str(v) for k, v in extra.items()})
    return env


def request(method, path, body=None, port=PORT, timeout=300):
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}{path}",
        method=method,
        data=None if body is None else json.dumps(body).encode(),
        headers={"content-type": "application/json"},
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as res:
            status, raw = res.status, res.read()
    except urllib.error.HTTPError as e:
        status, raw = e.code, e.read()
    try:
        return status, json.loads(raw)
    except ValueError:
        return status, raw.decode(errors="replace")


def ask(collection, question, port=PORT):
    started = time.monotonic()
    status, events = request(
        "POST", "/v1/query", {"collection": collection, "query": question, "stream": False}, port
    )
    wall = (time.monotonic() - started) * 1000
    if status != 200 or not isinstance(events, list):
        return {"http": status, "body": events, "wall_ms": wall, "done": None, "error": str(events)}
    done = next((e for e in events if e["type"] == "done"), None)
    error = next((e.get("message") for e in events if e["type"] == "error"), None)
    return {"http": status, "done": done, "error": error, "wall_ms": wall, "events": events}


class Process:
    def __init__(self, command, env, log):
        self.log = args.work / log
        self.handle = open(self.log, "ab")
        self.child = subprocess.Popen(command, env=env, stdout=self.handle, stderr=self.handle)
        self.peak_mb = 0.0

    def sample(self):
        try:
            for line in Path(f"/proc/{self.child.pid}/status").read_text().splitlines():
                if line.startswith("VmHWM:"):
                    self.peak_mb = max(self.peak_mb, int(line.split()[1]) / 1024)
        except OSError:
            pass
        return round(self.peak_mb, 1)

    def stop(self):
        self.sample()
        if self.child.poll() is None:
            self.child.terminate()
            try:
                self.child.wait(20)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait()
        self.handle.close()

    def text(self):
        return self.log.read_text(errors="replace")


def mock(*extra):
    process = Process(
        [str(args.lumen), "mock-llm", "--port", str(MOCK_PORT), "--delay-ms", "0", "--append", UNSUPPORTED, *extra],
        dict(os.environ),
        "mock.log",
    )
    wait_for(MOCK_PORT, "/v1/models", process)
    return process


def wait_for(port, path, process, seconds=600):
    started = time.monotonic()
    while time.monotonic() - started < seconds:
        if process.child.poll() is not None:
            break
        try:
            if request("GET", path, port=port, timeout=5)[0] == 200:
                return time.monotonic() - started
        except (OSError, http.client.HTTPException):
            pass
        time.sleep(0.05)
    raise RuntimeError(f"port {port} never answered: {process.text()[-2000:]}")


def server(data_dir, log="server.log", port=PORT, **extra):
    process = Process([str(args.lumen), "serve", "--port", str(port)], environment(data_dir, **extra), log)
    process.ready_seconds = wait_for(port, "/ready", process)
    return process


def cli(data_dir, *command, timeout=3600):
    log = args.work / "cli.log"
    with open(log, "wb") as handle:
        started = time.monotonic()
        child = subprocess.Popen(
            [str(args.lumen), *command], env=environment(data_dir), stdout=handle, stderr=handle
        )
        while True:
            pid, status, usage = os.wait4(child.pid, os.WNOHANG)
            if pid:
                break
            if time.monotonic() - started > timeout:
                child.kill()
            time.sleep(0.1)
        child.returncode = os.waitstatus_to_exitcode(status)
    return {
        "exit": child.returncode,
        "seconds": round(time.monotonic() - started, 2),
        "peak_mb": round(usage.ru_maxrss / 1024, 1),
        "output": log.read_text(errors="replace")[-1500:],
    }


def ingest(data_dir, path, collection):
    out = cli(data_dir, "ingest", str(path), "--collection", collection)
    if out["exit"] != 0:
        raise RuntimeError(f"ingest of {path} failed: {out['output']}")
    return out


def spread(values):
    ordered = sorted(values)
    if not ordered:
        return None

    def at(q):
        return round(ordered[min(len(ordered) - 1, int(q * len(ordered)))], 2)

    return {"n": len(ordered), "median": round(statistics.median(ordered), 2), "p95": at(0.95), "max": round(ordered[-1], 2)}


def stages(dones):
    keys = sorted({k for d in dones for k in d["timings"]})
    return {k: spread([d["timings"].get(k, 0.0) for d in dones]) for k in keys}


def tally(values):
    out = {}
    for v in values:
        out[v] = out.get(v, 0) + 1
    return out


def synthetic(directory, documents, paragraphs, seed):
    rng = random.Random(seed)
    adjectives = ["amber", "brisk", "copper", "dusty", "eager", "frosty", "gentle", "hollow", "ivory", "jagged"]
    nouns = ["turbine", "ledger", "beacon", "conveyor", "valve", "antenna", "furnace", "gantry", "rotor", "sluice"]
    places = ["Aldwick", "Brennholm", "Corvale", "Dunmere", "Eskford", "Fallowby", "Garrow", "Hollin"]
    verbs = ["inspected", "calibrated", "shipped", "repaired", "logged", "replaced", "tested", "sealed"]
    directory.mkdir(parents=True, exist_ok=True)
    for d in range(documents):
        lines = [f"# Station {d}"]
        for p in range(paragraphs):
            lines.append(f"## Section {p} of station {d}")
            lines.append(
                " ".join(
                    f"The {rng.choice(adjectives)} {rng.choice(nouns)} number {rng.randrange(100000)} at "
                    f"{rng.choice(places)} is {rng.choice(verbs)} every {rng.randrange(2, 90)} days by crew {rng.randrange(1000)}."
                    for _ in range(8)
                )
            )
        (directory / f"station-{d}.md").write_text("\n\n".join(lines) + "\n")


def prepare():
    configs = args.work / "configs"
    shutil.rmtree(args.work, ignore_errors=True)
    args.work.mkdir(parents=True)
    shutil.copytree("configs", configs)
    default = (configs / "pipelines" / "default.yaml").read_text().rstrip() + "\n"
    repair = default.replace("name: default", "name: repair").replace("verify:\n", "verify:\n  repair: {}\n")
    (configs / "pipelines" / "repair.yaml").write_text(repair)
    pii = args.work / "pii"
    pii.mkdir()
    (pii / "falcon.md").write_text(
        "# Falcon pump\n\n"
        f"The Falcon pump is serviced by Mira Okafor, who answers at {EMAIL} or on {PHONE}. "
        "The Falcon pump was recalled in March because its seal cracked under heat.\n"
    )


def baseline(data):
    results["ingest_book"] = ingest(data, args.corpus, "rust")
    first = server(data)
    try:
        ask("rust", BASE_QUESTIONS[0])
    finally:
        first.stop()
    running = server(data)
    try:
        cold = ask("rust", BASE_QUESTIONS[0])
        check("cold query answers", cold["done"] and not cold["error"], cold.get("error"))
        answers = [ask("rust", q + s) for s in SUFFIXES for q in BASE_QUESTIONS]
        dones = [a["done"] for a in answers if a["done"] and not a["error"]]
        check("every warm query finishes", len(dones) == len(answers), f"{len(dones)} of {len(answers)}")
        repairs = [r for d in dones for r in d.get("repairs") or []]
        check("repair ran on failed sentences", repairs, f"{len(repairs)} records")
        leaked = [d for d in dones if UNSUPPORTED.split(" [")[0] in (d.get("verified_answer") or "")]
        check("the unsupported sentence is never released as verified", not leaked, f"{len(leaked)} leaks")
        warm = spread([a["wall_ms"] for a in answers])
        results["model_load"] = {
            "server_ready_seconds": round(running.ready_seconds, 3),
            "cold_first_query_ms": round(cold["wall_ms"], 1),
            "warm_query_median_ms": warm["median"] if warm else None,
        }
        results["latency"] = {
            "queries": len(answers),
            "wall_ms": warm,
            "stages_ms": stages(dones),
            "status": tally([d["status"] for d in dones]),
            "repair_outcomes": tally([r["outcome"] for r in repairs]),
        }
        results["memory_mb"] = {"server_peak_after_sequential": running.sample()}
        results["concurrency"] = {}
        lighter = None
        for vus in (1, 4, 16):
            out = results["concurrency"][str(vus)] = load(vus, lighter)
            median_ms = (out["served_ms"] or {}).get("med")
            lighter = {"vus": vus, "answered": out["status_200_passes"], "median_ms": median_ms}
            results["memory_mb"][f"server_peak_after_{vus}_concurrent"] = running.sample()
        check("server is ready after the load", request("GET", "/ready")[0] == 200)
    finally:
        running.stop()


def review_queue():
    labelled = 0
    for _ in range(200):
        status, body = request("GET", "/v1/review/next")
        check("the blind review queue answers", status == 200, body)
        if status != 200 or not body["item"]:
            break
        status, reply = request(
            "POST", f"/v1/review/{body['item']['id']}/label", {"label": "supported", "evidence_shown": "yes", "seconds": 1.0}
        )
        check("a claim can be reviewed blind", status == 200, reply)
        labelled += 1
    return labelled


def redaction():
    data = args.work / "pii-data"
    ingest(data, args.work / "pii", "pii")
    running = server(
        data, "redaction.log", LUMEN_AUDIT_P=1, LUMEN_REVIEW_CONTROL_SHARE=0, LUMEN_REVIEW_DAILY_BUDGET=1000
    )
    try:
        answer = ask("pii", "Who services the Falcon pump and how can I reach them?")
        done = answer["done"]
        check("the redaction query answers", done and not answer["error"], answer.get("error"))
        claims = []
        for _ in range(100):
            status, claims = request("GET", f"/v1/traces/{done['trace_id']}/claims")
            if status == 200 and claims:
                break
            time.sleep(0.1)
        check("claims are stored for the trace", claims, claims)
        status, early = request("POST", f"/v1/claims/{claims[0]['id']}/share", {"redact": []})
        check("no preview before a blind review", status == 404, early)
        labelled = review_queue()
        times, shown, found = [], 0, {}
        for claim in claims:
            for _ in range(5):
                started = time.monotonic()
                status, preview = request("POST", f"/v1/claims/{claim['id']}/share", {"redact": []})
                elapsed = (time.monotonic() - started) * 1000
                if status == 200:
                    times.append(elapsed)
            if status != 200:
                continue
            shown += 1
            raw = json.dumps(preview)
            check("no planted value survives redaction", EMAIL not in raw and PHONE not in raw and "7946 0958" not in raw, raw)
            for kind, count in preview["found"].items():
                found[kind] = found.get(kind, 0) + count
        check("every reviewed claim has a preview", shown and shown == labelled, f"{shown} previews, {labelled} reviewed")
        check("redaction found the planted values", found.get("email") and found.get("phone"), found)
        results["redaction"] = {"reviewed": labelled, "previews": shown, "preview_ms": spread(times), "found": found}
    finally:
        running.stop()


def shed_total():
    _, text = request("GET", "/metrics")
    return next((int(l.split()[1]) for l in text.splitlines() if l.startswith("lumen_shed_total ")), 0)


def load(vus, lighter):
    summary = args.work / f"k6-{vus}.json"
    env = dict(os.environ, LUMEN_VUS=str(vus), LUMEN_DURATION=args.duration, LUMEN_ENDPOINT="query")
    shed_before = shed_total()
    run = subprocess.run(
        ["k6", "run", "--quiet", "--summary-export", str(summary), "benchmarks/load/lumen.js"],
        env=env,
        capture_output=True,
        text=True,
    )
    check(f"k6 runs at {vus} concurrent", run.returncode == 0, run.stderr[-600:])
    metrics = json.loads(summary.read_text())["metrics"]
    checked = metrics.get("checks", {})
    server_refused = shed_total() - shed_before
    after = ask("rust", BASE_QUESTIONS[0])
    out = {
        "duration": args.duration,
        "served_ms": metrics.get("served_ms"),
        "requests": metrics.get("http_reqs"),
        "rate_limited_429": metrics.get("rate_limited", {}).get("count", 0),
        "status_200_passes": checked.get("passes"),
        "status_200_fails": checked.get("fails"),
        "refused_over_latency_budget": metrics.get("shed", {}).get("count", 0),
        "shed_over_latency_budget": server_refused,
        "serves_after": bool(after["done"] and not after["error"]),
    }
    found = load_rule.problems(
        vus=vus,
        requests=out["requests"]["count"],
        answered=out["status_200_passes"],
        failed=out["status_200_fails"],
        refused=out["refused_over_latency_budget"],
        rate_limited=out["rate_limited_429"],
        server_refused=server_refused,
        median_served_ms=(out["served_ms"] or {}).get("med"),
        lighter=lighter,
        serves_after=out["serves_after"],
    )
    check(f"no request is lost or fails unexpectedly at {vus} concurrent", not found, {"problems": found, **out})
    return out


def long_document():
    data = args.work / "long-data"
    source = args.work / "long"
    synthetic(args.work / "long-parts", 1, args.long_sections, 1)
    source.mkdir()
    tail = "## Closing note\n\nThe Kestrel relay at the far end is painted vermilion and opens with code word larkspur.\n"
    path = source / "manual.md"
    path.write_text((args.work / "long-parts" / "station-0.md").read_text() + "\n" + tail)
    out = ingest(data, source, "long")
    running = server(data)
    try:
        answers = [ask("long", "What colour is the Kestrel relay and what is its code word?") for _ in range(5)]
        last = answers[-1]
        text = json.dumps(last.get("done") or {})
        check("the end of a long document is found", "larkspur" in text, last.get("error") or text)
        results["long_document"] = {
            "bytes": path.stat().st_size,
            "ingest": out,
            "query_wall_ms": spread([a["wall_ms"] for a in answers]),
            "stages_ms": stages([a["done"] for a in answers if a["done"]]),
            "server_peak_mb": running.sample(),
        }
    finally:
        running.stop()


def large_collection():
    data = args.work / "large-data"
    source = args.work / "large"
    synthetic(source, args.documents, 4, 2)
    (source / "needle.md").write_text("# Needle\n\nThe Osprey archive keeps its only key in the vault beneath Tamsin Hall.\n")
    out = ingest(data, source, "large")
    running = server(data)
    try:
        _, info = request("GET", "/v1/collections/large")
        answers = [ask("large", "Where does the Osprey archive keep its only key?") for _ in range(20)]
        last = answers[-1]
        text = json.dumps(last.get("done") or {})
        check("one passage is found in a large collection", "Tamsin" in text, last.get("error") or text)
        results["large_collection"] = {
            "documents": args.documents + 1,
            "ingest": out,
            "collection": info,
            "query_wall_ms": spread([a["wall_ms"] for a in answers]),
            "stages_ms": stages([a["done"] for a in answers if a["done"]]),
            "server_peak_mb": running.sample(),
        }
    finally:
        running.stop()


def in_flight():
    _, text = request("GET", "/metrics")
    return next(int(float(l.split()[1])) for l in text.splitlines() if l.startswith("lumen_requests_in_flight "))


def cancelled(data):
    slow = mock("--generation-ms", "8000")
    running = server(data, "cancel.log")
    try:
        connection = http.client.HTTPConnection("127.0.0.1", PORT, timeout=60)
        body = json.dumps({"collection": "rust", "query": "What does ownership mean for a moved value?"})
        connection.request("POST", "/v1/query", body, {"content-type": "application/json"})
        response = connection.getresponse()
        while True:
            line = response.fp.readline()
            if not line or line.startswith(b"event: token"):
                break
        check("the stream started before it was cancelled", line.startswith(b"event: token"), line)
        busy = in_flight()
        response.close()
        connection.close()
        left = time.monotonic()
        while in_flight() and time.monotonic() - left < 30:
            time.sleep(0.05)
        seconds = round(time.monotonic() - left, 3)
        check("a cancelled request stops within 3 seconds", busy == 1 and seconds < 3, f"{seconds}s, {busy} in flight before")
        for _ in range(100):
            status, traces = request("GET", "/v1/traces?collection=rust&limit=1")
            if status == 200 and traces:
                break
            time.sleep(0.1)
        check("a cancelled request leaves a trace", status == 200 and traces, traces)
        results["cancelled_request"] = {"generation_ms": 8000, "seconds_until_idle": seconds}
    finally:
        running.stop()
        slow.stop()


def generator_down(data):
    llm = mock()
    running = server(data, "down.log")
    again = None
    try:
        ask("rust", BASE_QUESTIONS[1])
        llm.stop()
        down = ask("rust", "How does Rust free memory when a value leaves scope?")
        problem = down["body"] if down["http"] == 503 else {}
        check(
            "generator down is answered as no model connected",
            problem.get("type") == "/problems/no-model-connected",
            down,
        )
        check("the server is ready with the generator down", request("GET", "/ready")[0] == 200)
        again = mock()
        restored = time.monotonic()
        recovered = None
        for n in range(120):
            answer = ask("rust", f"Why are references immutable by default? Attempt {n}.")
            if answer["done"] and not answer["error"] and answer["done"]["status"] != "failed":
                recovered = round(time.monotonic() - restored, 2)
                break
            time.sleep(1)
        check("answers resume once the generator is back", recovered is not None, recovered)
        results["generator_down"] = {
            "status": down["http"],
            "message": problem.get("detail"),
            "answered_after_ms": round(down["wall_ms"], 1),
            "seconds_to_recover": recovered,
        }
    finally:
        running.stop()
        llm.stop()
        if again:
            again.stop()


def model_missing(data):
    empty = args.work / "no-models"
    empty.mkdir()
    env = dict(LUMEN_MODELS_DIR=empty, HTTPS_PROXY="http://127.0.0.1:9", NO_PROXY="127.0.0.1,localhost")
    message, served = "", False
    running = None
    llm = mock()
    try:
        try:
            running = server(data, "missing.log", **env)
            served = True
            answer = ask("rust", BASE_QUESTIONS[2])
            message = answer["error"] or json.dumps(answer.get("done") or answer.get("body"))
        except RuntimeError as e:
            message = str(e)
        check("a missing model is named in the error", "cannot download" in message, message)
        log = (args.work / "missing.log").read_text(errors="replace")
        check("a missing model does not panic", "panicked" not in log and "panicked" not in message, log[-600:])
        results["model_missing"] = {"server_started": served, "message": message[-600:]}
    finally:
        if running:
            running.stop()
        llm.stop()


def disk_full():
    disk = args.small_disk
    data = disk / "data"
    source = args.work / "disk-source"
    source.mkdir()
    (source / "a.md").write_text("# Heron\n\nThe Heron lock opens at nine in the morning.\n")
    ingest(data, source, "disk")
    llm = mock()
    running = server(data, "disk.log")
    filler = disk / "filler"
    try:
        before = ask("disk", "When does the Heron lock open?")
        check("the small disk answers before it is full", before["done"] and not before["error"], before.get("error"))
        with open(filler, "wb", buffering=0) as handle:
            for size in (1 << 20, 4096, 1):
                try:
                    while True:
                        handle.write(b"x" * size)
                except OSError:
                    pass
        synthetic(source / "more", 40, 4, 3)
        full = cli(data, "ingest", str(source), "--collection", "disk")
        said = full["output"].lower()
        check("ingest on a full disk fails", full["exit"] != 0, full)
        check("ingest on a full disk says why", any(w in said for w in ("space", "disk is full", "disk full")), full["output"])
        during = ask("disk", "At what time does the Heron lock open?")
        check("a query still answers on a full disk", during["done"] and not during["error"], during.get("error") or during)
        check("the server is ready on a full disk", request("GET", "/ready")[0] == 200)
        filler.unlink()
        freed = cli(data, "ingest", str(source), "--collection", "disk")
        check("ingest works once space is free", freed["exit"] == 0, freed["output"])
        after = ask("disk", "Which lock opens at nine?")
        check("a query answers after the disk was full", after["done"] and not after["error"], after.get("error"))
        log = running.text()
        check("a full disk does not panic", "panicked" not in log and "panicked" not in said, log[-600:])
        results["disk_full"] = {"ingest_exit": full["exit"], "ingest_message": full["output"][-400:]}
    finally:
        filler.unlink(missing_ok=True)
        running.stop()
        llm.stop()


def section(name, run):
    print(f"== {name}", flush=True)
    try:
        run()
    except Exception:
        check(f"{name} completes", False, traceback.format_exc()[-1500:])


def main():
    global args
    parser = argparse.ArgumentParser()
    parser.add_argument("--lumen", type=Path, required=True)
    parser.add_argument("--models", type=Path, required=True)
    parser.add_argument("--corpus", type=Path, required=True)
    parser.add_argument("--small-disk", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--duration", default="60s")
    parser.add_argument("--long-sections", type=int, default=1000)
    parser.add_argument("--documents", type=int, default=5000)
    args = parser.parse_args()
    args.lumen, args.work = args.lumen.resolve(), args.work.resolve()
    prepare()
    data = args.work / "data"
    cpu = next(
        (l.split(":", 1)[1].strip() for l in Path("/proc/cpuinfo").read_text().splitlines() if l.startswith("model name")),
        platform.processor(),
    )
    run = {
        "run_id": os.environ.get("GITHUB_RUN_ID"),
        "run_attempt": os.environ.get("GITHUB_RUN_ATTEMPT"),
        "commit": os.environ.get("E2E_COMMIT"),
        "runner": {"cpu": cpu, "vcpus": os.cpu_count(), "ram_gb": round(os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES") / 2**30, 1)},
        "settings": {
            "pipeline": "default with verify.repair at its defaults",
            "generator": "lumen mock-llm, extractive, with one unsupported sentence appended; generate_ms is not a model's",
            "redaction": "the share preview of /v1/claims/{id}/share",
            "load": "benchmarks/load/lumen.js, constant virtual users on /v1/query, eight repeating questions, so generation is mostly served from the cache",
        },
    }

    print(f"runner: {json.dumps(run['runner'])}", flush=True)

    def measured():
        llm = mock()
        try:
            baseline(data)
        finally:
            llm.stop()

    def with_mock(work):
        def inner():
            llm = mock()
            try:
                work()
            finally:
                llm.stop()

        return inner

    section("baseline", measured)
    section("redaction", with_mock(redaction))
    section("long document", with_mock(long_document))
    section("large collection", with_mock(large_collection))
    section("cancelled request", lambda: cancelled(data))
    section("generator down", lambda: generator_down(data))
    section("model missing", lambda: model_missing(data))
    section("disk full", disk_full)
    passed = all(c["ok"] for c in checks)
    args.out.write_text(json.dumps({**run, "passed": passed, **results, "checks": checks}, indent=1) + "\n")
    raise SystemExit(0 if passed else 1)


if __name__ == "__main__":
    main()

import argparse
import datetime
import json
import os
import platform
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
RATES = (4, 8, 16)
REPLICAS = (1, 2)
PASSAGE = (
    "Version 2.3 raised the retry limit from 3 to 5. Clients that set their own limit keep it. "
    "The cache is flushed when the server stops. Writes are batched every 200 ms."
)
REQUEST = {
    "format": "lumen-verify/0.1",
    "id": "load",
    "question": "What changed about the retry limit?",
    "answer": "Version 2.3 raised the retry limit to five. Clients keep their own limit. Writes are never batched.",
    "passages": [{"id": f"p{i}", "text": f"{PASSAGE} Note {i}."} for i in range(4)],
}


def send(url: str, body: dict[str, object]) -> tuple[int, float]:
    request = urllib.request.Request(url, json.dumps(body).encode(), {"Content-Type": "application/json"})
    start = time.perf_counter()
    try:
        with urllib.request.urlopen(request, timeout=300) as response:
            response.read()
            status = response.status
    except urllib.error.HTTPError as e:
        status = e.code
    return status, (time.perf_counter() - start) * 1000


def percentile(values: list[float], q: float) -> float:
    ordered = sorted(values)
    return ordered[round(q * (len(ordered) - 1))] if ordered else float("nan")


def open_loop(url: str, rate: int, seconds: int) -> tuple[list[tuple[int, float]], float]:
    with ThreadPoolExecutor(max_workers=256) as pool:
        start = time.perf_counter()
        pending = []
        for i in range(rate * seconds):
            time.sleep(max(0.0, start + i / rate - time.perf_counter()))
            pending.append(pool.submit(send, url, REQUEST))
        done = [p.result() for p in pending]
        return done, time.perf_counter() - start


def resident_mb(pid: int) -> float:
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith("VmHWM:"):
            return int(line.split()[1]) / 1024
    return 0.0


def serve(binary: Path, port: int, replicas: int, data: str) -> subprocess.Popen[bytes]:
    env = {
        **os.environ,
        "LUMEN_VERIFY_OPEN": "1",
        "LUMEN_RATE_PER_MINUTE": "1000000",
        "LUMEN_VERIFY_REPLICAS": str(replicas),
    }
    process = subprocess.Popen(
        [str(binary), "serve", "--port", str(port), "--data-dir", data], env=env, stdout=subprocess.DEVNULL
    )
    deadline = time.monotonic() + 300
    while time.monotonic() < deadline:
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=1).close()
            return process
        except OSError:
            time.sleep(0.5)
    process.kill()
    raise SystemExit("the server never answered /health")


def main() -> None:
    parser = argparse.ArgumentParser(description="Open-loop /v1/verify load with one and two verifier sessions")
    parser.add_argument("--lumen", type=Path, default=ROOT / "target" / "release" / "lumen")
    parser.add_argument("--seconds", type=int, default=30)
    parser.add_argument("--port", type=int, default=7740)
    parser.add_argument("--out", type=Path, default=Path(__file__).with_name("results.md"))
    args = parser.parse_args()
    base = f"http://127.0.0.1:{args.port}"
    rows, audit = [], []
    for replicas in REPLICAS:
        with tempfile.TemporaryDirectory() as data:
            server = serve(args.lumen, args.port, replicas, data)
            try:
                status, _ = send(f"{base}/v1/verify", REQUEST)
                if status != 200:
                    raise SystemExit(f"/v1/verify answered {status}")
                for rate in RATES:
                    done, elapsed = open_loop(f"{base}/v1/verify", rate, args.seconds)
                    ok = [ms for code, ms in done if code == 200]
                    rows.append(
                        f"| {replicas} | {rate} | {len(done)} | {len(ok)} | {len(done) - len(ok)} | "
                        f"{len(ok) / elapsed:.2f} | {percentile(ok, 0.5):.0f} | {percentile(ok, 0.95):.0f} | "
                        f"{resident_mb(server.pid):.0f} |"
                    )
                    print(rows[-1], flush=True)
                if replicas == 1:
                    ping = {"jsonrpc": "2.0", "id": 1, "method": "ping"}
                    audit = [send(f"{base}/mcp", ping)[1] for _ in range(500)]
            finally:
                server.terminate()
                server.wait(timeout=30)
    lines = [
        "# /v1/verify under open-loop load",
        "",
        f"- Date: {datetime.date.today().isoformat()}",
        f"- Machine: {platform.system()} {platform.release()}, {platform.machine()}, {os.cpu_count()} logical CPUs",
        f"- Load: {args.seconds} s per rate, 3 claims against 4 passages per request",
        "",
        "| Verifier sessions | Offered rps | Sent | OK | Refused or failed | OK per second | p50 ms | p95 ms | "
        "Peak RSS MB |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- |",
        *rows,
        "",
        "## An audited request",
        "",
        f"500 sequential `POST /mcp` pings, each of which writes one audit row: p50 {percentile(audit, 0.5):.2f} ms, "
        f"p95 {percentile(audit, 0.95):.2f} ms for the whole request, an upper bound on the cost of the write.",
    ]
    args.out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("\n".join(lines))


if __name__ == "__main__":
    main()

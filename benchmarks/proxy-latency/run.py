import argparse
import datetime
import http.client
import json
import os
import platform
import secrets
import socket
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SIZES = (5, 20, 60)
GENERATION_MS = 2000
SYSTEMS = ("ledger", "indexer", "scheduler", "gateway", "archiver", "notifier", "planner", "router")
REGIONS = ("north", "south", "east", "west", "central", "coastal", "upland", "harbour", "valley")


def passage(i: int) -> str:
    name = SYSTEMS[i]
    return " ".join(
        f"The {name} service keeps {100 * (i + 1) + 7 * j} records for the {REGIONS[j]} region "
        f"and refreshes them every {j + 2} minutes."
        for j in range(len(REGIONS))
    )


PASSAGES = [passage(i) for i in range(len(SYSTEMS))]
SENTENCES = [PASSAGES[i].split(". ")[j].rstrip(".") + "." for j in range(len(REGIONS)) for i in range(len(SYSTEMS))]


def answer(sentences: int) -> str:
    return " ".join(SENTENCES[:sentences])


def prompt() -> str:
    body = "\n\n".join(PASSAGES)
    return f"<sources>\n{body}\n</sources>\n\nHow do the services keep and refresh their records?"


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port: int = s.getsockname()[1]
        return port


def wait_ready(port: int, process: subprocess.Popen[bytes]) -> None:
    deadline = time.monotonic() + 300
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise SystemExit(f"process exited with {process.returncode}")
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=1):
                return
        except OSError:
            time.sleep(0.2)
    raise SystemExit(f"port {port} never opened")


def post(port: int, body: dict[str, object], token: str) -> tuple[float, float, bytes]:
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=600)
    payload = json.dumps(body).encode()
    headers = {"Content-Type": "application/json", "Authorization": f"Bearer {token}"}
    start = time.perf_counter()
    connection.request("POST", "/v1/chat/completions", payload, headers)
    response = connection.getresponse()
    first = response.read(1)
    ttfb = time.perf_counter() - start
    rest = response.read()
    total = time.perf_counter() - start
    connection.close()
    if response.status != 200:
        raise SystemExit(f"status {response.status}: {(first + rest)[:300]!r}")
    return ttfb, total, first + rest


def percentile(values: list[float], q: float) -> float:
    ordered = sorted(values)
    rank = max(0, min(len(ordered) - 1, round(q * (len(ordered) - 1))))
    return ordered[rank]


def powershell(command: str) -> str:
    return subprocess.run(
        ["powershell", "-NoProfile", "-Command", command], capture_output=True, text=True
    ).stdout.strip()


def peak_working_set_mb(pid: int) -> float:
    if sys.platform == "win32":
        out = powershell(f"(Get-Process -Id {pid}).PeakWorkingSet64")
        return int(out) / 2**20 if out.isdigit() else 0.0
    status = Path(f"/proc/{pid}/status")
    if status.exists():
        for line in status.read_text().splitlines():
            if line.startswith("VmHWM:"):
                return int(line.split()[1]) / 1024
    return 0.0


def machine() -> str:
    memory = ""
    if sys.platform == "win32":
        out = powershell("(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory")
        memory = f", {int(out) / 2**30:.1f} GB RAM" if out.isdigit() else ""
    cpu = platform.processor() or platform.machine()
    return f"{platform.system()} {platform.release()}, {cpu}, {os.cpu_count()} logical CPUs{memory}"


def measure(port: int, token: str, stream: bool, runs: int, warmups: int) -> tuple[list[float], list[float], bytes]:
    body: dict[str, object] = {
        "model": "lumen-mock",
        "messages": [{"role": "user", "content": prompt()}],
    }
    if stream:
        body["stream"] = True
    for _ in range(warmups):
        post(port, body, token)
    ttfb, total, last = [], [], b""
    for _ in range(runs):
        first, whole, last = post(port, body, token)
        ttfb.append(first)
        total.append(whole)
    return ttfb, total, last


def start(binary: Path, args: list[str], env: dict[str, str], port: int) -> subprocess.Popen[bytes]:
    process = subprocess.Popen([str(binary), *args], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    wait_ready(port, process)
    return process


def stop(process: subprocess.Popen[bytes]) -> None:
    process.terminate()
    try:
        process.wait(timeout=10)
    except subprocess.TimeoutExpired:
        process.kill()


def ms(value: float) -> str:
    return f"{value * 1000:.0f}"


Row = tuple[int, int, list[float], list[float], list[float], list[float], list[float]]


def run_size(
    binary: Path, size: int, env: dict[str, str], data: Path, args: argparse.Namespace
) -> tuple[Row, dict[str, object], float]:
    token = env["LUMEN_PROXY_TOKEN"]
    reply = data / f"answer-{size}.txt"
    reply.write_text(answer(size), encoding="utf-8")
    mock_port, filter_port, annotate_port = free_port(), free_port(), free_port()
    mock_args = ["mock-llm", "--port", str(mock_port), "--reply-file", str(reply)]
    mock = start(binary, [*mock_args, "--generation-ms", str(GENERATION_MS)], env, mock_port)
    upstream = f"http://127.0.0.1:{mock_port}/v1"
    proxies = [
        start(binary, ["proxy", "--upstream", upstream, "--port", str(port), "--mode", mode], env, port)
        for port, mode in ((filter_port, "filter"), (annotate_port, "annotate"))
    ]
    try:
        _, direct, _ = measure(mock_port, token, False, args.runs, args.warmups)
        _, filtered, body = measure(filter_port, token, False, args.runs, args.warmups)
        _, direct_stream, _ = measure(mock_port, token, True, args.runs, args.warmups)
        first, total, _ = measure(annotate_port, token, True, args.runs, args.warmups)
        report = json.loads(body)["lumen"]["report"]
        peak = max(peak_working_set_mb(p.pid) for p in proxies)
    finally:
        for process in [*proxies, mock]:
            stop(process)
    row = (size, len(report["sentences"]), direct, filtered, direct_stream, first, total)
    return row, report["verifier"], peak


def write(args: argparse.Namespace, rows: list[Row], verifier: dict[str, object], peak: float) -> None:
    binary = args.lumen.resolve()
    shown = binary.relative_to(ROOT) if binary.is_relative_to(ROOT) else binary
    threads = os.environ.get("LUMEN_ONNX_THREADS", "unset, the lite profile default")
    size = round(statistics.mean(len(p) for p in PASSAGES))
    lines = [
        "# T11: proxy latency over a mock upstream",
        "",
        f"- Date: {datetime.date.today().isoformat()}",
        f"- Machine: {machine()}",
        f"- Binary: `{shown.as_posix()}`",
        f"- Verifier: {verifier.get('backend')}, sha256 `{verifier.get('backend_sha256')}`",
        f"- Verifier threads: LUMEN_ONNX_THREADS {threads}",
        f"- Proxy peak working set: {peak:.0f} MB",
        f"- Workload: {len(PASSAGES)} passages of about {size} characters in `<sources>`, "
        f"mock generation {GENERATION_MS} ms, {args.warmups} warm-ups, {args.runs} requests per case",
        "",
        "Times in ms. Added is the proxy minus the mock alone over the same transport: "
        "non-streaming for filter, streaming for annotate.",
        "",
        "| Sentences | Case | p50 | p95 | Added p50 | Added p95 |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for size_, checked, direct, filtered, direct_stream, first, total in rows:
        label = f"{size_} ({checked} checked)"
        cases = (
            ("mock direct", direct, None),
            ("filter, total", filtered, direct),
            ("mock direct, streaming", direct_stream, None),
            ("annotate stream, first byte", first, None),
            ("annotate stream, total", total, direct_stream),
        )
        for name, values, base in cases:
            p50, p95 = percentile(values, 0.5), percentile(values, 0.95)
            added = ("", "")
            if base is not None:
                added = (ms(p50 - percentile(base, 0.5)), ms(p95 - percentile(base, 0.95)))
            lines.append(f"| {label} | {name} | {ms(p50)} | {ms(p95)} | {added[0]} | {added[1]} |")
    args.out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(args.out)


def main() -> None:
    parser = argparse.ArgumentParser(description="T11: time the proxy adds over a mock upstream")
    exe = "lumen.exe" if sys.platform == "win32" else "lumen"
    parser.add_argument("--lumen", type=Path, default=ROOT / "target" / "release" / exe)
    parser.add_argument("--runs", type=int, default=30)
    parser.add_argument("--warmups", type=int, default=3)
    parser.add_argument("--out", type=Path, default=Path(__file__).with_name("results.md"))
    args = parser.parse_args()
    rows: list[Row] = []
    verifier: dict[str, object] = {}
    peak = 0.0
    with tempfile.TemporaryDirectory() as data:
        env = {
            **os.environ,
            "LUMEN_PROXY_TOKEN": secrets.token_hex(24),
            "LUMEN_UPSTREAM_API_KEY": secrets.token_hex(16),
            "LUMEN_DATA_DIR": data,
        }
        for size in SIZES:
            row, verifier, size_peak = run_size(args.lumen, size, env, Path(data), args)
            rows.append(row)
            peak = max(peak, size_peak)
            print(f"{size} sentences done", file=sys.stderr)
    write(args, rows, verifier, peak)


if __name__ == "__main__":
    main()

import json
import math
import os
import subprocess
import time
import urllib.request
from pathlib import Path
from typing import Any

LLAMA_COMMIT = "b84ea5cf5e56"
OUT = Path("/kaggle/working")
INPUT = Path("/kaggle/input")
CUDA = "ON"


def build() -> str:
    subprocess.run(
        ["git", "clone", "-q", "--filter=blob:none", "https://github.com/ggml-org/llama.cpp", "/tmp/llama.cpp"],
        check=True,
    )
    subprocess.run(["git", "checkout", "-q", LLAMA_COMMIT], check=True, cwd="/tmp/llama.cpp")
    subprocess.run(
        ["cmake", "-B", "build", f"-DGGML_CUDA={CUDA}", "-DGGML_CUDA_NO_VMM=ON", "-DLLAMA_CURL=OFF", "-DLLAMA_BUILD_UI=OFF", "-DLLAMA_USE_PREBUILT_UI=OFF", "-DCMAKE_BUILD_TYPE=Release"],
        check=True, cwd="/tmp/llama.cpp",
    )
    subprocess.run(
        ["cmake", "--build", "build", "-j", "4", "--target", "llama-server"], check=True, cwd="/tmp/llama.cpp"
    )
    return "/tmp/llama.cpp/build/bin/llama-server"


class Server:
    def __init__(self, binary: str, model: str, gpu: int, port: int, slots: int, context: int) -> None:
        self.url = f"http://127.0.0.1:{port}"
        log = open(OUT / f"server-{port}.log", "w")
        self.process = subprocess.Popen(
            [binary, "-m", model, "-ngl", "999", "-c", str(context), "-np", str(slots), "--kv-unified", "-fa", "on",
             "-ctk", "q8_0", "-ctv", "q8_0",
             "--jinja", "--port", str(port), "--no-webui"],
            stdout=log, stderr=subprocess.STDOUT, env={**os.environ, "CUDA_VISIBLE_DEVICES": str(gpu)},
        )
        for _ in range(600):
            if self.process.poll() is not None:
                break
            try:
                with urllib.request.urlopen(self.url + "/health", timeout=2) as response:
                    if response.status == 200:
                        return
            except OSError:
                time.sleep(2)
        print((OUT / f"server-{port}.log").read_text()[-4000:], flush=True)
        raise SystemExit(f"llama-server on port {port} did not start")

    def post(self, path: str, body: dict[str, Any]) -> dict[str, Any]:
        data = json.dumps(body).encode()
        for attempt in range(5):
            try:
                request = urllib.request.Request(
                    self.url + path, data=data, headers={"Content-Type": "application/json"}
                )
                with urllib.request.urlopen(request, timeout=900) as response:
                    return json.load(response)
            except OSError:
                if attempt == 4:
                    raise
                time.sleep(5)
        raise AssertionError

    def chat(self, prompt: str, limit: int, temperature: float, seed: int) -> str:
        out = self.post("/v1/chat/completions", {
            "messages": [{"role": "user", "content": prompt}], "max_tokens": limit, "temperature": temperature,
            "seed": seed, "chat_template_kwargs": {"enable_thinking": False},
        })
        return str(out["choices"][0]["message"]["content"] or "").strip()

    def masses(self, prompt: str) -> tuple[float, float]:
        out = self.post("/v1/chat/completions", {
            "messages": [{"role": "user", "content": prompt}], "max_tokens": 1, "temperature": 0,
            "logprobs": True, "top_logprobs": 20, "chat_template_kwargs": {"enable_thinking": False},
        })
        mass = {"yes": 0.0, "no": 0.0}
        for entry in out["choices"][0]["logprobs"]["content"][0]["top_logprobs"]:
            word = entry["token"].strip().lower()
            if word in mass:
                mass[word] += math.exp(entry["logprob"])
        return mass["yes"], mass["no"]

    def yes(self, prompt: str) -> float | None:
        yes, no = self.masses(prompt)
        return yes / (yes + no) if yes + no > 0.5 else None

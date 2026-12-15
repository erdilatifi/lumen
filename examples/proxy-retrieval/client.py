import os

from openai import OpenAI

client = OpenAI(max_retries=0)
raw = client.chat.completions.with_raw_response.create(
    model="m",
    messages=[{"role": "user", "content": "When do deploys run every weekday from the main branch?"}],
)
reply = raw.parse()
lumen = (reply.model_extra or {})["lumen"]
trace = raw.headers["X-Lumen-Trace"]
assert raw.headers["X-Lumen-Status"] == "verified", raw.headers["X-Lumen-Status"]
assert lumen["trace_id"] == trace
assert lumen["evidence"]["retrieved"] >= 1
assert lumen["sources"][0]["uri"].endswith("deploys.md"), lumen["sources"]
answer = reply.choices[0].message.content or ""
assert answer.startswith("Deploys run every weekday at 10:00 UTC"), answer
assert "[1]" in answer and "deploys.md" in answer, answer

receipt = client.post(
    "/feedback",
    body={"trace_id": trace, "claims": [{"index": 0, "verdict": "dispute"}]},
    cast_to=dict,
)
assert receipt["recorded"][0]["verdict"] == "dispute", receipt

unknown = client.chat.completions.with_raw_response.create(
    model="m",
    messages=[{"role": "user", "content": "Which sourdough recipe is best?"}],
)
assert unknown.headers["X-Lumen-Reason"] == "not_found", unknown.headers["X-Lumen-Reason"]
print(f"proxy-retrieval python: ok, trace {trace}, {os.environ['OPENAI_BASE_URL']}")

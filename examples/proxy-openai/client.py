import os

from openai import OpenAI

PASSAGE = "The Eiffel Tower is 330 metres tall."

client = OpenAI(base_url=os.environ["PROXY_URL"], api_key=os.environ["OPENAI_API_KEY"], max_retries=0)
raw = client.chat.completions.with_raw_response.create(
    model="m",
    messages=[
        {"role": "system", "content": PASSAGE},
        {"role": "user", "content": "How tall is the Eiffel Tower?"},
    ],
)
status = raw.headers.get("X-Lumen-Status")
answer = raw.parse().choices[0].message.content
assert status == "verified", status
assert answer is not None and answer.startswith(PASSAGE), answer
print(f"proxy-openai: ok, X-Lumen-Status: {status}")

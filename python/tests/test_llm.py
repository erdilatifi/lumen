import os
from pathlib import Path

import httpx
import pytest

from lumen_lab.llm import Llm, Provider, load_env, providers


def test_load_env_accepts_quotes_and_trailing_semicolons(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    for key in ("LUMEN_T_A", "LUMEN_T_B", "LUMEN_T_C"):
        monkeypatch.delenv(key, raising=False)
    env = tmp_path / ".env"
    env.write_text("# keys\nLUMEN_T_A=\"abc\";\nLUMEN_T_B='xyz'\nLUMEN_T_C = plain \n", encoding="utf-8")
    load_env(env)
    assert (os.environ["LUMEN_T_A"], os.environ["LUMEN_T_B"], os.environ["LUMEN_T_C"]) == ("abc", "xyz", "plain")


def test_empty_and_truncated_replies_are_not_cached(tmp_path: Path) -> None:
    replies = iter([("", "stop"), ('{"reason": "cut', "length"), ('{"label": "supported"}', "stop")])
    llm = Llm(Provider("t", "http://test/v1", "m", local=True), rpm=60_000, cache_dir=tmp_path)

    def reply(request: httpx.Request) -> httpx.Response:
        content, finish = next(replies)
        return httpx.Response(200, json={"choices": [{"message": {"content": content}, "finish_reason": finish}]})

    llm.http = httpx.Client(base_url="http://test/v1", transport=httpx.MockTransport(reply))
    messages = [{"role": "user", "content": "x"}]
    assert llm.chat(messages) == ""
    assert llm.chat(messages) == '{"reason": "cut'
    assert llm.chat(messages) == '{"label": "supported"}'
    assert llm.chat(messages) == '{"label": "supported"}'
    assert llm.calls == 3


def test_native_provider_kinds_are_refused_before_any_request(tmp_path: Path) -> None:
    config = tmp_path / "providers.yaml"
    config.write_text(
        "providers:\n  - name: a\n    kind: anthropic\n    base_url: http://127.0.0.1:9/v1\n    model: m\n",
        encoding="utf-8",
    )
    provider = providers(config)["a"]
    assert provider.kind == "anthropic"
    with pytest.raises(ValueError, match="OpenAI-compatible"):
        Llm(provider, cache_dir=tmp_path)

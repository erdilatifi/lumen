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


def answering(llm: Llm, outcomes: list[str | None]) -> list[None]:
    asked: list[None] = []

    def reply(request: httpx.Request) -> httpx.Response:
        content = outcomes[len(asked)]
        asked.append(None)
        if content is None:
            raise httpx.ReadTimeout("slow", request=request)
        return httpx.Response(200, json={"choices": [{"message": {"content": content}, "finish_reason": "stop"}]})

    llm.http = httpx.Client(base_url="http://test/v1", transport=httpx.MockTransport(reply))
    return asked


def test_a_timeout_is_not_tried_again_unless_asked_for(tmp_path: Path) -> None:
    llm = Llm(Provider("t", "http://test/v1", "m", local=True), rpm=60_000, cache_dir=tmp_path)
    assert llm.http.timeout.read == 120.0
    asked = answering(llm, [None, "late"])
    with pytest.raises(httpx.ReadTimeout):
        llm.chat([{"role": "user", "content": "x"}])
    assert len(asked) == 1


def test_a_timeout_is_tried_a_bounded_number_of_times(tmp_path: Path) -> None:
    provider = Provider("t", "http://test/v1", "m", local=True)
    llm = Llm(provider, rpm=60_000, cache_dir=tmp_path, timeout=7.0, timeout_tries=2)
    assert llm.http.timeout.read == 7.0
    asked = answering(llm, [None, "late"])
    assert llm.chat([{"role": "user", "content": "x"}]) == "late"
    asked = answering(llm, [None, None, "never"])
    with pytest.raises(httpx.ReadTimeout):
        llm.chat([{"role": "user", "content": "y"}])
    assert len(asked) == 2


def test_every_reply_keeps_an_empty_one(tmp_path: Path) -> None:
    llm = Llm(Provider("t", "http://test/v1", "m", local=True), rpm=60_000, cache_dir=tmp_path, every_reply=True)
    answering(llm, ["", "another"])
    messages = [{"role": "user", "content": "x"}]
    assert [llm.chat(messages), llm.chat(messages)] == ["", ""]
    assert llm.calls == 1

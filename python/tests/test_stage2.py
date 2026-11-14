from lumen_lab.stage2 import fallback_error


def test_extractive_fallback_counts_as_an_error_so_the_case_is_retried() -> None:
    assert fallback_error({"generator": "extractive (provider unavailable)"})
    assert fallback_error({"generator": "groq/qwen/qwen3.8-27b"}) is None
    assert fallback_error(None) is None

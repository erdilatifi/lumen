from lumen_lab import cli, runner


def test_the_retrieval_table_reports_each_set_with_its_interval_and_count():
    result = {
        "metrics": {m: 0.5 for m in runner.METRICS},
        "intervals": {m: {"low": 0.4, "high": 0.6, "n": 7} for m in runner.METRICS},
    }
    row = cli.retrieval_table({"set confirm": result}).splitlines()[-1]
    assert row.startswith("| set confirm | 7 | 0.500 [0.400, 0.600] |")
    assert row.count("0.500 [0.400, 0.600]") == len(runner.METRICS)

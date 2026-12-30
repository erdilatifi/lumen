import pytest

from lumen_lab.paths import ROOT

WORKFLOW = ROOT / ".github" / "workflows" / "verify-speed.yml"


@pytest.mark.parametrize(
    ("side", "configs"), [("base", "$RUNNER_TEMP/base/configs"), ("head", "$GITHUB_WORKSPACE/configs")]
)
def test_each_program_reads_the_settings_of_its_own_commit(side: str, configs: str) -> None:
    lines = WORKFLOW.read_text(encoding="utf-8").splitlines()
    [run] = [line.strip() for line in lines if f'speed.py run --lumen "$RUNNER_TEMP/lumen-{side}"' in line]
    assert run.startswith(f'LUMEN_CONFIGS_DIR="{configs}" ')
